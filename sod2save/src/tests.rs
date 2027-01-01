//! Reading and writing of saves. The bytes are built here by hand, so the writer is not checked with itself.
use super::*;
use prop::{FStr, Val};

fn s(w: &mut Vec<u8>, t: &str) { w.extend((t.len() as i32 + 1).to_le_bytes()); w.extend(t.as_bytes()); w.push(0); }
fn tag(w: &mut Vec<u8>, name: &str, ty: &str, size: usize) { s(w, name); s(w, ty); w.extend((size as i32).to_le_bytes()); w.extend(0i32.to_le_bytes()); }
fn int(w: &mut Vec<u8>, name: &str, v: i32) { tag(w, name, "IntProperty", 4); w.push(0); w.extend(v.to_le_bytes()); }

fn body() -> Vec<u8> {
    let mut w = vec![];
    int(&mut w, "Count", 7);
    tag(&mut w, "On", "BoolProperty", 0); w.push(1); w.push(0);
    // a wide string
    let wide: Vec<u8> = "Имя\0".encode_utf16().flat_map(u16::to_le_bytes).collect();
    tag(&mut w, "Title", "StrProperty", 4 + wide.len()); w.push(0); w.extend((-4i32).to_le_bytes()); w.extend(&wide);
    // an array of structs
    let mut el = vec![];
    for i in [3, -1] { int(&mut el, "Index", i); s(&mut el, "None"); }
    let mut a = 2u32.to_le_bytes().to_vec();
    tag(&mut a, "Slots", "StructProperty", el.len()); s(&mut a, "ItemInstanceSave"); a.extend([0; 17]); a.extend(&el);
    tag(&mut w, "Slots", "ArrayProperty", a.len()); s(&mut w, "StructProperty"); w.push(0); w.extend(&a);
    // a type nobody knows
    tag(&mut w, "Odd", "StrangeProperty", 3); w.push(0); w.extend([9, 8, 7]);
    s(&mut w, "None");
    w.extend([0, 0, 0, 0]);
    w
}

fn file(body: &[u8]) -> Vec<u8> {
    // stored without matches: another packer than ours, as the game has its own
    let mut lz = vec![];
    let n = body.len();
    lz.push(if n < 15 { (n as u8) << 4 } else { 0xF0 });
    if n >= 15 { let mut k = n - 15; while k >= 255 { lz.push(255); k -= 255; } lz.push(k as u8); }
    lz.extend(body);
    let mut w = b"GVAS head DaytonSaveGame\0".to_vec();
    for x in [3, lz.len() as u32, n as u32] { w.extend(x.to_le_bytes()); }
    w.extend(&lz);
    w.extend([0; 40]);
    w
}

#[test]
fn an_unchanged_save_is_the_same_file() {
    let f = file(&body());
    assert!(Save::read(&f).unwrap().write() == f);
}

#[test]
fn one_change_changes_only_its_bytes() {
    let f = file(&body());
    let mut s = Save::read(&f).unwrap();
    s.props[0].val = Val::I32(8);
    let out = s.write();
    let (_, _, new, _) = Save::body(&out).unwrap();
    let old = body();
    let diff: Vec<usize> = (0..old.len()).filter(|i| old[*i] != new[*i]).collect();
    assert_eq!((new.len(), diff.len()), (old.len(), 1));
    assert!(out.ends_with(&[0; 40]) && out.starts_with(b"GVAS head DaytonSaveGame\0"));
    // and back again: the first file
    s.props[0].val = Val::I32(7);
    assert!(s.write() == f);
}

#[test]
fn a_longer_text_moves_the_sizes() {
    let mut s = Save::read(&file(&body())).unwrap();
    s.props[2].val = Val::Str(FStr::new("A much longer name"));
    let again = Save::read(&s.write()).unwrap();
    assert!(matches!(&again.props[2].val, Val::Str(x) if x.s == "A much longer name"));
    assert_eq!(again.props.len(), 5);
}

/// every cut and many broken bytes: an error or a save that comes back the same, never a panic
#[test]
fn a_damaged_file_never_gets_through_changed() {
    let f = file(&body());
    for n in 0..f.len() { if let Ok(s) = Save::read(&f[..n]) { assert!(s.write() == f[..n]); } }
    for i in 0..f.len() {
        for x in [0x00, 0x01, 0x7F, 0x80, 0xFF] {
            let mut d = f.clone();
            d[i] = x;
            if let Ok(s) = Save::read(&d) { assert!(s.write() == d, "byte {i} = {x:02x}"); }
        }
    }
}
