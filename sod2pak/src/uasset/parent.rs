//! The parent of a blueprint class. A class file stores only the values that differ from its parent.
use super::C;
use crate::R;

/// an import entry: class package (8), class name (8), outer (4), object name (8)
const IMPORT: usize = 28;
const EXPORT: usize = 72;

/// Package of the parent class ("/Game/items/backpackitems/extralargebackpackbase") of the class `name` ("X_C").
/// None when the parent is native code ("/Script/...") or the file has no such class.
pub fn parent(d: &[u8], name: &str) -> R<Option<String>> {
    let mut c = C { d, p: 20, names: vec![], imports: vec![], exports: vec![], out: vec![] };
    let custom = c.i32()? as usize;
    c.take(custom * 20 + 4)?;
    c.string()?;
    c.i32()?; // flags
    let (names, names_at) = (c.i32()?, c.i32()?);
    c.take(8)?; // gatherable text
    let (exports, exports_at) = (c.i32()?, c.i32()? as usize);
    c.i32()?;
    let imports_at = c.i32()? as usize;
    c.p = names_at as usize;
    for _ in 0..names {
        let s = c.string()?;
        c.take(4)?;
        c.names.push(s);
    }
    for i in 0..exports as usize {
        c.p = exports_at + EXPORT * i + 4; // after the class: super, outer, name
        let up = c.i32()?;
        c.i32()?;
        if c.name()? == name { return package_of(&mut c, imports_at, up); }
    }
    Ok(None)
}

/// Package that holds the imported object `i` (negative number = import).
fn package_of(c: &mut C, imports_at: usize, i: i32) -> R<Option<String>> {
    if i >= 0 { return Ok(None); }
    let at = |i: i32| imports_at + IMPORT * (-i - 1) as usize;
    c.p = at(i) + 16;
    let outer = c.i32()?;
    if outer >= 0 { return Ok(None); }
    c.p = at(outer) + 20;
    let package = c.name()?;
    // cooked files name packages in small letters ("/game/items/...")
    let own = package.get(..6).is_some_and(|s| s.eq_ignore_ascii_case("/game/"));
    Ok(own.then(|| format!("/Game/{}", &package[6..])))
}
