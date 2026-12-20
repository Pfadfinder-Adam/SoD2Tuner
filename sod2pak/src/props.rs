//! Tagged-property tree for cooked UE 4.13 packages, and package edits.
//! Read an export's properties into a tree, change it, write it back: every tag size is recomputed.
//! Package edits fix the summary offsets, the export table, the generations and BulkDataStartOffset.
//! New names are copied as raw entries (string + the two hashes) from other cooked files, so the hashes stay right.
use crate::{clone::summary, names::name_entries, R};

fn rd(d: &[u8], o: usize) -> i32 {
    i32::from_le_bytes(d[o..o + 4].try_into().unwrap())
}
fn wr(d: &mut [u8], o: usize, v: i32) {
    d[o..o + 4].copy_from_slice(&v.to_le_bytes());
}

/// FName: name table index, number (0 = no number, n = "_<n-1>").
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct N(pub i32, pub i32);
impl N {
    fn at(d: &[u8], o: usize) -> N {
        N(rd(d, o), rd(d, o + 4))
    }
    fn put(&self, v: &mut Vec<u8>) {
        v.extend(self.0.to_le_bytes());
        v.extend(self.1.to_le_bytes());
    }
}

#[derive(Clone, Debug)]
pub enum Head {
    Plain,
    Bool(u8),
    Byte(N),
    Struct(N, [u8; 16]),
    Array(N),
    Raw(Vec<u8>),
}

/// Inner tag of an array of structs.
#[derive(Clone, Debug)]
pub struct Inner {
    pub name: N,
    pub ty: N,
    pub idx: i32,
    pub sname: N,
    pub guid: [u8; 16],
}

#[derive(Clone, Debug)]
pub enum V {
    Raw(Vec<u8>),
    Struct(Vec<Tag>),
    StructArray(Inner, Vec<Vec<Tag>>),
}

#[derive(Clone, Debug)]
pub struct Tag {
    pub name: N,
    pub ty: N,
    pub idx: i32,
    pub head: Head,
    pub pguid: Option<[u8; 16]>,
    pub val: V,
}

/// Struct types that are stored as plain bytes, not as tagged properties.
const BINARY: &[&str] = &[
    "Vector",
    "Rotator",
    "Vector2D",
    "Vector4",
    "LinearColor",
    "Color",
    "Quat",
    "Guid",
    "IntPoint",
    "IntVector",
    "DateTime",
    "Timespan",
    "RichCurveKey",
    "Box",
    "Box2D",
    "Plane",
    "Matrix",
    "Transform",
    "SoftObjectPath",
    "StringAssetReference",
    "LevelSequenceObjectReferenceMap",
];

pub struct Reader<'a> {
    pub d: &'a [u8],
    pub names: Vec<String>,
}

impl<'a> Reader<'a> {
    pub fn new(d: &'a [u8]) -> R<Self> {
        Ok(Reader {
            d,
            names: name_entries(d)?.into_iter().map(|e| e.2).collect(),
        })
    }
    fn s(&self, n: N) -> &str {
        self.names
            .get(n.0 as usize)
            .map(|s| s.as_str())
            .unwrap_or("")
    }

    /// Tags from `p` up to and including None. Returns the tags and the position after None.
    pub fn props(&self, mut p: usize) -> R<(Vec<Tag>, usize)> {
        let d = self.d;
        let mut v = vec![];
        loop {
            if p + 8 > d.len() {
                return Err("eof".into());
            }
            let name = N::at(d, p);
            if self.s(name) == "None" {
                return Ok((v, p + 8));
            }
            let ty = N::at(d, p + 8);
            let (size, idx) = (rd(d, p + 16) as usize, rd(d, p + 20));
            let mut q = p + 24;
            let tys = self.s(ty).to_string();
            let head = match tys.as_str() {
                "StructProperty" => {
                    let g: [u8; 16] = d[q + 8..q + 24].try_into()?;
                    let h = Head::Struct(N::at(d, q), g);
                    q += 24;
                    h
                }
                "BoolProperty" => {
                    let h = Head::Bool(d[q]);
                    q += 1;
                    h
                }
                "ByteProperty" | "EnumProperty" => {
                    let h = Head::Byte(N::at(d, q));
                    q += 8;
                    h
                }
                "ArrayProperty" => {
                    let h = Head::Array(N::at(d, q));
                    q += 8;
                    h
                }
                "SetProperty" => {
                    let h = Head::Raw(d[q..q + 8].to_vec());
                    q += 8;
                    h
                }
                "MapProperty" => {
                    let h = Head::Raw(d[q..q + 16].to_vec());
                    q += 16;
                    h
                }
                _ => Head::Plain,
            };
            let pguid = if d[q] != 0 {
                let g: [u8; 16] = d[q + 1..q + 17].try_into()?;
                q += 17;
                Some(g)
            } else {
                q += 1;
                None
            };
            let end = q + size;
            if end > d.len() {
                return Err("eof".into());
            }
            let raw = || V::Raw(d[q..end].to_vec());
            let val = match &head {
                Head::Struct(sn, _) if !BINARY.contains(&self.s(*sn)) => match self.props(q) {
                    Ok((t, e)) if e == end => V::Struct(t),
                    _ => raw(),
                },
                Head::Array(inner) if self.s(*inner) == "StructProperty" && size >= 4 => {
                    self.struct_array(q, end).unwrap_or_else(|_| raw())
                }
                _ => raw(),
            };
            v.push(Tag {
                name,
                ty,
                idx,
                head,
                pguid,
                val,
            });
            p = end;
        }
    }

    fn struct_array(&self, q: usize, end: usize) -> R<V> {
        let d = self.d;
        let n = rd(d, q) as usize;
        let t = q + 4;
        let inner = Inner {
            name: N::at(d, t),
            ty: N::at(d, t + 8),
            idx: rd(d, t + 20),
            sname: N::at(d, t + 24),
            guid: d[t + 32..t + 48].try_into()?,
        };
        if BINARY.contains(&self.s(inner.sname)) {
            return Err("binary struct array".into());
        }
        if d[t + 48] != 0 {
            return Err("inner guid".into());
        }
        let mut p = t + 49;
        let mut els = vec![];
        for _ in 0..n {
            let (tags, e) = self.props(p)?;
            els.push(tags);
            p = e;
        }
        if p != end {
            return Err("struct array size".into());
        }
        Ok(V::StructArray(inner, els))
    }
}

/// Serialize tags + None (`none` = name index of "None").
pub fn write_props(tags: &[Tag], none: i32) -> Vec<u8> {
    let mut o = vec![];
    for t in tags {
        write_tag(t, none, &mut o);
    }
    N(none, 0).put(&mut o);
    o
}

fn write_tag(t: &Tag, none: i32, o: &mut Vec<u8>) {
    let val = match &t.val {
        V::Raw(b) => b.clone(),
        V::Struct(tags) => write_props(tags, none),
        V::StructArray(i, els) => {
            let mut body = vec![];
            for e in els {
                body.extend(write_props(e, none));
            }
            let mut v = (els.len() as i32).to_le_bytes().to_vec();
            i.name.put(&mut v);
            i.ty.put(&mut v);
            v.extend((body.len() as i32).to_le_bytes());
            v.extend(i.idx.to_le_bytes());
            i.sname.put(&mut v);
            v.extend(i.guid);
            v.push(0);
            v.extend(body);
            v
        }
    };
    t.name.put(o);
    t.ty.put(o);
    o.extend((val.len() as i32).to_le_bytes());
    o.extend(t.idx.to_le_bytes());
    match &t.head {
        Head::Plain => {}
        Head::Bool(b) => o.push(*b),
        Head::Byte(n) | Head::Array(n) => n.put(o),
        Head::Struct(n, g) => {
            n.put(o);
            o.extend(g);
        }
        Head::Raw(b) => o.extend(b),
    }
    match t.pguid {
        Some(g) => {
            o.push(1);
            o.extend(g);
        }
        None => o.push(0),
    }
    o.extend(val);
}

/// A package being edited.
pub struct Pkg {
    pub d: Vec<u8>,
}

impl Pkg {
    pub fn new(d: &[u8]) -> Self {
        Pkg { d: d.to_vec() }
    }
    pub fn names(&self) -> R<Vec<String>> {
        Ok(name_entries(&self.d)?.into_iter().map(|e| e.2).collect())
    }
    pub fn ni(&self, s: &str) -> R<i32> {
        self.names()?
            .iter()
            .position(|x| x == s)
            .map(|i| i as i32)
            .ok_or_else(|| format!("name {s} missing").into())
    }

    /// Insert `new` in place of `old_len` bytes at `at`; fix every offset after it and the size of the export that holds it.
    pub fn splice(&mut self, at: usize, old_len: usize, new: &[u8]) -> R<()> {
        let s = summary(&self.d)?;
        let delta = new.len() as i64 - old_len as i64;
        let tail = at + old_len;
        let mut o = self.d[..at].to_vec();
        o.extend(new);
        o.extend(&self.d[tail..]);
        let shift = |o: &mut Vec<u8>, f: usize| {
            let v = rd(o, f);
            if v > 0 && v as usize >= tail {
                wr(o, f, (v as i64 + delta) as i32);
            }
        };
        for f in [
            s.total_header,
            s.name_off,
            s.export_off,
            s.import_off,
            s.depends_off,
            s.sar_off,
            s.thumb_off,
            s.asset_reg,
            s.world_tile,
            s.name_count + 12,
        ] {
            shift(&mut o, f);
        }
        let bulk = i64::from_le_bytes(o[s.bulk..s.bulk + 8].try_into()?);
        if bulk > 0 && bulk as usize >= tail {
            o[s.bulk..s.bulk + 8].copy_from_slice(&(bulk + delta).to_le_bytes());
        }
        let (ec, eo) = (
            rd(&o, s.export_count) as usize,
            rd(&o, s.export_off) as usize,
        );
        for i in 0..ec {
            let e = eo + 72 * i;
            let (sz, off) = (rd(&o, e + 24) as usize, rd(&o, e + 28) as usize);
            if (old_len > 0 && off <= at && tail <= off + sz)
                || (old_len == 0 && off < at && at <= off + sz)
            {
                wr(&mut o, e + 24, (sz as i64 + delta) as i32);
            } else if off >= tail {
                wr(&mut o, e + 28, (off as i64 + delta) as i32);
            }
        }
        self.d = o;
        Ok(())
    }

    /// Name index of `s`; when missing, its raw entry is copied from the first pool file that has it.
    pub fn name(&mut self, s: &str, pool: &[&[u8]]) -> R<i32> {
        if let Ok(i) = self.ni(s) {
            return Ok(i);
        }
        let mut raw = None;
        for p in pool {
            if let Some(e) = name_entries(p)?.into_iter().find(|e| e.2 == s) {
                raw = Some(p[e.0..e.0 + e.1].to_vec());
                break;
            }
        }
        let raw = raw.ok_or(format!("name {s} not in any source file"))?;
        let ents = name_entries(&self.d)?;
        let old_n = ents.len();
        let at = ents.last().map(|e| e.0 + e.1).ok_or("no names")?;
        self.splice(at, 0, &raw)?;
        let s2 = summary(&self.d)?;
        wr(&mut self.d, s2.name_count, old_n as i32 + 1);
        for g in 0..rd(&self.d, s2.gen_count) as usize {
            let f = s2.gens + g * 8 + 4;
            if rd(&self.d, f) as usize == old_n {
                wr(&mut self.d, f, old_n as i32 + 1);
            }
        }
        Ok(old_n as i32)
    }

    /// Imports: (class package, class, outer, object name).
    pub fn imports(&self) -> R<Vec<(N, N, i32, N)>> {
        let s = summary(&self.d)?;
        let (n, o) = (
            rd(&self.d, s.import_count) as usize,
            rd(&self.d, s.import_off) as usize,
        );
        Ok((0..n)
            .map(|i| {
                let p = o + 28 * i;
                (
                    N::at(&self.d, p),
                    N::at(&self.d, p + 8),
                    rd(&self.d, p + 16),
                    N::at(&self.d, p + 20),
                )
            })
            .collect())
    }
    /// Object index (negative) of the import with this object name.
    pub fn import_of(&self, name: &str) -> R<i32> {
        let names = self.names()?;
        let ims = self.imports()?;
        let hits: Vec<usize> = ims
            .iter()
            .enumerate()
            .filter(|(_, x)| names[x.3 .0 as usize] == name && x.3 .1 == 0)
            .map(|(i, _)| i)
            .collect();
        if hits.len() != 1 {
            return Err(format!("import {name} found {} times", hits.len()).into());
        }
        Ok(-(hits[0] as i32) - 1)
    }
    pub fn add_import(&mut self, cp: N, c: N, outer: i32, name: N) -> R<i32> {
        let s = summary(&self.d)?;
        let (n, o) = (
            rd(&self.d, s.import_count) as usize,
            rd(&self.d, s.import_off) as usize,
        );
        let mut b = vec![];
        cp.put(&mut b);
        c.put(&mut b);
        b.extend(outer.to_le_bytes());
        name.put(&mut b);
        self.splice(o + 28 * n, 0, &b)?;
        let s2 = summary(&self.d)?;
        wr(&mut self.d, s2.import_count, n as i32 + 1);
        Ok(-(n as i32) - 1)
    }
    /// Copy an import (and its outer chain) from another package. Returns its object index here.
    pub fn copy_import(&mut self, src: &Pkg, idx: i32, pool: &[&[u8]]) -> R<i32> {
        let sn = src.names()?;
        let mut pl: Vec<&[u8]> = vec![&src.d];
        pl.extend_from_slice(pool);
        let pool = &pl[..];
        let im = src.imports()?[(-idx - 1) as usize];
        let outer = if im.2 < 0 {
            self.copy_import(src, im.2, pool)?
        } else {
            0
        };
        let n = |x: N, me: &mut Pkg| -> R<N> { Ok(N(me.name(&sn[x.0 as usize], pool)?, x.1)) };
        let (cp, c, name) = (n(im.0, self)?, n(im.1, self)?, n(im.3, self)?);
        if let Some(i) = self
            .imports()?
            .iter()
            .position(|x| x.0 == cp && x.1 == c && x.2 == outer && x.3 == name)
        {
            return Ok(-(i as i32) - 1);
        }
        self.add_import(cp, c, outer, name)
    }

    /// Exports: (entry offset, SerialSize, SerialOffset, object name).
    pub fn exports(&self) -> R<Vec<(usize, usize, usize, String)>> {
        let s = summary(&self.d)?;
        let names = self.names()?;
        let (n, o) = (
            rd(&self.d, s.export_count) as usize,
            rd(&self.d, s.export_off) as usize,
        );
        Ok((0..n)
            .map(|i| {
                let e = o + 72 * i;
                (
                    e,
                    rd(&self.d, e + 24) as usize,
                    rd(&self.d, e + 28) as usize,
                    names[rd(&self.d, e + 12) as usize].clone(),
                )
            })
            .collect())
    }
    /// Properties of the export with tagged properties named `name` (or the first one when None).
    pub fn read_export(&self, name: Option<&str>) -> R<(usize, Vec<Tag>, usize)> {
        let r = Reader::new(&self.d)?;
        for (_, _, off, n) in self.exports()? {
            if name.is_some_and(|x| x != n) {
                continue;
            }
            if let Ok((t, end)) = r.props(off) {
                return Ok((off, t, end));
            }
        }
        Err("export not found".into())
    }
    pub fn write_export(&mut self, off: usize, end: usize, tags: &[Tag]) -> R<()> {
        let none = self.ni("None")?;
        self.splice(off, end - off, &write_props(tags, none))
    }
}

/// Re-point names and object indices of tags copied from package `src` into package `dst`.
pub fn remap(tags: &[Tag], src: &Pkg, dst: &mut Pkg, pool: &[&[u8]]) -> R<Vec<Tag>> {
    let names = src.names()?;
    let mut pl: Vec<&[u8]> = vec![&src.d];
    pl.extend_from_slice(pool);
    let from = Source {
        pkg: src,
        names,
        pool: &pl,
    };
    let mut out = vec![];
    for t in tags {
        out.push(from.tag(t, dst)?);
    }
    Ok(out)
}

/// The package tags are copied from; `pool` = packages that can lend a name the target lacks.
struct Source<'a> {
    pkg: &'a Pkg,
    names: Vec<String>,
    pool: &'a [&'a [u8]],
}

impl Source<'_> {
    fn name(&self, x: N, dst: &mut Pkg) -> R<N> {
        Ok(N(dst.name(&self.names[x.0 as usize], self.pool)?, x.1))
    }

    fn tag(&self, t: &Tag, dst: &mut Pkg) -> R<Tag> {
        let ty = self.names[t.ty.0 as usize].clone();
        let head = match &t.head {
            Head::Byte(x) => Head::Byte(self.name(*x, dst)?),
            Head::Array(x) => Head::Array(self.name(*x, dst)?),
            Head::Struct(x, g) => Head::Struct(self.name(*x, dst)?, *g),
            h => h.clone(),
        };
        let val = match &t.val {
            V::Struct(x) => V::Struct(remap(x, self.pkg, dst, self.pool)?),
            V::StructArray(i, els) => self.struct_array(i, els, dst)?,
            V::Raw(b) => V::Raw(self.raw(&head, &ty, b, dst)?),
        };
        Ok(Tag {
            name: self.name(t.name, dst)?,
            ty: self.name(t.ty, dst)?,
            idx: t.idx,
            head,
            pguid: t.pguid,
            val,
        })
    }

    fn struct_array(&self, i: &Inner, els: &[Vec<Tag>], dst: &mut Pkg) -> R<V> {
        let inner = Inner {
            name: self.name(i.name, dst)?,
            ty: self.name(i.ty, dst)?,
            idx: i.idx,
            sname: self.name(i.sname, dst)?,
            guid: i.guid,
        };
        let mut copied = vec![];
        for e in els {
            copied.push(remap(e, self.pkg, dst, self.pool)?);
        }
        Ok(V::StructArray(inner, copied))
    }

    /// `head` is already in the names of `dst`, `ty` is the type word of the tag.
    fn raw(&self, head: &Head, ty: &str, b: &[u8], dst: &mut Pkg) -> R<Vec<u8>> {
        match head {
            Head::Byte(e) if dst.names()?[e.0 as usize] != "None" => {
                self.leaf("NameProperty", b, dst)
            }
            Head::Byte(_) => Ok(b.to_vec()),
            Head::Array(inner) => {
                let inner = dst.names()?[inner.0 as usize].clone();
                self.array(&inner, b, dst)
            }
            Head::Struct(..) => Ok(b.to_vec()), // binary struct: no names inside the ones we copy
            _ => self.leaf(ty, b, dst),
        }
    }

    fn array(&self, inner: &str, b: &[u8], dst: &mut Pkg) -> R<Vec<u8>> {
        let w = match inner {
            "NameProperty" => 8,
            "ObjectProperty" | "IntProperty" | "FloatProperty" => 4,
            t => return Err(format!("cannot copy array of {t}").into()),
        };
        let cnt = rd(b, 0) as usize;
        let mut v = b[..4].to_vec();
        for k in 0..cnt {
            v.extend(self.leaf(inner, &b[4 + w * k..4 + w * k + w], dst)?);
        }
        Ok(v)
    }

    /// One plain value.
    fn leaf(&self, ty: &str, b: &[u8], dst: &mut Pkg) -> R<Vec<u8>> {
        match ty {
            "NameProperty" => {
                let mut v = vec![];
                self.name(N::at(b, 0), dst)?.put(&mut v);
                Ok(v)
            }
            "ObjectProperty" => {
                let i = rd(b, 0);
                let j = match i {
                    0 => 0,
                    i if i < 0 => dst.copy_import(self.pkg, i, self.pool)?,
                    _ => return Err("export object ref".into()),
                };
                Ok(j.to_le_bytes().to_vec())
            }
            "IntProperty" | "FloatProperty" | "BoolProperty" | "StrProperty" | "TextProperty"
            | "UInt32Property" => Ok(b.to_vec()),
            t => Err(format!("cannot copy {t}").into()),
        }
    }
}

/// TextProperty value: flags 0, history Base (0), namespace, key, source string.
pub fn text_value(ns: &str, key: &str, src: &str) -> Vec<u8> {
    let mut v = 0i32.to_le_bytes().to_vec();
    v.push(0);
    for s in [ns, key, src] {
        v.extend(((s.len() + 1) as i32).to_le_bytes());
        v.extend(s.as_bytes());
        v.push(0);
    }
    v
}
/// Namespace of a TextProperty value.
pub fn text_ns(b: &[u8]) -> String {
    let n = rd(b, 5);
    if n <= 0 {
        return String::new();
    }
    String::from_utf8_lossy(&b[9..9 + n as usize - 1]).into_owned()
}

/// Helpers on a tag list.
pub fn find<'t>(tags: &'t [Tag], names: &[String], name: &str, idx: i32) -> Option<&'t Tag> {
    tags.iter()
        .find(|t| names[t.name.0 as usize] == name && t.idx == idx)
}
pub fn find_mut<'t>(
    tags: &'t mut [Tag],
    names: &[String],
    name: &str,
    idx: i32,
) -> Option<&'t mut Tag> {
    tags.iter_mut()
        .find(|t| names[t.name.0 as usize] == name && t.idx == idx)
}
/// Items of a plain array value (name array: 8 bytes each, object array: 4).
pub fn array_items(b: &[u8], w: usize) -> Vec<Vec<u8>> {
    (0..rd(b, 0) as usize)
        .map(|k| b[4 + w * k..4 + w * k + w].to_vec())
        .collect()
}
pub fn array_value(items: &[Vec<u8>]) -> Vec<u8> {
    let mut v = (items.len() as i32).to_le_bytes().to_vec();
    for i in items {
        v.extend(i);
    }
    v
}
