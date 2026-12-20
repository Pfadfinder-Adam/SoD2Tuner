//! sod2save dump <sav> [out.txt] | check <sav>... (roundtrip test)
use sod2save::Save;
use std::fs;
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    match a.first().map(String::as_str) {
        Some("dump") => {
            let s = Save::read(&fs::read(&a[1]).unwrap()).unwrap();
            let t = s.to_string();
            match a.get(2) { Some(o) => fs::write(o, t).unwrap(), None => print!("{t}") }
        }
        Some("check") => a[1..].iter().for_each(|p| check(p)),
        _ => eprintln!("sod2save dump <sav> [out] | check <sav>..."),
    }
}
/// Read a save and write it back: the body must stay the same.
fn check(p: &str) {
    let f = fs::read(p).unwrap();
    let (_, _, body, _) = Save::body(&f).unwrap();
    let s = match Save::read(&f) {
        Ok(s) => s,
        Err(e) => return println!("{p}: READ ERROR {e}"),
    };
    let b2 = s.body_bytes();
    let raws = count_raw(&s);
    let same = b2 == body;
    let (_, _, body3, _) = Save::body(&s.write()).unwrap();
    println!("{p}: body {} same={same} raw_blobs={raws} rewrite_ok={}", body.len(), body3 == body);
    if !same {
        let i = b2.iter().zip(&body).position(|(x, y)| x != y).unwrap_or(b2.len().min(body.len()));
        println!("  first diff at {i} (len {} vs {})", b2.len(), body.len());
    }
}
fn count_raw(s: &Save) -> usize {
    fn v(x: &sod2save::prop::Val) -> usize {
        use sod2save::prop::Val::*;
        match x { Raw(_) => 1, Props(ps) => ps.iter().map(|p| v(&p.val)).sum(), Arr { items, .. } => items.iter().map(v).sum(), Map { entries, .. } => entries.iter().map(|(a, b)| v(a) + v(b)).sum(), _ => 0 }
    }
    s.props.iter().map(|p| v(&p.val)).sum()
}
