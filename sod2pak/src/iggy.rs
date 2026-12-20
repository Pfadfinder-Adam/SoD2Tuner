//! Read and patch a 64-bit Iggy file in place (Rust port of tools\iggyabc\IggyNative.cs).
//! Header: magic 49 67 0A ED, subfile count @28, entries @32: (u32 id, u32 size, u32 size2, u32 offset).
//! Subfile 1 = main block, the next ones = fixup programs (self-relative i64 pointers, 1 = null).
//! Place command (type 2): +0 next, +8 type, +9 flags (64 = name), +16 matrix a b c d tx ty (px), +40 depth u16,
//! +48 char ptr, +64 name ptr. New records go after the main block; the last fixup program gets fields for them.
use crate::R;
use std::collections::HashMap;

mod menu;
pub use menu::{patch_base_layouts, BaseMenu};

fn u32at(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}
fn i64at(b: &[u8], o: usize) -> i64 {
    i64::from_le_bytes(b[o..o + 8].try_into().unwrap())
}
fn width(op: u8) -> R<i64> {
    Ok(match op {
        2 | 8 | 9 | 10 | 11 | 6 => 8,
        3 | 12 | 13 | 14 | 15 => 1,
        4 => 2,
        5 => 4,
        _ => return Err(format!("bad fixup op {op}").into()),
    })
}

pub struct Iggy {
    pub f: Vec<u8>,
    pub main_off: usize,
    pub main_size: usize,
    sub_count: usize,
    last_off: usize,
    last_size: usize,
    fields: Vec<(i64, u8)>,
    ptr_to: HashMap<i64, Vec<i64>>,
    ext: Vec<u8>,
    ext_fields: Vec<(i64, u8)>,
}

/// One type of the fixup program: size, then (offset, kind) of each field.
type FixType = (i64, Vec<(i64, u8)>);

/// The type table at the start of the fixup program; returns it and the place after it.
fn type_table(p: &[u8]) -> R<(Vec<FixType>, usize)> {
    let mut i = 1;
    let mut tab = vec![];
    for _ in 0..p[0] {
        let adv = p[i] as i64;
        let c = p[i + 1] as usize;
        i += 2;
        let mut v = vec![];
        for _ in 0..c {
            v.push((p[i] as i64, p[i + 1]));
            width(p[i + 1])?;
            i += 2;
        }
        tab.push((adv, v));
    }
    Ok((tab, i))
}

impl Iggy {
    pub fn load(f: Vec<u8>) -> R<Iggy> {
        if f[..4] != [0x49, 0x67, 0x0A, 0xED] {
            return Err("not Iggy".into());
        }
        let sub_count = u32at(&f, 28) as usize;
        let ent = |s: usize, k: usize| u32at(&f, 32 + 16 * s + k) as usize;
        let (main_off, main_size) = (ent(0, 12), ent(0, 4));
        let mut g = Iggy {
            main_off,
            main_size,
            sub_count,
            last_off: ent(1, 12),
            last_size: ent(1, 4),
            fields: vec![],
            ptr_to: HashMap::new(),
            ext: vec![],
            ext_fields: vec![],
            f: vec![],
        };
        let mut end = 0;
        for s in 1..sub_count {
            let (o, n) = (ent(s, 12), ent(s, 4));
            end = g.parse_prog(&f[o..o + n])?;
            g.last_off = o;
            g.last_size = n;
        }
        g.f = f;
        if end as usize != main_size {
            return Err(format!("fixups end at {end}, main {main_size}").into());
        }
        for &(a, op) in &g.fields {
            if op == 2 {
                if let Some(t) = g.target(a) {
                    g.ptr_to.entry(t).or_default().push(a);
                }
            }
        }
        Ok(g)
    }
    fn parse_prog(&mut self, p: &[u8]) -> R<i64> {
        let (tab, mut i) = type_table(p)?;
        let mut cur: i64 = 0;
        while i < p.len() {
            let code = p[i];
            i += 1;
            match code {
                0..=0x7F => cur = self.put_type(&tab[code as usize], 1, cur),
                0x80..=0xBF => {
                    cur = self.put_type(&tab[p[i] as usize], code as usize - 127, cur);
                    i += 1;
                }
                0xC0..=0xCF => cur += 2 * code as i64 - 382,
                0xD2 | 0xD4 | 0xD5 | 0xD6 => {
                    let cnt = p[i] as usize + 1;
                    i += 1;
                    let op = code & 15;
                    for _ in 0..cnt {
                        self.fields.push((cur, op));
                        cur += width(op)?;
                    }
                }
                0xFC => i += 1,
                0xFD => {
                    let adv = p[i] as i64;
                    let c = p[i + 1] as usize;
                    i += 2;
                    for _ in 0..c {
                        self.fields.push((cur + p[i] as i64, p[i + 1]));
                        i += 2;
                    }
                    cur += adv;
                }
                0xFE => {
                    cur += p[i] as i64 + 1;
                    i += 1;
                }
                0xFF => {
                    cur += u32at(p, i) as i64;
                    i += 4;
                }
                _ => return Err(format!("bad fixup opcode {code}").into()),
            }
        }
        Ok(cur)
    }
    /// Fields of `rep` objects of one type, one after another from `cur`; returns the place after them.
    fn put_type(&mut self, ty: &FixType, rep: usize, mut cur: i64) -> i64 {
        for _ in 0..rep {
            for &(o, op) in &ty.1 {
                self.fields.push((cur + o, op));
            }
            cur += ty.0;
        }
        cur
    }
    fn raw(&self, at: i64, n: usize) -> &[u8] {
        if at as usize >= self.main_size {
            let k = at as usize - self.main_size;
            &self.ext[k..k + n]
        } else {
            let k = self.main_off + at as usize;
            &self.f[k..k + n]
        }
    }
    fn put(&mut self, at: i64, v: &[u8]) {
        if at as usize >= self.main_size {
            let k = at as usize - self.main_size;
            self.ext[k..k + v.len()].copy_from_slice(v);
        } else {
            let k = self.main_off + at as usize;
            self.f[k..k + v.len()].copy_from_slice(v);
        }
    }
    /// target of the pointer field at `field` (main offset), None = null
    pub fn target(&self, field: i64) -> Option<i64> {
        let v = i64::from_le_bytes(self.raw_main(field));
        if v == 1 {
            None
        } else {
            Some(field + v)
        }
    }
    fn raw_main(&self, field: i64) -> [u8; 8] {
        if self.f.is_empty() {
            [1, 0, 0, 0, 0, 0, 0, 0]
        } else {
            self.raw(field, 8).try_into().unwrap()
        }
    }
    pub fn u8at(&self, at: i64) -> u8 {
        self.raw(at, 1)[0]
    }
    pub fn u16at(&self, at: i64) -> u16 {
        u16::from_le_bytes(self.raw(at, 2).try_into().unwrap())
    }
    pub fn f32at(&self, at: i64) -> f32 {
        f32::from_le_bytes(self.raw(at, 4).try_into().unwrap())
    }
    pub fn string(&self, at: i64) -> String {
        let mut s = vec![];
        let mut p = at;
        loop {
            let c = u16::from_le_bytes(self.raw(p, 2).try_into().unwrap());
            if c == 0 {
                break;
            }
            s.push(c);
            p += 2;
        }
        String::from_utf16_lossy(&s)
    }
    /// all main offsets of the UTF-16 string s (with its 0)
    pub fn find_all(&self, s: &str) -> Vec<i64> {
        let pat: Vec<u8> = s
            .encode_utf16()
            .chain([0])
            .flat_map(|c| c.to_le_bytes())
            .collect();
        let m = &self.f[self.main_off..self.main_off + self.main_size];
        (0..m.len().saturating_sub(pat.len()))
            .step_by(2)
            .filter(|&i| m[i..i + pat.len()] == pat[..])
            .map(|i| i as i64)
            .collect()
    }
    pub fn pointers_to(&self, a: i64) -> Vec<i64> {
        self.ptr_to.get(&a).cloned().unwrap_or_default()
    }
    pub fn is_place(&self, c: i64) -> bool {
        c >= 0 && self.u8at(c + 8) == 2
    }
    /// place commands named s
    pub fn places_named(&self, s: &str) -> Vec<i64> {
        let mut v = vec![];
        for a in self.find_all(s) {
            for f in self.pointers_to(a) {
                let c = f - 64;
                if self.is_place(c) && self.u8at(c + 9) & 64 != 0 {
                    v.push(c);
                }
            }
        }
        v
    }
    pub fn name_of(&self, c: i64) -> Option<String> {
        if self.u8at(c + 9) & 64 != 0 {
            self.target(c + 64).map(|a| self.string(a))
        } else {
            None
        }
    }
    pub fn next(&self, c: i64) -> Option<i64> {
        self.target(c)
    }
    /// first command of the list that holds c (walk back while exactly one command points at it)
    pub fn list_start(&self, mut c: i64) -> i64 {
        for _ in 0..10000 {
            let p: Vec<i64> = self
                .pointers_to(c)
                .into_iter()
                .filter(|&x| x != c && self.is_place(x))
                .collect();
            if p.len() != 1 {
                break;
            }
            c = p[0];
        }
        c
    }
    pub fn chain(&self, start: i64) -> Vec<i64> {
        let mut v = vec![];
        let mut c = Some(start);
        while let Some(x) = c {
            if v.contains(&x) {
                break;
            }
            v.push(x);
            c = self.next(x);
        }
        v
    }
    pub fn place_size(&self, c: i64) -> usize {
        let (fl, filt) = (self.u8at(c + 9), self.u8at(c + 10));
        if filt != 127 && filt > 0 {
            96
        } else if fl & 32 != 0
            || (fl & 8 != 0 && i64::from_le_bytes(self.raw(c + 48, 8).try_into().unwrap()) != 1)
        {
            88
        } else if fl & 2 != 0 {
            80
        } else if fl & 64 != 0 {
            72
        } else {
            64
        }
    }
    fn pad8(&mut self) {
        while self.ext.len() % 8 != 0 {
            self.ext.push(0);
        }
    }
    pub fn add_copy(&mut self, src: i64, size: usize) -> i64 {
        self.pad8();
        let at = (self.main_size + self.ext.len()) as i64;
        let bytes = self.raw(src, size).to_vec();
        self.ext.extend(bytes);
        let fl: Vec<(i64, u8)> = self
            .fields
            .iter()
            .filter(|f| f.0 >= src && f.0 < src + size as i64)
            .cloned()
            .collect();
        for &(o, op) in &fl {
            self.ext_fields.push((at + o - src, op));
            if op == 2 {
                let t = self.target(o);
                self.set_ptr(at + o - src, t);
            }
        }
        at
    }
    pub fn add_string(&mut self, s: &str) -> i64 {
        self.pad8();
        let at = (self.main_size + self.ext.len()) as i64;
        for c in s.encode_utf16().chain([0]) {
            self.ext_fields
                .push(((self.main_size + self.ext.len()) as i64, 4));
            self.ext.extend(c.to_le_bytes());
        }
        at
    }
    pub fn set_ptr(&mut self, field: i64, t: Option<i64>) {
        let v = t.map(|t| t - field).unwrap_or(1);
        self.put(field, &v.to_le_bytes());
    }
    pub fn set_u16(&mut self, at: i64, v: u16) {
        self.put(at, &v.to_le_bytes());
    }
    pub fn set_f32(&mut self, at: i64, v: f32) {
        self.put(at, &v.to_le_bytes());
    }
    fn skip(o: &mut Vec<u8>, d: i64) -> R<()> {
        if d < 0 {
            return Err("negative skip".into());
        }
        if d == 0 {
            return Ok(());
        }
        if d <= 32 && d % 2 == 0 {
            o.push((191 + d / 2) as u8);
        } else if d <= 256 {
            o.extend([0xFE, (d - 1) as u8]);
        } else {
            o.push(0xFF);
            o.extend((d as u32).to_le_bytes());
        }
        Ok(())
    }
    /// new Iggy file: main + ext, last fixup program extended with the ext fields, header sizes/offsets updated
    pub fn build(mut self) -> R<Vec<u8>> {
        self.pad8();
        let n = self.ext.len();
        let mut prog = self.f[self.last_off..self.last_off + self.last_size].to_vec();
        self.ext_fields.sort();
        let mut cur = self.main_size as i64;
        for &(a, op) in &self.ext_fields {
            Self::skip(&mut prog, a - cur)?;
            let w = width(op)?;
            prog.extend([0xFD, w as u8, 1, 0, op]);
            cur = a + w;
        }
        Self::skip(&mut prog, (self.main_size + n) as i64 - cur)?;
        if prog.len() > 65536 {
            return Err("fixup program too big".into());
        }
        let me = self.main_off + self.main_size;
        let mut o = self.f[..me].to_vec();
        o.extend(&self.ext);
        o.extend(&self.f[me..self.last_off]);
        let new_last = o.len();
        o.extend(&prog);
        o.extend(&self.f[self.last_off + self.last_size..]);
        if new_last != self.last_off + n {
            return Err("layout: last program offset".into());
        }
        let w32 =
            |o: &mut Vec<u8>, at: usize, v: u32| o[at..at + 4].copy_from_slice(&v.to_le_bytes());
        w32(&mut o, 36, (self.main_size + n) as u32);
        w32(&mut o, 40, (self.main_size + n) as u32);
        for s in 1..self.sub_count {
            let off = u32at(&self.f, 32 + 16 * s + 12);
            w32(&mut o, 32 + 16 * s + 12, off + n as u32);
        }
        let li = self.sub_count - 1;
        w32(&mut o, 32 + 16 * li + 4, prog.len() as u32);
        w32(&mut o, 32 + 16 * li + 8, prog.len() as u32);
        let _ = i64at;
        Ok(o)
    }
}
