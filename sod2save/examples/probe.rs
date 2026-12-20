use std::fs;
fn u32at(b: &[u8], o: usize) -> u32 { u32::from_le_bytes(b[o..o + 4].try_into().unwrap()) }
fn main() {
    let p = std::env::args().nth(1).unwrap();
    let b = fs::read(&p).unwrap();
    // find class name end
    let o = b.windows(15).position(|w| w == b"DaytonSaveGame\0").unwrap() + 15;
    println!("after class at {o}: {} {} {} len={}", u32at(&b, o), u32at(&b, o + 4), u32at(&b, o + 8), b.len());
    let (csz, usz) = (u32at(&b, o + 4) as usize, u32at(&b, o + 8) as usize);
    let start = o + 12;
    println!("start {start} + csz {csz} = {} (file {})", start + csz, b.len());
    match lz4_flex::block::decompress(&b[start..(start + csz).min(b.len())], usz) {
        Ok(d) => { println!("ok {}", d.len()); fs::write(format!("{p}.raw"), &d).unwrap(); println!("tail {:02x?}", &b[(start + csz).min(b.len())..]); }
        Err(e) => println!("err {e}"),
    }
}
