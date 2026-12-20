//! Tagged property reader. Every value keeps its file offset, so a patch is in place.
use crate::R;

mod parent;
pub use parent::parent;

#[derive(Clone, Debug, PartialEq)]
pub enum Val {
    F32(f32),
    I32(i32),
    U8(u8),
    Bool(bool),
    Text(String),
}
thread_local! {
    /// when set, TextProperty values are SOH namespace SOH key SOH source (SOH = char 1) (for localization)
    pub static TEXT_KEYS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// when set, Guid values are read as text (the form of the language files: 8-4-4-4-12)
    pub static GUIDS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// text of a Guid as the keys of the language files have it: four little-endian u32
pub fn guid_text(b: &[u8]) -> String {
    let h: String = b.chunks(4).map(|c| c.iter().rev().map(|x| format!("{x:02x}")).collect::<String>()).collect();
    if h.len() != 32 { return String::new(); }
    format!("{}-{}-{}-{}-{}", &h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..])
}

#[derive(Clone, Debug)]
pub struct Prop {
    pub path: String,
    pub off: usize,
    pub val: Val,
}

impl std::fmt::Display for Prop {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{} = {:?} @{}", self.path, self.val, self.off)
    }
}

struct C<'a> {
    d: &'a [u8],
    p: usize,
    names: Vec<String>,
    imports: Vec<String>,
    exports: Vec<String>,
    out: Vec<Prop>,
}

impl<'a> C<'a> {
    fn take(&mut self, n: usize) -> R<&'a [u8]> {
        let s = self
            .d
            .get(self.p..self.p.checked_add(n).ok_or("eof")?)
            .ok_or("eof")?;
        self.p += n;
        Ok(s)
    }
    fn i32(&mut self) -> R<i32> {
        Ok(i32::from_le_bytes(self.take(4)?.try_into()?))
    }
    fn f32(&mut self) -> R<f32> {
        Ok(f32::from_le_bytes(self.take(4)?.try_into()?))
    }
    fn u8(&mut self) -> R<u8> {
        Ok(self.take(1)?[0])
    }
    fn string(&mut self) -> R<String> {
        let n = self.i32()?;
        let b = if n < 0 {
            self.take(n.unsigned_abs() as usize * 2)?
        } else {
            self.take(n as usize)?
        };
        let s = if n < 0 {
            String::from_utf16_lossy(
                &b.chunks(2)
                    .map(|c| u16::from_le_bytes([c[0], c[1]]))
                    .collect::<Vec<_>>(),
            )
        } else {
            String::from_utf8_lossy(b).into_owned()
        };
        Ok(s.trim_end_matches('\0').into())
    }
    fn name(&mut self) -> R<String> {
        let i = self.i32()? as usize;
        let n = self.i32()?;
        let s = self.names.get(i).ok_or("bad name")?;
        Ok(if n > 0 {
            format!("{s}_{}", n - 1)
        } else {
            s.clone()
        })
    }
    fn object(&self, i: i32) -> String {
        let v = if i < 0 {
            self.imports.get((-i - 1) as usize)
        } else if i > 0 {
            self.exports.get(i as usize - 1)
        } else {
            None
        };
        v.cloned().unwrap_or_else(|| "null".into())
    }
    fn push(&mut self, path: &str, off: usize, val: Val) {
        self.out.push(Prop {
            path: path.into(),
            off,
            val,
        });
    }

    fn props(&mut self, prefix: &str) -> R<()> {
        loop {
            let name = self.name()?;
            if name == "None" {
                return Ok(());
            }
            let ty = self.name()?;
            let size = self.i32()? as usize;
            let idx = self.i32()?;
            let mut path = format!("{prefix}{name}");
            if idx > 0 {
                path = format!("{path}#{idx}");
            }
            let (mut sub, mut inner) = (String::new(), String::new());
            match ty.as_str() {
                "StructProperty" => {
                    sub = self.name()?;
                    self.take(16)?;
                }
                "BoolProperty" => {
                    let o = self.p;
                    let b = self.u8()?;
                    self.push(&path, o, Val::Bool(b != 0));
                }
                "ByteProperty" | "EnumProperty" => {
                    self.name()?;
                }
                "ArrayProperty" | "SetProperty" => inner = self.name()?,
                "MapProperty" => {
                    inner = self.name()?;
                    sub = self.name()?;
                }
                _ => {}
            }
            if self.u8()? != 0 {
                self.take(16)?;
            }
            let end = self.p + size;
            if ty != "BoolProperty" && self.value(&path, &ty, size, &sub, &inner).is_err() {
                self.push(
                    &path,
                    end - size,
                    Val::Text(format!("<{ty} {sub}{inner} {size}b>")),
                );
            }
            if end > self.d.len() {
                return Err("eof".into());
            }
            self.p = end;
        }
    }

    fn value(&mut self, path: &str, ty: &str, size: usize, sub: &str, inner: &str) -> R<()> {
        let o = self.p;
        let v = match ty {
            "FloatProperty" => Val::F32(self.f32()?),
            "IntProperty" | "UInt32Property" => Val::I32(self.i32()?),
            "ByteProperty" if size == 1 => Val::U8(self.u8()?),
            "ByteProperty" | "EnumProperty" | "NameProperty" => Val::Text(self.name()?),
            "StrProperty" => Val::Text(self.string()?),
            "ObjectProperty" => {
                let i = self.i32()?;
                Val::Text(self.object(i))
            }
            "AssetObjectProperty" | "AssetClassProperty" => Val::Text(self.string()?),
            "TextProperty" => self.text()?,
            "StructProperty" => return self.structure(path, sub, o + size),
            "ArrayProperty" | "SetProperty" => return self.array(path, ty, size, inner),
            "MapProperty" => return self.map(path, inner, sub),
            _ => return Err("type".into()),
        };
        self.push(path, o, v);
        Ok(())
    }

    fn text(&mut self) -> R<Val> {
        self.i32()?;
        if self.u8()? != 0 {
            return Err("text".into());
        }
        let ns = self.string()?;
        let key = self.string()?;
        let src = self.string()?;
        if !TEXT_KEYS.with(|k| k.get()) {
            return Ok(Val::Text(src));
        }
        let c = char::from(1u8);
        Ok(Val::Text(format!("{c}{ns}{c}{key}{c}{src}")))
    }

    /// Array or set: every element gets the path `path[i]`.
    fn array(&mut self, path: &str, ty: &str, size: usize, inner: &str) -> R<()> {
        let end = self.p + size;
        if ty == "SetProperty" {
            self.i32()?;
        }
        let n = self.i32()?;
        if inner == "StructProperty" {
            let s = self.inner_tag()?;
            for i in 0..n {
                self.structure(&format!("{path}[{i}]"), &s, end)?;
            }
            return Ok(());
        }
        let esize = if n > 0 && inner == "ByteProperty" {
            (size - 4) / n as usize
        } else {
            0
        };
        for i in 0..n {
            self.value(&format!("{path}[{i}]"), inner, esize, "", "")?;
        }
        Ok(())
    }

    /// The tag before the elements of a struct array; returns the struct name.
    fn inner_tag(&mut self) -> R<String> {
        self.name()?;
        self.name()?;
        self.i32()?;
        self.i32()?;
        let s = self.name()?;
        self.take(16)?;
        if self.u8()? != 0 {
            self.take(16)?;
        }
        Ok(s)
    }

    fn map(&mut self, path: &str, key: &str, val: &str) -> R<()> {
        self.i32()?;
        for i in 0..self.i32()? {
            self.map_part(&format!("{path}{{{i}}}.key"), key)?;
            self.map_part(&format!("{path}{{{i}}}.val"), val)?;
        }
        Ok(())
    }

    fn map_part(&mut self, path: &str, ty: &str) -> R<()> {
        if ty == "StructProperty" {
            return self.props(&format!("{path}."));
        }
        let size = if ty == "ByteProperty" { 8 } else { 0 };
        self.value(path, ty, size, "", "")
    }

    fn structure(&mut self, path: &str, s: &str, end: usize) -> R<()> {
        let floats: &[&str] = match s {
            "Vector" | "Rotator" => &["x", "y", "z"],
            "Vector2D" => &["x", "y"],
            "LinearColor" | "Quat" => &["r", "g", "b", "a"],
            "RichCurveKey" => {
                self.take(3)?;
                for n in ["time", "value"] {
                    let o = self.p;
                    let v = self.f32()?;
                    self.push(&format!("{path}.{n}"), o, Val::F32(v));
                }
                self.take(16)?;
                return Ok(());
            }
            "Guid" => {
                let (o, b) = (self.p, self.take(16)?);
                if GUIDS.with(|k| k.get()) {
                    self.push(path, o, Val::Text(guid_text(b)));
                }
                return Ok(());
            }
            "Color" | "DateTime" | "Timespan" | "IntPoint" => {
                if self.p < end {
                    self.take(if s == "Color" { 4 } else { 8 })?;
                }
                return Ok(());
            }
            _ => return self.props(&format!("{path}.")),
        };
        for n in floats {
            let o = self.p;
            let v = self.f32()?;
            self.push(&format!("{path}.{n}"), o, Val::F32(v));
        }
        Ok(())
    }
}

pub fn parse(d: &[u8]) -> R<Vec<Prop>> {
    let mut c = C {
        d,
        p: 0,
        names: vec![],
        imports: vec![],
        exports: vec![],
        out: vec![],
    };
    if c.i32()? as u32 != 0x9E2A83C1 {
        return Err("not a uasset".into());
    }
    c.take(16)?; // legacy, ue3, ue4, licensee
    let custom = c.i32()? as usize;
    c.take(custom * 20)?;
    c.i32()?; // header size
    c.string()?;
    c.i32()?; // flags
    let (nn, no) = (c.i32()?, c.i32()?);
    c.take(8)?; // gatherable text
    let (en, eo) = (c.i32()?, c.i32()?);
    let (imn, imo) = (c.i32()?, c.i32()?);
    c.p = no as usize;
    for _ in 0..nn {
        let s = c.string()?;
        c.take(4)?;
        c.names.push(s);
    }
    c.p = imo as usize;
    for _ in 0..imn {
        c.take(20)?;
        let n = c.name()?;
        c.imports.push(n);
    }
    c.p = eo as usize;
    let mut ex = vec![];
    for _ in 0..en {
        let start = c.p;
        let class = c.i32()?;
        c.take(8)?;
        let name = c.name()?;
        c.i32()?;
        let (size, off) = (c.i32()?, c.i32()?);
        c.p = start + 72;
        c.exports.push(name.clone());
        ex.push((class, name, size as usize, off as usize));
    }
    for (class, name, size, off) in ex {
        let class = c.object(class);
        c.p = off;
        let prefix = format!("{name}:{class}.");
        if let Err(e) = c.props(&prefix) {
            c.push(&prefix, off, Val::Text(format!("<stop: {e}>")));
            continue;
        }
        if class.ends_with("DataTable") && c.p + 8 <= off + size {
            c.i32()?;
            for _ in 0..c.i32()? {
                let row = c.name()?;
                c.props(&format!("{prefix}[{row}]."))?;
            }
        }
    }
    Ok(c.out)
}

/// Header info for edits: name table and export table (entry file offset, SerialSize, SerialOffset). UE 4.13 layout,
/// export entry 72 bytes with SerialSize at +24 and SerialOffset at +28 (int32), as `parse` reads it.
pub struct Header {
    pub names: Vec<String>,
    pub exports: Vec<(usize, usize, usize)>,
}
pub fn header(d: &[u8]) -> R<Header> {
    let mut c = C {
        d,
        p: 0,
        names: vec![],
        imports: vec![],
        exports: vec![],
        out: vec![],
    };
    if c.i32()? as u32 != 0x9E2A83C1 {
        return Err("not a uasset".into());
    }
    c.take(16)?;
    let custom = c.i32()? as usize;
    c.take(custom * 20)?;
    c.i32()?;
    c.string()?;
    c.i32()?;
    let (nn, no) = (c.i32()?, c.i32()?);
    c.take(8)?;
    let (en, eo) = (c.i32()?, c.i32()?);
    c.p = no as usize;
    for _ in 0..nn {
        let s = c.string()?;
        c.take(4)?;
        c.names.push(s);
    }
    let mut ex = vec![];
    for i in 0..en as usize {
        let e = eo as usize + 72 * i;
        let rd = |o: usize| -> R<usize> {
            Ok(i32::from_le_bytes(d.get(o..o + 4).ok_or("eof")?.try_into()?) as usize)
        };
        ex.push((e, rd(e + 24)?, rd(e + 28)?));
    }
    Ok(Header {
        names: c.names,
        exports: ex,
    })
}

/// One property in a file: tag start, value start, value size, name, type.
type TagAt = (usize, usize, usize, String, String);

/// Copy of an array element that starts at file offset `at`, made unique with its 1-based place `nth`.
fn element_copy(src: &[u8], at: usize, tags: &[TagAt], nth: usize) -> Vec<u8> {
    let mut el = src.to_vec();
    // edit from the end so earlier offsets stay valid
    for &(t, v, s, _, ref ty) in tags.iter().rev() {
        let (t, v) = (t - at, v - at);
        if ty == "NameProperty" {
            el[v + 4..v + 8].copy_from_slice(&(nth as i32).to_le_bytes());
        }
        if ty != "StrProperty" {
            continue;
        }
        let len = i32::from_le_bytes(el[v..v + 4].try_into().unwrap());
        if len <= 1 {
            continue;
        }
        let old = String::from_utf8_lossy(&el[v + 4..v + 4 + len as usize - 1]).into_owned();
        let base = old.trim_end_matches(|c: char| c.is_ascii_digit());
        // no trailing digits: append the index (keeps UI names unique)
        let new = format!("{base}{nth}\0");
        let mut nv = (new.len() as i32).to_le_bytes().to_vec();
        nv.extend_from_slice(new.as_bytes());
        el.splice(v..v + s, nv.iter().cloned());
        el[t + 16..t + 20].copy_from_slice(&(nv.len() as i32).to_le_bytes());
    }
    el
}

/// Grow a top-level array of structs in one export: copy element `src` until the array has `count` elements.
/// In each copy, NameProperty values get FName number = new index + 1 (unique IDs, e.g. "Outpost8_8"), and
/// StrProperty values ending in digits get those digits replaced by the new 1-based index. Fixes the tag sizes,
/// the export SerialSize, later SerialOffsets and BulkDataStartOffset (UE 4.13, summary field at `bulk_at`).
pub fn grow_array(d: &[u8], prop: &str, src: usize, count: usize, bulk_at: usize) -> R<Vec<u8>> {
    let h = header(d)?;
    let ni = |s: &str| h.names.iter().position(|n| n == s);
    let none = ni("None").ok_or("no None")? as i32;
    let pid = ni(prop).ok_or("prop name not in name map")? as i32;
    let rd = |o: usize| i32::from_le_bytes(d[o..o + 4].try_into().unwrap());
    let nm = |o: usize| h.names.get(rd(o) as usize).cloned().unwrap_or_default();
    // tag header length after Name, Type, Size, Index (24 bytes)
    let extra = |o: usize, ty: &str| -> usize {
        let b = match ty {
            "StructProperty" => 24,
            "BoolProperty" => 1,
            "ByteProperty" | "EnumProperty" | "ArrayProperty" | "SetProperty" => 8,
            "MapProperty" => 16,
            _ => 0,
        };
        b + 1 + if d[o + 24 + b] != 0 { 16 } else { 0 }
    };
    // walk props from p until None; returns end (after None) and list of (tag start, value start, size, name, type)
    let walk = |mut p: usize| -> R<(usize, Vec<TagAt>)> {
        let mut v = vec![];
        loop {
            if rd(p) == none {
                return Ok((p + 8, v));
            }
            let (n, t, s) = (nm(p), nm(p + 8), rd(p + 16) as usize);
            let vs = p + 24 + extra(p, &t);
            v.push((p, vs, s, n, t));
            p = vs + s;
            if p > d.len() {
                return Err("eof".into());
            }
        }
    };
    for (ei, &(entry, size, off)) in h.exports.iter().enumerate() {
        let (_, props) = match walk(off) {
            Ok(x) => x,
            Err(_) => continue,
        };
        let Some(&(tag, vs, asize, _, _)) = props
            .iter()
            .find(|x| rd(x.0) == pid && x.4 == "ArrayProperty")
        else {
            continue;
        };
        let n = rd(vs) as usize;
        if src >= n || count <= n {
            return Err(format!("array has {n}, src {src}, count {count}").into());
        }
        let itag = vs + 4; // inner tag
        let es0 = itag + 24 + extra(itag, "StructProperty");
        let mut starts = vec![es0];
        for _ in 0..n {
            let (e, _) = walk(*starts.last().unwrap())?;
            starts.push(e);
        }
        let (a, b) = (starts[src], starts[src + 1]);
        let (_, eprops) = walk(a)?;
        let mut add = Vec::new();
        for k in n..count {
            let el = element_copy(&d[a..b], a, &eprops, k + 1);
            add.extend(el);
        }
        let delta = add.len();
        let at = starts[n];
        let mut o = d[..at].to_vec();
        o.extend(&add);
        o.extend(&d[at..]);
        let w = |o: &mut Vec<u8>, p: usize, v: i32| o[p..p + 4].copy_from_slice(&v.to_le_bytes());
        w(&mut o, tag + 16, (asize + delta) as i32);
        w(&mut o, vs, count as i32);
        w(&mut o, itag + 16, rd(itag + 16) + delta as i32);
        w(&mut o, entry + 24, (size + delta) as i32);
        for &(e2, _, off2) in &h.exports {
            if off2 > off {
                w(&mut o, e2 + 28, (off2 + delta) as i32);
            }
        }
        let bulk = i64::from_le_bytes(d[bulk_at..bulk_at + 8].try_into()?);
        if bulk as usize >= at {
            o[bulk_at..bulk_at + 8].copy_from_slice(&(bulk + delta as i64).to_le_bytes());
        }
        eprintln!("export {ei}: {n} -> {count} elements, +{delta} bytes");
        return Ok(o);
    }
    Err("array not found".into())
}
