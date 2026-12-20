//! Clone a placed actor (with its components) inside a cooked UE 4.13 map (.umap).
//! Used to add a new base facility slot: copy an existing slot actor, give it a new ID and a new place.
use crate::R;

fn rd(d: &[u8], o: usize) -> i32 {
    i32::from_le_bytes(d[o..o + 4].try_into().unwrap())
}
fn wr(d: &mut [u8], o: usize, v: i32) {
    d[o..o + 4].copy_from_slice(&v.to_le_bytes());
}

/// Offsets (in the file) of the summary fields we must update.
#[derive(Debug, Default)]
pub struct Summary {
    pub total_header: usize,
    pub name_count: usize,
    pub name_off: usize,
    pub export_count: usize,
    pub export_off: usize,
    pub import_count: usize,
    pub import_off: usize,
    pub depends_off: usize,
    pub sar_off: usize,
    pub thumb_off: usize,
    pub gen_count: usize,
    pub gens: usize,
    pub asset_reg: usize,
    pub bulk: usize,
    pub world_tile: usize,
    pub end: usize,
}

fn fstring_len(d: &[u8], o: usize) -> usize {
    let n = rd(d, o);
    4 + if n < 0 { (-n) as usize * 2 } else { n as usize }
}

pub fn summary(d: &[u8]) -> R<Summary> {
    if rd(d, 0) as u32 != 0x9E2A83C1 {
        return Err("not a package".into());
    }
    let legacy = rd(d, 4);
    let mut p = 20;
    let cv = rd(d, p) as usize;
    p += 4 + cv * 20;
    let mut s = Summary {
        total_header: p,
        ..Default::default()
    };
    p += 4;
    p += fstring_len(d, p); // folder name
    p += 4; // flags
    s.name_count = p;
    s.name_off = p + 4;
    p += 8;
    p += 8; // gatherable text
    s.export_count = p;
    s.export_off = p + 4;
    p += 8;
    s.import_count = p;
    s.import_off = p + 4;
    p += 8;
    s.depends_off = p;
    p += 4;
    p += 4;
    s.sar_off = p;
    p += 4; // string asset references count, offset
    s.thumb_off = p;
    p += 4;
    p += 16; // guid
    s.gen_count = p;
    let g = rd(d, p) as usize;
    p += 4;
    s.gens = p;
    p += g * 8;
    for _ in 0..2 {
        p += 10;
        p += fstring_len(d, p);
    } // saved-by and compatible engine versions
    p += 4; // compression flags
    let cc = rd(d, p) as usize;
    p += 4 + cc * 16;
    p += 4; // package source
    let ap = rd(d, p) as usize;
    p += 4;
    for _ in 0..ap {
        p += fstring_len(d, p);
    }
    if legacy > -7 {
        let n = rd(d, p) as usize;
        p += 4 + n * 4;
    }
    s.asset_reg = p;
    p += 4;
    s.bulk = p;
    p += 8;
    s.world_tile = p;
    p += 4;
    let ch = rd(d, p) as usize;
    p += 4 + ch * 4;
    s.end = p;
    Ok(s)
}

pub fn info(d: &[u8]) -> R<String> {
    let s = summary(d)?;
    let v = |o: usize| rd(d, o);
    Ok(format!("{s:?}\nheader {} names {}@{} exports {}@{} imports {}@{} depends @{} sar @{} thumb @{} gens {} assetreg @{} bulk @{} worldtile @{} summary end {}",
        v(s.total_header), v(s.name_count), v(s.name_off), v(s.export_count), v(s.export_off), v(s.import_count), v(s.import_off),
        v(s.depends_off), v(s.sar_off), v(s.thumb_off), v(s.gen_count), v(s.asset_reg), i64::from_le_bytes(d[s.bulk..s.bulk + 8].try_into()?), v(s.world_tile), s.end))
}

pub struct Pkg {
    pub names: Vec<String>,
    pub imports: Vec<(String, String, i32)>,
    pub exports: Vec<Exp>,
    pub s: Summary,
}
/// One export entry (72 bytes in UE 4.13).
#[derive(Clone, Debug)]
pub struct Exp {
    pub at: usize,
    pub class: i32,
    pub sup: i32,
    pub outer: i32,
    pub name: i32,
    pub num: i32,
    pub flags: u32,
    pub size: usize,
    pub off: usize,
}

impl Pkg {
    pub fn read(d: &[u8]) -> R<Pkg> {
        let s = summary(d)?;
        let mut names = vec![];
        let mut p = rd(d, s.name_off) as usize;
        for _ in 0..rd(d, s.name_count) {
            let n = rd(d, p);
            let txt = if n < 0 {
                let w: Vec<u16> = d[p + 4..p + 4 + (-n) as usize * 2]
                    .chunks(2)
                    .map(|c| u16::from_le_bytes([c[0], c[1]]))
                    .collect();
                String::from_utf16_lossy(&w)
            } else {
                String::from_utf8_lossy(&d[p + 4..p + 4 + n as usize]).into_owned()
            };
            names.push(txt.trim_end_matches('\0').to_string());
            p += fstring_len(d, p) + 4;
        }
        let mut imports = vec![];
        let io = rd(d, s.import_off) as usize;
        for i in 0..rd(d, s.import_count) as usize {
            let e = io + 28 * i;
            imports.push((
                names[rd(d, e + 8) as usize].clone(),
                names[rd(d, e + 20) as usize].clone(),
                rd(d, e + 16),
            ));
        }
        let mut exports = vec![];
        let eo = rd(d, s.export_off) as usize;
        for i in 0..rd(d, s.export_count) as usize {
            let e = eo + 72 * i;
            exports.push(Exp {
                at: e,
                class: rd(d, e),
                sup: rd(d, e + 4),
                outer: rd(d, e + 8),
                name: rd(d, e + 12),
                num: rd(d, e + 16),
                flags: rd(d, e + 20) as u32,
                size: rd(d, e + 24) as usize,
                off: rd(d, e + 28) as usize,
            });
        }
        Ok(Pkg {
            names,
            imports,
            exports,
            s,
        })
    }
    pub fn obj(&self, i: i32) -> String {
        if i < 0 {
            self.imports
                .get((-i - 1) as usize)
                .map(|x| x.1.clone())
                .unwrap_or("?".into())
        } else if i > 0 {
            self.exports
                .get(i as usize - 1)
                .map(|e| self.ename(e))
                .unwrap_or("?".into())
        } else {
            "null".into()
        }
    }
    pub fn ename(&self, e: &Exp) -> String {
        let b = &self.names[e.name as usize];
        if e.num > 0 {
            format!("{b}_{}", e.num - 1)
        } else {
            b.clone()
        }
    }
    /// Export `first` (1-based) and everything under it, parents before children.
    fn with_children(&self, first: usize) -> Vec<usize> {
        let mut set = vec![first];
        let mut k = 0;
        while k < set.len() {
            let o = set[k] as i32;
            for (i, e) in self.exports.iter().enumerate() {
                if e.outer == o && !set.contains(&(i + 1)) {
                    set.push(i + 1);
                }
            }
            k += 1;
        }
        set
    }
    pub fn list(&self) -> String {
        let mut o = String::new();
        for (i, e) in self.exports.iter().enumerate() {
            o += &format!(
                "{} {} [{}] outer={} flags={:x} size={} off={}\n",
                i + 1,
                self.ename(e),
                self.obj(e.class),
                e.outer,
                e.flags,
                e.size,
                e.off
            );
        }
        o
    }
}

/// Walk tagged properties from p to None. Returns (end after None, tags: (tag start, value start, size, name, type, inner type)).
pub fn walk(
    d: &[u8],
    names: &[String],
    mut p: usize,
) -> R<(usize, Vec<(usize, usize, usize, String, String, String)>)> {
    let nm = |o: usize| names.get(rd(d, o) as usize).cloned().unwrap_or_default();
    let mut v = vec![];
    loop {
        if p + 8 > d.len() {
            return Err("eof in props".into());
        }
        let n = nm(p);
        if n == "None" {
            return Ok((p + 8, v));
        }
        let (t, s) = (nm(p + 8), rd(d, p + 16) as usize);
        let b = match t.as_str() {
            "StructProperty" => 24,
            "BoolProperty" => 1,
            "ByteProperty" | "EnumProperty" | "ArrayProperty" | "SetProperty" => 8,
            "MapProperty" => 16,
            _ => 0,
        };
        let inner = if matches!(
            t.as_str(),
            "ArrayProperty"
                | "StructProperty"
                | "ByteProperty"
                | "EnumProperty"
                | "SetProperty"
                | "MapProperty"
        ) {
            nm(p + 24)
        } else {
            String::new()
        };
        let vs = p + 24 + b + 1 + if d[p + 24 + b] != 0 { 16 } else { 0 };
        v.push((p, vs, s, n, t, inner));
        p = vs + s;
    }
}

/// Level export: offset of the Actors array count (after props, None and the 4-byte guid flag).
pub fn level_actors(d: &[u8], p: &Pkg, li: usize) -> R<(usize, usize)> {
    let e = &p.exports[li - 1];
    let (end, _) = walk(d, &p.names, e.off)?;
    let at = end + 4;
    let n = rd(d, at) as usize;
    for k in 0..n {
        let x = rd(d, at + 4 + 4 * k);
        if x < 0 || x as usize > p.exports.len() {
            return Err(format!("actor ref {x} bad at {k}").into());
        }
    }
    Ok((at, n))
}

/// Object reference `x` after the exports of `set` are copied behind the `n0` old ones.
fn new_ref(set: &[usize], n0: usize, x: i32) -> i32 {
    if x <= 0 {
        return x;
    }
    match set.iter().position(|&s| s == x as usize) {
        Some(j) => (n0 + j + 1) as i32,
        None => x,
    }
}

fn floats_at(b: &[u8]) -> [f32; 3] {
    [0, 4, 8].map(|o| f32::from_bits(rd(b, o) as u32))
}

fn put_floats(b: &mut [u8], at: usize, v: [f32; 3]) {
    for c in 0..3 {
        let o = at + 4 * c;
        b[o..o + 4].copy_from_slice(&v[c].to_le_bytes());
    }
}

/// The data of the copied exports; see `clone_actor` for the values.
struct CloneJob<'a> {
    d: &'a [u8],
    p: &'a Pkg,
    set: &'a [usize],
    actor: usize,
    id_num: i32,
    pos: [f32; 3],
    rot: Option<[f32; 3]>,
    log: String,
}

impl CloneJob<'_> {
    fn new_ref(&self, x: i32) -> i32 {
        new_ref(self.set, self.p.exports.len(), x)
    }

    /// Data of export `i` (1-based) for the copy.
    fn export(&mut self, i: usize) -> R<Vec<u8>> {
        let e = &self.p.exports[i - 1];
        let mut b = self.d[e.off..e.off + e.size].to_vec();
        let (end, tags) = walk(self.d, &self.p.names, e.off)?;
        let is_root = e.outer == self.actor as i32 && self.p.obj(e.class) == "SceneComponent";
        for (_, vs, _, n, t, inner) in &tags {
            let v = vs - e.off;
            match (t.as_str(), inner.as_str()) {
                ("ObjectProperty", _) => self.object(&mut b, v, e, n),
                ("ArrayProperty", "ObjectProperty") => self.objects(&mut b, v, e, n),
                ("NameProperty", _) if i == self.actor && n == "ID" => {
                    wr(&mut b, v + 4, self.id_num);
                    self.log += &format!("  ID num -> {}\n", self.id_num);
                }
                ("StructProperty", "Vector") if n == "RelativeLocation" && is_root => {
                    put_floats(&mut b, v, self.pos);
                    self.log += &format!("  {} RelativeLocation moved\n", self.p.ename(e));
                }
                ("StructProperty", "Rotator") if n == "RelativeRotation" && is_root => {
                    put_floats(&mut b, v, self.rot.unwrap_or(floats_at(&self.d[*vs..])));
                }
                _ => {}
            }
        }
        self.warn_tail(&b, end - e.off, e);
        Ok(b)
    }

    fn object(&mut self, b: &mut [u8], v: usize, e: &Exp, n: &str) {
        let x = rd(b, v);
        let y = self.new_ref(x);
        if y != x {
            wr(b, v, y);
            self.log += &format!("  {} {n} {x}->{y}\n", self.p.ename(e));
        }
    }

    fn objects(&mut self, b: &mut [u8], v: usize, e: &Exp, n: &str) {
        for j in 0..rd(b, v) as usize {
            let o = v + 4 + 4 * j;
            let y = self.new_ref(rd(b, o));
            wr(b, o, y);
        }
        self.log += &format!("  {} {n}[] remapped\n", self.p.ename(e));
    }

    /// The old file with the new export entries and depends rows in it, offsets moved. No export data, no end tag yet.
    fn headers(&self, num: i32, dep_end: usize) -> R<Vec<u8>> {
        let (d, p) = (self.d, self.p);
        let n0 = p.exports.len();
        let add_ex = self.set.len() * 72;
        let add_dep = self.set.len() * 4;
        let ex_end = rd(d, p.s.export_off) as usize + n0 * 72;
        let delta = add_ex + add_dep;
        let mut o: Vec<u8> = Vec::with_capacity(d.len() + 4096);
        o.extend(&d[..ex_end]);
        for &i in self.set {
            let e = &p.exports[i - 1];
            let mut ent = d[e.at..e.at + 72].to_vec();
            wr(&mut ent, 8, self.new_ref(e.outer));
            if i == self.actor {
                wr(&mut ent, 16, num);
            }
            o.extend(ent);
        }
        o.extend(&d[ex_end..dep_end]);
        o.extend(vec![0u8; add_dep]);
        o.extend(&d[dep_end..d.len() - 4]);
        if rd(d, d.len() - 4) as u32 != 0x9E2A83C1 {
            return Err("no package tag at end".into());
        }
        // shift offsets
        let sh = |o: &mut Vec<u8>, at: usize| {
            let v = rd(o, at);
            if v != 0 {
                wr(o, at, v + delta as i32);
            }
        };
        sh(&mut o, p.s.total_header);
        sh(&mut o, p.s.sar_off);
        sh(&mut o, p.s.asset_reg);
        sh(&mut o, p.s.world_tile);
        wr(
            &mut o,
            p.s.depends_off,
            rd(d, p.s.depends_off) + add_ex as i32,
        );
        wr(&mut o, p.s.export_count, (n0 + self.set.len()) as i32);
        let g = rd(d, p.s.gen_count) as usize;
        if g > 0 {
            let ga = p.s.gens + (g - 1) * 8;
            wr(&mut o, ga, rd(d, ga) + self.set.len() as i32);
        }
        let eo = rd(d, p.s.export_off) as usize;
        for i in 0..n0 {
            let at = eo + 72 * i + 28;
            let v = rd(d, at);
            wr(&mut o, at, v + delta as i32);
        }
        Ok(o)
    }

    /// Native data after the properties: report any int32 that looks like a reference into the set.
    fn warn_tail(&mut self, b: &[u8], from: usize, e: &Exp) {
        for o in from..b.len().saturating_sub(3) {
            let x = rd(b, o);
            if x > 0 && self.set.contains(&(x as usize)) {
                self.log += &format!("  WARN {} tail @{} = {x}\n", self.p.ename(e), o);
            }
        }
    }
}

/// End of the depends map: one int32 array per export.
fn depends_end(d: &[u8], p: &Pkg) -> R<usize> {
    let mut q = rd(d, p.s.depends_off) as usize;
    for _ in 0..p.exports.len() {
        q += 4 + 4 * rd(d, q) as usize;
    }
    if q != rd(d, p.s.sar_off) as usize {
        return Err(format!("depends map end {q} != sar {}", rd(d, p.s.sar_off)).into());
    }
    Ok(q)
}

/// Clone actor `actor` (export name) and its components. New actor gets FName number `num`, its NameProperty `ID`
/// gets FName number `id_num`, its root component RelativeLocation is set to `pos` (RelativeRotation to `rot`). Returns new package bytes.
pub fn clone_actor(
    d: &[u8],
    actor: &str,
    num: i32,
    id_num: i32,
    pos: [f32; 3],
    rot: Option<[f32; 3]>,
) -> R<Vec<u8>> {
    let p = Pkg::read(d)?;
    let a = p
        .exports
        .iter()
        .position(|e| p.ename(e) == actor)
        .ok_or("actor not found")?
        + 1;
    let set = p.with_children(a);
    let n0 = p.exports.len();
    let lvl = p.exports[a - 1].outer as usize;
    if p.ename(&p.exports[lvl - 1]) != "PersistentLevel" {
        return Err("actor outer is not PersistentLevel".into());
    }
    let (la, ln) = level_actors(d, &p, lvl)?;
    let dep_end = depends_end(d, &p)?;
    // cloned export data
    let mut job = CloneJob {
        d,
        p: &p,
        set: &set,
        actor: a,
        id_num,
        pos,
        rot,
        log: String::new(),
    };
    let mut blobs: Vec<Vec<u8>> = vec![];
    for &i in &set {
        blobs.push(job.export(i)?);
    }
    if std::env::var("SOD2PAK_LOG").is_ok() {
        eprint!("{}", job.log);
    }
    let mut o = job.headers(num, dep_end)?;
    let eo = rd(d, p.s.export_off) as usize;
    // new export data at the end
    for (j, b) in blobs.iter().enumerate() {
        let at = eo + 72 * (n0 + j);
        let off = o.len();
        o.extend(b);
        wr(&mut o, at + 24, b.len() as i32);
        wr(&mut o, at + 28, off as i32);
    }
    // level: copy with the new actor appended to Actors
    let le = &p.exports[lvl - 1];
    let mut lb = d[le.off..le.off + le.size].to_vec();
    let ca = la - le.off;
    wr(&mut lb, ca, (ln + 1) as i32);
    lb.splice(
        ca + 4 + 4 * ln..ca + 4 + 4 * ln,
        ((n0 + 1) as i32).to_le_bytes(),
    );
    let loff = o.len();
    o.extend(&lb);
    let lat = eo + 72 * (lvl - 1);
    wr(&mut o, lat + 24, lb.len() as i32);
    wr(&mut o, lat + 28, loff as i32);
    let bulk = o.len() as i64;
    o[p.s.bulk..p.s.bulk + 8].copy_from_slice(&bulk.to_le_bytes());
    o.extend(&d[d.len() - 4..]);
    eprintln!(
        "cloned {} exports (actor -> #{}), level actors {} -> {}, +{} bytes",
        set.len(),
        n0 + 1,
        ln,
        ln + 1,
        o.len() - d.len()
    );
    Ok(o)
}

/// Slot actor facts: (value of its NameProperty ID, root SceneComponent RelativeLocation, RelativeRotation if stored).
pub fn actor_info(d: &[u8], actor: &str) -> R<(String, [f32; 3], Option<[f32; 3]>)> {
    let p = Pkg::read(d)?;
    let a = p
        .exports
        .iter()
        .position(|e| p.ename(e) == actor)
        .ok_or(format!("actor {actor} not found"))?
        + 1;
    let e = &p.exports[a - 1];
    let (_, tags) = walk(d, &p.names, e.off)?;
    let mut id = String::new();
    for (_, vs, _, n, t, _) in &tags {
        if n == "ID" && t == "NameProperty" {
            let b = &p.names[rd(d, *vs) as usize];
            let k = rd(d, vs + 4);
            id = if k > 0 {
                format!("{b}_{}", k - 1)
            } else {
                b.clone()
            };
        }
    }
    let f3 = |o: usize| {
        [0, 1, 2].map(|c| f32::from_le_bytes(d[o + 4 * c..o + 4 * c + 4].try_into().unwrap()))
    };
    for x in &p.exports {
        if x.outer != a as i32 || p.obj(x.class) != "SceneComponent" {
            continue;
        }
        let (_, tags) = walk(d, &p.names, x.off)?;
        let loc = tags
            .iter()
            .find(|t| t.3 == "RelativeLocation")
            .map(|t| f3(t.1));
        let rot = tags
            .iter()
            .find(|t| t.3 == "RelativeRotation")
            .map(|t| f3(t.1));
        if let Some(l) = loc {
            return Ok((id, l, rot));
        }
    }
    Err(format!("no root location for {actor}").into())
}
