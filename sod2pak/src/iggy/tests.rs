//! A small made-up Iggy file: two place commands with a name, and a fixup program that uses every kind of step.
use super::*;

/// main block: 0 = place A (72 bytes), 72 = place B (72 bytes), 144 = "ab", 152 = "cd", then empty space up to the end
const MAIN: usize = 2000;
const A: i64 = 0;
const B: i64 = 72;
const NAME_A: i64 = 144;
const NAME_B: i64 = 152;

fn put(b: &mut [u8], at: usize, v: &[u8]) { b[at..at + v.len()].copy_from_slice(v); }
fn main_block() -> Vec<u8> {
    let mut m = vec![0u8; MAIN];
    for (at, next, name) in [(A, Some(B), NAME_A), (B, None, NAME_B)] {
        let at = at as usize;
        put(&mut m, at, &next.map_or(1, |n| n - at as i64).to_le_bytes());
        m[at + 8] = 2;
        m[at + 9] = 64;
        put(&mut m, at + 40, &7u16.to_le_bytes());
        put(&mut m, at + 48, &1i64.to_le_bytes());
        put(&mut m, at + 64, &(name - (at as i64 + 64)).to_le_bytes());
    }
    for (at, s) in [(NAME_A, "ab"), (NAME_B, "cd")] { for (i, c) in s.encode_utf16().enumerate() { put(&mut m, at as usize + 2 * i, &c.to_le_bytes()); } }
    m
}
/// Type 0 = a place, type 1 = one u16. The steps cover 2000 bytes.
fn program() -> Vec<u8> {
    let mut p = vec![2u8, 72, 4, 0, 2, 40, 4, 48, 2, 64, 2, 2, 1, 0, 4];
    p.extend([0x80, 0]); // one place, the long way
    p.push(0x00); // one place
    p.extend([0x85, 1]); // six u16 = 156
    p.extend([0xD4, 1]); // two u16 = 160
    p.extend([0xFC, 9]); // nothing
    p.push(0xC3); // 8 bytes = 168
    p.extend([0xFD, 10, 2, 0, 5, 8, 4]); // u32 and u16 = 178
    p.extend([0xFE, 99]); // 100 bytes = 278
    p.push(0xFF);
    p.extend((MAIN as u32 - 278).to_le_bytes());
    p
}
fn file(progs: &[Vec<u8>]) -> Vec<u8> {
    let n = 1 + progs.len();
    let mut f = vec![0u8; 32 + 16 * n];
    put(&mut f, 0, &[0x49, 0x67, 0x0A, 0xED]);
    put(&mut f, 28, &(n as u32).to_le_bytes());
    for (i, part) in std::iter::once(&main_block()).chain(progs).enumerate() {
        let (at, len) = (f.len() as u32, part.len() as u32);
        for (k, v) in [i as u32, len, len, at].iter().enumerate() { put(&mut f, 32 + 16 * i + 4 * k, &v.to_le_bytes()); }
        f.extend(part);
    }
    f.extend(b"tail");
    f
}
fn sample() -> Vec<u8> { file(&[program()]) }

#[test]
fn places_names_and_order() {
    let g = Iggy::load(sample()).unwrap();
    assert_eq!((g.main_size, g.pointers_to(B), g.pointers_to(NAME_A)), (MAIN, vec![A], vec![A + 64]));
    assert_eq!((g.places_named("ab"), g.places_named("cd"), g.places_named("no")), (vec![A], vec![B], vec![]));
    assert_eq!((g.name_of(B), g.next(A), g.next(B)), (Some("cd".to_string()), Some(B), None));
    assert_eq!((g.list_start(B), g.chain(A), g.place_size(A)), (A, vec![A, B], 72));
    assert_eq!((g.u16at(40), g.u8at(8), g.string(NAME_A), g.find_all("cd")), (7, 2, "ab".to_string(), vec![NAME_B]));
}

#[test]
fn the_size_of_a_place_follows_its_flags() {
    let size = |flags: u8, filter: u8, rest: i64| {
        let mut f = sample();
        put(&mut f, 64 + 9, &[flags, filter]);
        put(&mut f, 64 + 48, &rest.to_le_bytes());
        Iggy::load(f).unwrap().place_size(A)
    };
    assert_eq!([size(0, 0, 1), size(64, 127, 1), size(2, 0, 1), size(8, 0, 1), size(8, 0, 100), size(32, 0, 1), size(0, 1, 1)], [64, 72, 80, 64, 88, 88, 96]);
}

/// A copy, a new name and new links live in the new file as if they had always been there.
#[test]
fn a_new_place_is_found_after_build() {
    let mut g = Iggy::load(sample()).unwrap();
    let c = g.add_copy(B, 72);
    let n = g.add_string("new");
    g.set_ptr(c + 64, Some(n));
    g.set_ptr(B, Some(c));
    g.set_u16(c + 40, 300);
    g.set_f32(c + 16, 1.5);
    let h = Iggy::load(g.build().unwrap()).unwrap();
    assert_eq!((h.chain(A), h.name_of(c), h.places_named("new")), (vec![A, B, c], Some("new".to_string()), vec![c]));
    assert_eq!((h.u16at(c + 40), h.f32at(c + 16), h.next(c)), (300, 1.5, None));
    assert_eq!(h.name_of(A), Some("ab".to_string()));
    assert!(h.main_size > MAIN && h.main_size.is_multiple_of(8));
}

#[test]
fn a_build_without_a_change_gives_the_same_file() { assert!(Iggy::load(sample()).unwrap().build().unwrap() == sample()); }

/// Several programs describe the same main block; only the last one grows, the others keep their bytes.
#[test]
fn only_the_last_program_grows() {
    let first = vec![0u8, 0xFF, 0xD0, 0x07, 0, 0];
    let f = file(&[first.clone(), program()]);
    let mut g = Iggy::load(f.clone()).unwrap();
    g.add_copy(A, 72);
    let o = g.build().unwrap();
    let h = Iggy::load(o.clone()).unwrap();
    let at = h.main_off + h.main_size;
    assert!(o[at..at + first.len()] == first[..]);
    assert!(o.ends_with(b"tail"));
    assert_eq!(h.chain((MAIN) as i64), [MAIN as i64, B]);
}

/// Two programs name the field at 0 and 64, one as a number: the links are found in any order of the programs.
#[test]
fn a_pointer_is_found_when_another_program_calls_it_a_number() {
    let numbers = vec![1u8, 72, 2, 0, 5, 64, 5, 0, 0xFF, 0x88, 0x07, 0, 0];
    for progs in [[numbers.clone(), program()], [program(), numbers]] {
        let g = Iggy::load(file(&progs)).unwrap();
        assert_eq!((g.pointers_to(B), g.pointers_to(NAME_A)), (vec![A], vec![A + 64]));
    }
}

#[test]
fn a_damaged_file_is_an_error_not_a_crash() {
    let f = sample();
    for cut in 0..f.len() - 4 { assert!(Iggy::load(f[..cut].to_vec()).is_err(), "cut at {cut}"); }
    for at in (0..64).chain(64 + MAIN..f.len() - 4) {
        for x in [0u8, 1, 0x7F, 0xC0, 0xFF] {
            let mut g = f.clone();
            g[at] = x;
            let _ = Iggy::load(g);
        }
    }
}
