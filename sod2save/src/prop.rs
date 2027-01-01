//! UE4 tagged properties as stored in SoD2 saves. Any part we can not parse
//! exactly is kept as raw bytes, so writing gives the same bytes back.
use crate::R;
use std::fmt;

#[derive(Clone, Debug, PartialEq)]
pub struct FStr { pub s: String, pub wide: bool, pub zero_len: bool }
impl FStr {
    pub fn new(s: &str) -> Self { FStr { s: s.into(), wide: !s.is_ascii(), zero_len: false } }
}
impl fmt::Display for FStr { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { f.write_str(&self.s) } }

#[derive(Clone, Debug)]
pub enum Head {
    Plain,
    Struct { sname: FStr, sguid: [u8; 16] },
    Bool(u8),
    Byte(FStr),
    Enum(FStr),
    Arr(FStr),
    Set(FStr),
    Map(FStr, FStr),
}

#[derive(Clone, Debug)]
pub struct Prop { pub name: FStr, pub ty: FStr, pub idx: i32, pub head: Head, pub guid: Option<[u8; 16]>, pub val: Val }

#[derive(Clone, Debug)]
pub struct InnerTag { pub name: FStr, pub ty: FStr, pub idx: i32, pub sname: FStr, pub sguid: [u8; 16], pub guid: Option<[u8; 16]> }

#[derive(Clone, Debug)]
pub enum Val {
    None,
    Raw(Vec<u8>),
    Props(Vec<Prop>),
    I32(i32), U32(u32), I64(i64), U64(u64), F32(f32), F64(f64), U8(u8), I8(i8), I16(i16), U16(u16),
    Str(FStr),
    Arr { tag: Option<InnerTag>, items: Vec<Val> },
    Map { removed: u32, entries: Vec<(Val, Val)> },
}

pub struct Cur<'a> { pub b: &'a [u8], pub p: usize }

impl<'a> Cur<'a> {
    /// room for `n` elements: a damaged count must not take all the memory
    fn room(&self, n: usize) -> usize { n.min(self.b.len() - self.p) }
    fn take(&mut self, n: usize) -> R<&'a [u8]> {
        let s = self.b.get(self.p..self.p.saturating_add(n)).ok_or_else(|| format!("eof at {} need {n}", self.p))?;
        self.p += n;
        Ok(s)
    }
    fn u8(&mut self) -> R<u8> { Ok(self.take(1)?[0]) }
    fn i32(&mut self) -> R<i32> { Ok(i32::from_le_bytes(self.take(4)?.try_into().unwrap())) }
    fn u32(&mut self) -> R<u32> { Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap())) }
    fn g16(&mut self) -> R<[u8; 16]> { Ok(self.take(16)?.try_into().unwrap()) }
    pub fn fstr(&mut self) -> R<FStr> {
        let n = self.i32()?;
        if n == 0 { return Ok(FStr { s: String::new(), wide: false, zero_len: true }); }
        if n > 0 {
            if n > 1 << 20 { return Err(format!("bad string len {n} at {}", self.p - 4)); }
            let b = self.take(n as usize)?;
            if *b.last().unwrap() != 0 { return Err(format!("string not null-terminated at {}", self.p)); }
            let s = std::str::from_utf8(&b[..b.len() - 1]).map_err(|_| format!("bad ascii at {}", self.p))?;
            Ok(FStr { s: s.into(), wide: false, zero_len: false })
        } else {
            let n = n.unsigned_abs() as usize;
            if n > 1 << 20 { return Err(format!("bad wide len at {}", self.p - 4)); }
            let b = self.take(n * 2)?;
            let w: Vec<u16> = b.chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
            if w[n - 1] != 0 { return Err(format!("wide string not null-terminated at {}", self.p)); }
            let s = String::from_utf16(&w[..n - 1]).map_err(|_| format!("bad wide string at {}", self.p))?;
            Ok(FStr { s, wide: true, zero_len: false })
        }
    }
    fn guid_opt(&mut self) -> R<Option<[u8; 16]>> {
        Ok(match self.u8()? { 0 => None, 1 => Some(self.g16()?), x => return Err(format!("bad hasguid {x} at {}", self.p - 1)) })
    }

    /// Property list ending with "None".
    pub fn props(&mut self) -> R<Vec<Prop>> {
        let mut v = vec![];
        loop {
            let name = self.fstr()?;
            if name.s == "None" { return Ok(v); }
            v.push(self.prop(name)?);
        }
    }

    fn prop(&mut self, name: FStr) -> R<Prop> {
        let ty = self.fstr()?;
        let size = self.i32()?;
        let idx = self.i32()?;
        if size < 0 { return Err(format!("negative size at {}", self.p)); }
        let head = match ty.s.as_str() {
            "StructProperty" => Head::Struct { sname: self.fstr()?, sguid: self.g16()? },
            "BoolProperty" => Head::Bool(self.u8()?),
            "ByteProperty" => Head::Byte(self.fstr()?),
            "EnumProperty" => Head::Enum(self.fstr()?),
            "ArrayProperty" => Head::Arr(self.fstr()?),
            "SetProperty" => Head::Set(FStr { s: String::new(), wide: false, zero_len: true }), // SoD2: no inner type stored
            "MapProperty" => Head::Map(FStr { s: String::new(), wide: false, zero_len: true }, FStr { s: String::new(), wide: false, zero_len: true }), // SoD2: no key/value types stored
            _ => Head::Plain,
        };
        let guid = self.guid_opt()?;
        let raw = self.take(size as usize)?;
        let val = parse_val(&ty.s, &head, raw);
        Ok(Prop { name, ty, idx, head, guid, val })
    }
}

/// Parse a value; fall back to raw when the parse does not use exactly all bytes.
fn parse_val(ty: &str, head: &Head, raw: &[u8]) -> Val {
    let mut c = Cur { b: raw, p: 0 };
    let e = match exact_val(ty, head, &mut c) {
        Ok(v) => return v,
        Err(e) => e,
    };
    if std::env::var("SOD2SAVE_DEBUG").is_ok() && e != "native" && e != "text" {
        report_raw(&format!("{ty} {head:?}"), &c, &e);
    }
    Val::Raw(raw.to_vec())
}

fn exact_val(ty: &str, head: &Head, c: &mut Cur) -> R<Val> {
    let len = c.b.len();
    let v = match (ty, head) {
        ("BoolProperty", _) => Val::None,
        ("StructProperty", Head::Struct { sname, .. }) if is_native(&sname.s) => {
            return Err("native".into())
        }
        ("StructProperty", Head::Struct { .. }) => Val::Props(c.props()?),
        ("SetProperty", Head::Set(_)) => set_val(c)?,
        ("ArrayProperty", Head::Arr(inner)) if inner.s == "StructProperty" => struct_array(c)?,
        ("ArrayProperty", Head::Arr(inner)) => plain_array(&inner.s, c)?,
        ("MapProperty", Head::Map(k, v)) => map_val(&k.s, &v.s, c)?,
        ("ByteProperty", _) if len == 1 => Val::U8(c.u8()?),
        ("ByteProperty", _) => Val::Str(c.fstr()?),
        ("TextProperty", _) => return Err("text".into()),
        (t, _) => elem(t, c)?,
    };
    if c.p != len { return Err("left over".into()); }
    Ok(v)
}

/// Set: the save does not store the element type, every known set holds strings.
fn set_val(c: &mut Cur) -> R<Val> {
    if c.u32()? != 0 { return Err("set removed".into()); }
    let n = c.u32()? as usize;
    let mut items = Vec::with_capacity(c.room(n));
    for _ in 0..n { items.push(Val::Str(c.fstr()?)); }
    if c.p != c.b.len() { return Err("set elems".into()); }
    Ok(Val::Arr { tag: None, items })
}

fn struct_array(c: &mut Cur) -> R<Val> {
    let n = c.u32()? as usize;
    let name = c.fstr()?; let t = c.fstr()?; let sz = c.i32()?; let idx = c.i32()?;
    let sname = c.fstr()?; let sguid = c.g16()?; let guid = c.guid_opt()?;
    let start = c.p;
    let mut items = Vec::with_capacity(c.room(n));
    if is_native(&sname.s) {
        if n > 0 && sz as usize % n != 0 { return Err("native size".into()); }
        let each = if n > 0 { sz as usize / n } else { 0 };
        for _ in 0..n { items.push(Val::Raw(c.take(each)?.to_vec())); }
    } else {
        for _ in 0..n { items.push(Val::Props(c.props()?)); }
    }
    if c.p - start != sz as usize { return Err("inner size".into()); }
    Ok(Val::Arr { tag: Some(InnerTag { name, ty: t, idx, sname, sguid, guid }), items })
}

fn plain_array(inner: &str, c: &mut Cur) -> R<Val> {
    let n = c.u32()? as usize;
    let byte_arr = inner == "ByteProperty" && c.b.len() == 4 + n;
    let mut items = Vec::with_capacity(c.room(n));
    for _ in 0..n { items.push(if byte_arr { Val::U8(c.u8()?) } else { elem(inner, c)? }); }
    Ok(Val::Arr { tag: None, items })
}

fn map_val(key: &str, val: &str, c: &mut Cur) -> R<Val> {
    let removed = c.u32()?;
    if removed != 0 { return Err("map removed".into()); }
    let n = c.u32()? as usize;
    let mut entries = Vec::with_capacity(c.room(n));
    for _ in 0..n {
        let k = map_elem(key, c)?;
        entries.push((k, map_elem(val, c)?));
    }
    Ok(Val::Map { removed, entries })
}

/// Debug text (SOD2SAVE_DEBUG): where the parse stopped and the bytes around it.
fn report_raw(what: &str, c: &Cur, e: &str) {
    let raw = c.b;
    let z = (c.p + 60).min(raw.len());
    let s: String = raw[c.p.saturating_sub(120)..z]
        .iter()
        .map(|&x| if (0x20..0x7f).contains(&x) { x as char } else { '.' })
        .collect();
    let near = &raw[c.p.saturating_sub(24)..z];
    eprintln!("raw {what} len {}: {e} (at {})\n   {s}\n   {near:02x?}", raw.len(), c.p);
}

fn is_native(s: &str) -> bool {
    matches!(s, "Guid" | "DateTime" | "Timespan" | "Vector" | "Vector2D" | "Vector4" | "Rotator" | "Quat" | "LinearColor" | "Color" | "IntPoint" | "IntVector" | "Box" | "Box2D" | "UniqueNetIdRepl" | "SoftObjectPath" | "SoftClassPath" | "GameplayTagContainer" | "GameplayTag")
}

fn elem(t: &str, c: &mut Cur) -> R<Val> {
    Ok(match t {
        "IntProperty" => Val::I32(c.i32()?),
        "UInt32Property" => Val::U32(c.u32()?),
        "FloatProperty" => Val::F32(f32::from_le_bytes(c.take(4)?.try_into().unwrap())),
        "DoubleProperty" => Val::F64(f64::from_le_bytes(c.take(8)?.try_into().unwrap())),
        "Int64Property" => Val::I64(i64::from_le_bytes(c.take(8)?.try_into().unwrap())),
        "UInt64Property" => Val::U64(u64::from_le_bytes(c.take(8)?.try_into().unwrap())),
        "Int16Property" => Val::I16(i16::from_le_bytes(c.take(2)?.try_into().unwrap())),
        "UInt16Property" => Val::U16(u16::from_le_bytes(c.take(2)?.try_into().unwrap())),
        "Int8Property" => Val::I8(c.u8()? as i8),
        "BoolProperty" => Val::U8(c.u8()?),
        "StrProperty" | "NameProperty" | "ObjectProperty" | "EnumProperty" | "ByteProperty" | "SoftObjectProperty" | "ClassProperty" | "AssetObjectProperty" | "AssetClassProperty" | "LazyObjectProperty" => Val::Str(c.fstr()?),
        "TextProperty" => Val::Raw(text_raw(c)?),
        _ => return Err(format!("unknown elem {t}")),
    })
}

/// Map keys/values: struct type is not stored. Guid if 16 bytes do not start a property list.
fn map_elem(t: &str, c: &mut Cur) -> R<Val> {
    if t != "StructProperty" { return elem(t, c); }
    let save = c.p;
    if let Ok(v) = c.props() { return Ok(Val::Props(v)); }
    c.p = save;
    Ok(Val::Raw(c.take(16)?.to_vec()))
}

fn text_raw(c: &mut Cur) -> R<Vec<u8>> {
    let s = c.p;
    let _flags = c.u32()?;
    match c.u8()? as i8 {
        -1 => { if c.u32()? != 0 { c.fstr()?; } }
        0 => { c.fstr()?; c.fstr()?; c.fstr()?; }
        11 => { c.fstr()?; c.fstr()?; }
        h => return Err(format!("text history {h}")),
    }
    Ok(c.b[s..c.p].to_vec())
}

// ---------- writing ----------
pub fn wfstr(w: &mut Vec<u8>, s: &FStr) {
    if s.s.is_empty() && s.zero_len { w.extend_from_slice(&0i32.to_le_bytes()); return; }
    if s.wide {
        let u: Vec<u16> = s.s.encode_utf16().chain([0]).collect();
        w.extend_from_slice(&(-(u.len() as i32)).to_le_bytes());
        for x in u { w.extend_from_slice(&x.to_le_bytes()); }
    } else {
        w.extend_from_slice(&((s.s.len() + 1) as i32).to_le_bytes());
        w.extend_from_slice(s.s.as_bytes());
        w.push(0);
    }
}
fn wguid(w: &mut Vec<u8>, g: &Option<[u8; 16]>) { match g { None => w.push(0), Some(g) => { w.push(1); w.extend_from_slice(g); } } }

pub fn write_props(w: &mut Vec<u8>, ps: &[Prop]) {
    for p in ps { write_prop(w, p); }
    wfstr(w, &FStr::new("None"));
}
fn write_prop(w: &mut Vec<u8>, p: &Prop) {
    let mut v = Vec::new();
    write_val(&mut v, &p.val, &p.head);
    wfstr(w, &p.name);
    wfstr(w, &p.ty);
    w.extend_from_slice(&(v.len() as i32).to_le_bytes());
    w.extend_from_slice(&p.idx.to_le_bytes());
    match &p.head {
        Head::Plain => {}
        Head::Struct { sname, sguid } => { wfstr(w, sname); w.extend_from_slice(sguid); }
        Head::Bool(b) => w.push(*b),
        Head::Byte(s) | Head::Enum(s) | Head::Arr(s) => wfstr(w, s),
        Head::Set(_) => {}
        Head::Map(..) => {}
    }
    wguid(w, &p.guid);
    w.extend_from_slice(&v);
}
fn write_val(w: &mut Vec<u8>, v: &Val, head: &Head) {
    match v {
        Val::None => {}
        Val::Raw(b) => w.extend_from_slice(b),
        Val::Props(ps) => write_props(w, ps),
        Val::I32(x) => w.extend_from_slice(&x.to_le_bytes()),
        Val::U32(x) => w.extend_from_slice(&x.to_le_bytes()),
        Val::I64(x) => w.extend_from_slice(&x.to_le_bytes()),
        Val::U64(x) => w.extend_from_slice(&x.to_le_bytes()),
        Val::F32(x) => w.extend_from_slice(&x.to_le_bytes()),
        Val::F64(x) => w.extend_from_slice(&x.to_le_bytes()),
        Val::I16(x) => w.extend_from_slice(&x.to_le_bytes()),
        Val::U16(x) => w.extend_from_slice(&x.to_le_bytes()),
        Val::U8(x) => w.push(*x),
        Val::I8(x) => w.push(*x as u8),
        Val::Str(s) => wfstr(w, s),
        Val::Arr { tag, items } => {
            if matches!(head, Head::Set(_)) { w.extend_from_slice(&0u32.to_le_bytes()); }
            w.extend_from_slice(&(items.len() as u32).to_le_bytes());
            if let Some(t) = tag {
                let mut body = Vec::new();
                for it in items { write_val(&mut body, it, &Head::Plain); }
                wfstr(w, &t.name); wfstr(w, &t.ty);
                w.extend_from_slice(&(body.len() as i32).to_le_bytes());
                w.extend_from_slice(&t.idx.to_le_bytes());
                wfstr(w, &t.sname); w.extend_from_slice(&t.sguid); wguid(w, &t.guid);
                w.extend_from_slice(&body);
            } else {
                for it in items { write_val(w, it, &Head::Plain); }
            }
        }
        Val::Map { removed, entries } => {
            w.extend_from_slice(&removed.to_le_bytes());
            w.extend_from_slice(&(entries.len() as u32).to_le_bytes());
            for (a, b) in entries { write_val(w, a, &Head::Plain); write_val(w, b, &Head::Plain); }
        }
    }
}

// ---------- dump ----------
impl Prop {
    pub fn dump(&self, f: &mut fmt::Formatter, d: usize) -> fmt::Result {
        let pad = "  ".repeat(d);
        let extra = match &self.head {
            Head::Struct { sname, .. } => format!("<{sname}>"),
            Head::Bool(b) => format!("= {b}"),
            Head::Byte(s) | Head::Enum(s) => format!("<{s}>"),
            Head::Arr(s) | Head::Set(s) => format!("<{s}>"),
            Head::Map(a, b) => format!("<{a},{b}>"),
            Head::Plain => String::new(),
        };
        write!(f, "{pad}{}{} {}{extra}", self.name, if self.idx != 0 { format!("[{}]", self.idx) } else { String::new() }, self.ty.s.trim_end_matches("Property"))?;
        dump_val(f, &self.val, d)
    }
}
fn dump_val(f: &mut fmt::Formatter, v: &Val, d: usize) -> fmt::Result {
    let pad = "  ".repeat(d + 1);
    match v {
        Val::Props(ps) => { writeln!(f)?; for p in ps { p.dump(f, d + 1)?; } Ok(()) }
        Val::Arr { items, .. } => {
            writeln!(f, " [{}]", items.len())?;
            for (i, it) in items.iter().enumerate() { write!(f, "{pad}#{i}")?; dump_val(f, it, d + 1)?; }
            Ok(())
        }
        Val::Map { entries, .. } => {
            writeln!(f, " {{{}}}", entries.len())?;
            for (i, (a, b)) in entries.iter().enumerate() { write!(f, "{pad}#{i} key")?; dump_val(f, a, d + 1)?; write!(f, "{pad}#{i} val")?; dump_val(f, b, d + 1)?; }
            Ok(())
        }
        Val::Raw(b) => {
            let txt: String = b.iter().map(|&c| if (0x20..0x7f).contains(&c) { c as char } else { '.' }).collect();
            writeln!(f, " raw[{}] {}", b.len(), if b.len() <= 48 { txt } else { format!("{}...", &txt[..48]) })
        }
        Val::Str(s) => writeln!(f, " = \"{s}\""),
        Val::None => writeln!(f),
        x => writeln!(f, " = {}", match x { Val::I32(v) => v.to_string(), Val::U32(v) => v.to_string(), Val::I64(v) => v.to_string(), Val::U64(v) => v.to_string(), Val::F32(v) => v.to_string(), Val::F64(v) => v.to_string(), Val::U8(v) => v.to_string(), Val::I8(v) => v.to_string(), Val::I16(v) => v.to_string(), Val::U16(v) => v.to_string(), _ => String::new() }),
    }
}
