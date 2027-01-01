//! Small steps through the save tree, shared by the modules that read and change a save.
use super::*;
use sod2save::prop::FStr;
use sod2save::Save;

/// A new string value.
pub(super) fn string(s: &str) -> Val {
    Val::Str(FStr::new(s))
}

/// The fields of a struct value; nothing for any other value.
pub(super) fn fields(v: &Val) -> &[Prop] {
    if let Val::Props(p) = v {
        p
    } else {
        &[]
    }
}

pub(super) fn fields_mut(v: &mut Val) -> Option<&mut Vec<Prop>> {
    if let Val::Props(p) = v {
        Some(p)
    } else {
        None
    }
}

pub(super) fn str_of(v: &Val) -> &str {
    if let Val::Str(s) = v {
        &s.s
    } else {
        ""
    }
}

pub(super) fn int_of(v: &Val) -> Option<i32> {
    if let Val::I32(x) = v {
        Some(*x)
    } else {
        None
    }
}

/// "EType::Word" -> "Word"
pub(super) fn word(s: &str) -> &str {
    s.rsplit("::").next().unwrap_or(s)
}

/// An i32 field; None when it is missing or something else.
pub(super) fn int_field(ps: &[Prop], name: &str) -> Option<i32> {
    get(ps, name).and_then(|p| int_of(&p.val))
}

/// The fields of the struct field `name`; nothing when it is missing.
pub(super) fn part<'a>(ps: &'a [Prop], name: &str) -> &'a [Prop] {
    get(ps, name).map_or(&[], kids)
}

pub(super) fn part_mut<'a>(ps: &'a mut [Prop], name: &str) -> Option<&'a mut Vec<Prop>> {
    get_mut(ps, name).and_then(kids_mut)
}

/// The values of the list field `name`; nothing when it is missing.
pub(super) fn entries<'a>(ps: &'a [Prop], name: &str) -> &'a [Val] {
    get(ps, name).map_or(&[], items)
}

pub(super) fn entries_mut<'a>(ps: &'a mut [Prop], name: &str) -> Option<&'a mut Vec<Val>> {
    get_mut(ps, name).and_then(items_mut)
}

/// A list field; None when it is missing or not a list.
pub(super) fn maybe_entries<'a>(ps: &'a [Prop], name: &str) -> Option<&'a Vec<Val>> {
    match &get(ps, name)?.val {
        Val::Arr { items, .. } => Some(items),
        _ => None,
    }
}

/// The struct number `i` of a list field.
pub(super) fn entry_mut<'a>(ps: &'a mut [Prop], list: &str, i: usize) -> Option<&'a mut Vec<Prop>> {
    entries_mut(ps, list)?.get_mut(i).and_then(fields_mut)
}

/// Takes the value number `i` out of a list field.
pub(super) fn take_entry(ps: &mut [Prop], list: &str, i: usize) -> Option<Val> {
    entries_mut(ps, list).filter(|v| i < v.len()).map(|v| v.remove(i))
}

pub(super) fn community(s: &Save) -> &[Prop] {
    part(&s.props, "CommunitySave")
}

pub(super) fn community_mut(s: &mut Save) -> Option<&mut Vec<Prop>> {
    part_mut(&mut s.props, "CommunitySave")
}

/// Map number `m` of the save.
pub(super) fn map_mut(s: &mut Save, m: usize) -> Result<&mut Vec<Prop>, String> {
    let maps = part_mut(&mut s.props, "MapSaveCollection").ok_or("the save has no maps")?;
    entry_mut(maps, "MapSaves", m).ok_or_else(|| format!("no map {m} in the save"))
}

/// A part of map number `m`, for example "VehicleCollection".
pub(super) fn map_part_mut<'a>(s: &'a mut Save, m: usize, name: &str) -> Result<&'a mut Vec<Prop>, String> {
    part_mut(map_mut(s, m)?, name).ok_or_else(|| format!("map {m} has no {name}"))
}

/// An edit of several steps: it works on a copy, so a failed one leaves the save as it was.
pub(super) fn attempt<T>(s: &mut Save, edit: impl FnOnce(&mut Save) -> Result<T, String>) -> Result<T, String> {
    let mut copy = s.clone();
    let done = edit(&mut copy)?;
    *s = copy;
    Ok(done)
}

/// Reads little endian numbers and texts from raw bytes; None when the bytes end too early.
pub(super) struct Bytes<'a>(pub(super) &'a [u8]);

impl<'a> Bytes<'a> {
    pub(super) fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (head, rest) = self.0.split_at_checked(n)?;
        self.0 = rest;
        Some(head)
    }

    fn four(&mut self) -> Option<[u8; 4]> {
        self.take(4)?.try_into().ok()
    }

    pub(super) fn byte(&mut self) -> Option<u8> {
        self.take(1).map(|b| b[0])
    }

    pub(super) fn int(&mut self) -> Option<i32> {
        self.four().map(i32::from_le_bytes)
    }

    pub(super) fn long(&mut self) -> Option<u32> {
        self.four().map(u32::from_le_bytes)
    }

    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}
