//! Iggy (64 bit Flash-like UI of the game): reads the place commands of a file, adds and changes them, writes the file again.
//!
//! The file has one main block and fixup programs. A program lists the typed fields of the main block: pointers and
//! numbers the game converts when it loads the file. New bytes go after the main block, and the last program is
//! continued so that it describes them too.
mod menu;
mod program;
pub use menu::{patch_base_layouts, BaseMenu};

use crate::R;
use program::{fields_of, kind_size, write_steps};
use std::collections::{BTreeMap, HashMap, HashSet};

const MAGIC: [u8; 4] = [0x49, 0x67, 0x0A, 0xED];
const COUNT_AT: usize = 28;
const ENTRIES_AT: usize = 32;
const ENTRY_LEN: usize = 16;
/// The longest fixup program the file format takes.
const PROGRAM_MAX: usize = 65536;

/// Pointers are relative to their own place; this value means "points at nothing".
const NULL: i64 = 1;
const KIND_POINTER: u8 = 2;
const KIND_U16: u8 = 4;

// Place command.
const TYPE_PLACE: u8 = 2;
const AT_TYPE: i64 = 8;
const AT_FLAGS: i64 = 9;
const AT_FILTER: i64 = 10;
const AT_CHAR: i64 = 48;
const AT_NAME: i64 = 64;
const FLAG_NAME: u8 = 64;

/// One part of the file: the main block or a fixup program.
struct Part {
    /// place of its entry in the table at the start of the file
    entry: usize,
    off: usize,
    size: usize,
}

impl Part {
    fn end(&self) -> usize {
        self.off + self.size
    }
}

/// An Iggy file with its changes. Places ("at") are offsets in the main block; new bytes follow right after it.
pub struct Iggy {
    pub f: Vec<u8>,
    pub main_off: usize,
    pub main_size: usize,
    parts: Vec<Part>,
    /// fixup fields of the main block: place -> kind
    fields: BTreeMap<i64, u8>,
    /// target -> pointer fields that lead to it in the file as it was read
    ptr_to: HashMap<i64, Vec<i64>>,
    /// new bytes; the first one has the place `main_size`
    ext: Vec<u8>,
    /// fixup fields of the new bytes: (place, kind)
    ext_fields: Vec<(i64, u8)>,
}

fn u32at(b: &[u8], at: usize) -> u32 {
    fixed(b.get(at..).unwrap_or(&[])).map_or(0, u32::from_le_bytes)
}

fn i64at(b: &[u8], at: usize) -> i64 {
    fixed(b.get(at..).unwrap_or(&[])).map_or(0, i64::from_le_bytes)
}

/// The first N bytes; None when there are fewer.
fn fixed<const N: usize>(b: &[u8]) -> Option<[u8; N]> {
    b.first_chunk().copied()
}

fn utf16_with_zero(s: &str) -> Vec<u8> {
    s.encode_utf16()
        .chain([0])
        .flat_map(u16::to_le_bytes)
        .collect()
}

// ---- reading the file

/// The table of parts; every part lies inside the file.
fn read_parts(f: &[u8]) -> R<Vec<Part>> {
    if !f.starts_with(&MAGIC) {
        return Err("not an Iggy file".into());
    }
    let count = u32at(f, COUNT_AT) as usize;
    if count.saturating_mul(ENTRY_LEN).saturating_add(ENTRIES_AT) > f.len() {
        return Err("iggy: the table of parts is cut off".into());
    }
    (0..count)
        .map(|i| read_part(f, ENTRIES_AT + i * ENTRY_LEN))
        .collect()
}

fn read_part(f: &[u8], entry: usize) -> R<Part> {
    let size = u32at(f, entry + 4);
    let part = Part {
        entry,
        off: u32at(f, entry + 12) as usize,
        size: size as usize,
    };
    if part.end() > f.len() {
        return Err(format!("iggy: bad part entry at {entry}").into());
    }
    Ok(part)
}

impl Iggy {
    pub fn load(f: Vec<u8>) -> R<Iggy> {
        let parts = read_parts(&f)?;
        let (main, programs) = parts.split_first().ok_or("iggy: no main block")?;
        let (main_off, main_size) = (main.off, main.size);
        let mut found = vec![];
        let mut end = None;
        for p in programs {
            let (fields, stop) = fields_of(&f[p.off..p.end()], main_size)?;
            found.extend(fields);
            end = Some(stop);
        }
        if end != Some(main_size) {
            return Err("iggy: the last fixup program does not end with the main block".into());
        }
        let mut g = Iggy {
            f,
            main_off,
            main_size,
            parts,
            fields: BTreeMap::new(),
            ptr_to: HashMap::new(),
            ext: vec![],
            ext_fields: vec![],
        };
        for (at, kind) in found {
            g.take_field(at, kind);
        }
        Ok(g)
    }

    /// Several programs may name the same field: it counts once, and a pointer stays a pointer.
    fn take_field(&mut self, at: i64, kind: u8) {
        if self.fields.get(&at) == Some(&KIND_POINTER) {
            return;
        }
        self.fields.insert(at, kind);
        if kind == KIND_POINTER {
            self.link(at);
        }
    }

    /// Remember where the pointer field leads now.
    fn link(&mut self, field: i64) {
        if let Some(to) = self.target(field) {
            self.ptr_to.entry(to).or_default().push(field);
        }
    }

    // ---- bytes

    fn main(&self) -> &[u8] {
        &self.f[self.main_off..self.main_off + self.main_size]
    }

    /// `n` bytes at a place, old or new; fewer where the block ends, none outside of it.
    fn raw(&self, at: i64, n: usize) -> &[u8] {
        let Ok(at) = usize::try_from(at) else {
            return &[];
        };
        let (block, from) = match at.checked_sub(self.main_size) {
            Some(new) => (&self.ext[..], new),
            None => (self.main(), at),
        };
        let rest = block.get(from..).unwrap_or(&[]);
        &rest[..n.min(rest.len())]
    }

    /// Overwrite bytes at a place, old or new. A place outside the block is left alone.
    fn put(&mut self, at: i64, bytes: &[u8]) {
        let Ok(at) = usize::try_from(at) else { return };
        let (block, from) = match at.checked_sub(self.main_size) {
            Some(new) => (&mut self.ext[..], new),
            None => (
                &mut self.f[self.main_off..self.main_off + self.main_size],
                at,
            ),
        };
        if let Some(room) = block.get_mut(from..).and_then(|b| b.get_mut(..bytes.len())) {
            room.copy_from_slice(bytes);
        }
    }

    pub fn u8at(&self, at: i64) -> u8 {
        self.raw(at, 1).first().copied().unwrap_or(0)
    }

    pub fn u16at(&self, at: i64) -> u16 {
        fixed(self.raw(at, 2)).map_or(0, u16::from_le_bytes)
    }

    pub fn f32at(&self, at: i64) -> f32 {
        fixed(self.raw(at, 4)).map_or(0.0, f32::from_le_bytes)
    }

    /// UTF-16 text up to its 0.
    pub fn string(&self, at: i64) -> String {
        let units = self
            .raw(at, usize::MAX)
            .as_chunks()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c));
        let text: Vec<u16> = units.take_while(|u| *u != 0).collect();
        String::from_utf16_lossy(&text)
    }

    // ---- links

    /// Where a pointer field leads; None for a null pointer.
    pub fn target(&self, field: i64) -> Option<i64> {
        let distance = i64::from_le_bytes(fixed(self.raw(field, 8))?);
        if distance == NULL {
            return None;
        }
        field.checked_add(distance)
    }

    /// Pointer fields that lead to the place in the file as it was read; changes do not count.
    pub fn pointers_to(&self, at: i64) -> Vec<i64> {
        self.ptr_to.get(&at).cloned().unwrap_or_default()
    }

    /// All even places of a text that ends with its 0.
    pub fn find_all(&self, text: &str) -> Vec<i64> {
        let wanted = utf16_with_zero(text);
        let mut out = vec![];
        for (block, first) in [(self.main(), 0), (&self.ext[..], self.main_size)] {
            let from = first % 2; // the place has to be even, not the offset in the block
            let hits = (from..block.len())
                .step_by(2)
                .filter(|i| block[*i..].starts_with(&wanted));
            out.extend(hits.map(|i| (first + i) as i64));
        }
        out
    }

    // ---- place commands

    pub fn is_place(&self, at: i64) -> bool {
        self.u8at(at.saturating_add(AT_TYPE)) == TYPE_PLACE
    }

    fn has_name(&self, at: i64) -> bool {
        self.is_place(at) && self.u8at(at + AT_FLAGS) & FLAG_NAME != 0
    }

    pub fn places_named(&self, name: &str) -> Vec<i64> {
        let texts = self.find_all(name).into_iter();
        let commands = texts
            .flat_map(|t| self.pointers_to(t))
            .map(|field| field - AT_NAME);
        commands.filter(|c| self.has_name(*c)).collect()
    }

    pub fn name_of(&self, at: i64) -> Option<String> {
        if !self.has_name(at) {
            return None;
        }
        self.target(at + AT_NAME).map(|t| self.string(t))
    }

    /// The command after this one; a damaged link out of the block ends the list.
    pub fn next(&self, at: i64) -> Option<i64> {
        let end = (self.main_size + self.ext.len()) as i64;
        self.target(at).filter(|to| (0..end).contains(to))
    }

    /// Goes back while exactly one other place command leads here.
    pub fn list_start(&self, at: i64) -> i64 {
        let mut seen = HashSet::from([at]);
        let mut start = at;
        loop {
            let before: Vec<i64> = self
                .pointers_to(start)
                .into_iter()
                .filter(|c| *c != start && self.is_place(*c))
                .collect();
            match before[..] {
                [one] if seen.insert(one) => start = one,
                _ => return start,
            }
        }
    }

    /// The commands from `start` to the end of the list.
    pub fn chain(&self, start: i64) -> Vec<i64> {
        let mut seen = HashSet::new();
        std::iter::successors(Some(start), |at| self.next(*at))
            .take_while(|at| seen.insert(*at))
            .collect()
    }

    /// Bytes of a place command: its optional parts follow from the flags.
    pub fn place_size(&self, at: i64) -> usize {
        let (flags, filter) = (self.u8at(at + AT_FLAGS), self.u8at(at + AT_FILTER));
        let has = |flag: u8| flags & flag != 0;
        if filter != 0 && filter != 127 {
            96
        } else if has(32) || has(8) && i64at(self.raw(at + AT_CHAR, 8), 0) != NULL {
            88
        } else if has(2) {
            80
        } else if has(FLAG_NAME) {
            72
        } else {
            64
        }
    }

    // ---- new bytes and changes

    /// Starts new bytes at a place that is a multiple of 8.
    fn new_place(&mut self) -> i64 {
        let end = self.main_size + self.ext.len();
        let at = end.next_multiple_of(8);
        self.ext.resize(at - self.main_size, 0);
        at as i64
    }

    /// Fixup fields that lie fully inside `size` bytes at `src`, old or new.
    fn fields_inside(&self, src: i64, size: usize) -> Vec<(i64, u8)> {
        let end = src.saturating_add(size as i64);
        let new = self
            .ext_fields
            .iter()
            .filter(|(at, _)| (src..end).contains(at))
            .copied();
        let all = self
            .fields
            .range(src..end)
            .map(|(at, kind)| (*at, *kind))
            .chain(new);
        all.filter(|(at, kind)| kind_size(*kind).is_ok_and(|n| at + n as i64 <= end))
            .collect()
    }

    /// Copies bytes with their fixup fields; the copied pointers lead to the same targets.
    pub fn add_copy(&mut self, src: i64, size: usize) -> i64 {
        let mut bytes = self.raw(src, size).to_vec();
        bytes.resize(size, 0);
        let fields = self.fields_inside(src, size);
        let new = self.new_place();
        self.ext.extend(bytes);
        for (at, kind) in fields {
            let copy = new + (at - src);
            self.ext_fields.push((copy, kind));
            if kind == KIND_POINTER {
                let to = self.target(at);
                self.put_pointer(copy, to);
            }
        }
        new
    }

    pub fn add_string(&mut self, text: &str) -> i64 {
        let bytes = utf16_with_zero(text);
        let new = self.new_place();
        self.ext_fields.extend(
            (0..bytes.len())
                .step_by(2)
                .map(|i| (new + i as i64, KIND_U16)),
        );
        self.ext.extend(bytes);
        new
    }

    fn put_pointer(&mut self, field: i64, to: Option<i64>) {
        let distance = to.map_or(NULL, |t| t - field);
        self.put(field, &distance.to_le_bytes());
    }

    pub fn set_ptr(&mut self, field: i64, to: Option<i64>) {
        self.put_pointer(field, to);
    }

    pub fn set_u16(&mut self, at: i64, v: u16) {
        self.put(at, &v.to_le_bytes());
    }

    pub fn set_f32(&mut self, at: i64, v: f32) {
        self.put(at, &v.to_le_bytes());
    }

    // ---- writing the file

    /// The file with all changes. New bytes join the main block; the last fixup program describes them.
    pub fn build(mut self) -> R<Vec<u8>> {
        if self.ext.is_empty() {
            return Ok(self.f);
        }
        let end = (self.main_size + self.ext.len()).next_multiple_of(8);
        self.ext.resize(end - self.main_size, 0);
        self.ext_fields.sort_unstable();
        self.ext_fields.dedup();
        let steps = write_steps(&self.ext_fields, self.main_size, end)?;

        let (Some(main), Some(last)) = (self.parts.first(), self.parts.last()) else {
            return Err("iggy: no parts".into());
        };
        if last.size + steps.len() > PROGRAM_MAX {
            return Err("iggy: the fixup program gets too long".into());
        }
        let mut inserts = [(main.end(), &self.ext), (last.end(), &steps)];
        let mut out = self.f.clone();
        for (i, p) in self.parts.iter().enumerate() {
            let moved: usize = inserts
                .iter()
                .filter(|x| x.0 <= p.off)
                .map(|x| x.1.len())
                .sum();
            let first = if i == 0 { self.ext.len() } else { 0 };
            let grown = if i + 1 == self.parts.len() {
                steps.len()
            } else {
                first
            };
            let size = u32::try_from(p.size + grown)?.to_le_bytes();
            out[p.entry + 4..p.entry + 8].copy_from_slice(&size);
            out[p.entry + 8..p.entry + 12].copy_from_slice(&size);
            out[p.entry + 12..p.entry + 16]
                .copy_from_slice(&u32::try_from(p.off + moved)?.to_le_bytes());
        }
        // the later place first: the earlier one keeps its offset
        inserts.sort_by_key(|x| std::cmp::Reverse(x.0));
        for (at, bytes) in inserts {
            out.splice(at..at, bytes.iter().copied());
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests;
