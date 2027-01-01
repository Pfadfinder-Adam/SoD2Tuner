use super::*;

fn square(a: f32, b: f32, color: u8) -> Vec<Tri> {
    vec![Tri { p: [[a, a], [b, a], [b, b]], color }, Tri { p: [[a, a], [b, b], [a, b]], color }]
}

#[test]
fn a_square_fills_exactly_its_pixels() {
    let v = raster::View { center: [0.0, 0.0], scale: 1.0, size: [10, 10] };
    let px = raster::draw(&square(-2.0, 2.0, 1), &v);
    let land = raster::PALETTE[1].map(|x| x as u8);
    for (i, c) in px.chunks(3).enumerate() {
        let inside = (3..7).contains(&(i % 10)) && (3..7).contains(&(i / 10));
        assert_eq!(c == land, inside, "pixel {} {}", i % 10, i / 10);
    }
}

#[test]
fn a_later_layer_covers_an_earlier_one() {
    let v = raster::View { center: [0.0, 0.0], scale: 1.0, size: [10, 10] };
    let mut t = square(-5.0, 5.0, 1);
    t.extend(square(-1.0, 1.0, 3));
    let px = raster::draw(&t, &v);
    assert_eq!(px[(5 * 10 + 5) * 3..][..3], raster::PALETTE[3].map(|x| x as u8));
}

#[test]
fn a_turned_box_keeps_its_size() {
    let b = BoxOf { pos: [10.0, 20.0], half: [3.0, 1.0], turn: 90f32.to_radians(), ..Default::default() };
    let c = b.corners();
    assert!((c[0][0] - 11.0).abs() < 1e-3 && (c[0][1] - 17.0).abs() < 1e-3, "{c:?}");
}

/// all five maps of the game: terrain, names of all places, regions
#[test]
#[ignore]
fn maps_of_the_game() {
    let read = Db::load(&crate::find_game_paks()).expect("game files").files();
    for a in ["faustite", "danburite", "amethyst", "copper", "basalt"] {
        let t = std::time::Instant::now();
        let m = load(&read, a).unwrap();
        let no_name = m.sites.iter().filter(|s| s.name.en.is_empty() || s.name.ru.is_empty()).count();
        let no_region = m.sites.iter().filter(|s| s.region.is_none()).count();
        println!("{a}: {} / {} | {} triangles, {} places, {no_name} without a name, {no_region} without a region, {} regions, land {:?}, safe {:?}, {:?}", m.name.en, m.name.ru, m.tris.len(), m.sites.len(), m.regions.len(), m.land, m.safe, t.elapsed());
        let size = [1100, 800];
        let scale = (size[0] as f32 / (m.land[1][0] - m.land[0][0])).min(size[1] as f32 / (m.land[1][1] - m.land[0][1]));
        let v = raster::View { center: [(m.land[0][0] + m.land[1][0]) / 2.0, (m.land[0][1] + m.land[1][1]) / 2.0], scale, size };
        let t = std::time::Instant::now();
        let px = raster::draw(&m.tris, &v);
        println!("   drawn in {:?}", t.elapsed());
        if let Ok(d) = std::env::var("SOD2_PICS") { image::save_buffer(format!("{d}/map_{a}.png"), &px, size[0] as u32, size[1] as u32, image::ColorType::Rgb8).unwrap(); }
        assert!(!m.name.en.is_empty() && !m.sites.is_empty() && m.safe[0] > 0.0);
    }
}

/// Every base place of every map has its base data: name, text, slots.
#[test]
#[ignore]
fn bases_of_the_maps() {
    let read = Db::load(&crate::find_game_paks()).expect("game files").files();
    for a in ["faustite", "danburite", "amethyst", "copper", "basalt", "trumbull"] {
        let m = load(&read, a).unwrap();
        for (i, s) in m.sites.iter().enumerate().filter(|(_, s)| s.kind == "HomeSite") {
            let h = m.home(i);
            println!("{a}: {} | {}", s.name.en, h.map_or("NO BASE DATA".into(), |h| format!("{} / {} | influence {} people {} | free {:?} | built {:?}", h.name.en, h.name.ru, h.influence, h.members, h.free, h.built)));
            // the Heartland rally point names no place in its file (no LocationTag): only there a base place has no data
            assert!(a == "trumbull" || h.is_some_and(|h| !h.name.en.is_empty()), "{a}: {}", s.name.en);
        }
    }
}
