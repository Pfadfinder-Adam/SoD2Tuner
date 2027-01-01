use super::*;

fn sq(x: f32, y: f32, yaw: f32, large: bool) -> Square { Square { x, y, z: 0.0, yaw, large } }

#[test]
fn overlap() {
    let a = sq(0.0, 0.0, 0.0, false);
    assert!(!a.overlaps(&sq(600.0, 0.0, 0.0, false)), "sides touch");
    assert!(a.overlaps(&sq(590.0, 0.0, 0.0, false)));
    assert!(a.overlaps(&sq(700.0, 0.0, 45.0, false)), "a corner goes in");
    assert!(!a.overlaps(&sq(730.0, 0.0, 45.0, false)));
    assert!(!a.overlaps(&sq(750.0, 0.0, 0.0, true)));
    assert!(!a.overlaps(&Square { z: 300.0, ..a }), "another floor");
}

#[test]
fn snap_puts_side_to_side() {
    for yaw in [0.0, 30.0, -75.0] {
        let o = sq(1000.0, -500.0, yaw, false);
        let (x, y) = o.world(640.0, 35.0);
        let r = snapped(Square { x, y, ..o }, &[o], Snap::Near);
        let (u, v) = o.local(r.x - o.x, r.y - o.y);
        assert!((u - 600.0).abs() < 0.1 && v.abs() < 0.1, "{yaw}: {u} {v}");
        assert!(!r.overlaps(&o));
    }
}

#[test]
fn snap_never_makes_an_overlap_and_leaves_far_slots() {
    let o = sq(0.0, 0.0, 0.0, true);
    let on_top = sq(20.0, 20.0, 0.0, false);
    assert_eq!(snapped(on_top, &[o], Snap::Near), on_top);
    let far = sq(3000.0, 0.0, 0.0, false);
    assert_eq!(snapped(far, &[o], Snap::Near), far);
    let r = snapped(sq(1024.0, -76.0, 0.0, false), &[], Snap::Grid);
    assert_eq!((r.x, r.y), (1000.0, -100.0));
}

#[test]
fn bounds_and_turn() {
    let c = [([0.0, 0.0, 1000.0, 1000.0, 0.0], 2u8)];
    assert_eq!(trouble(&sq(0.0, 0.0, 0.0, false), &[], &c), "");
    assert_eq!(trouble(&sq(800.0, 0.0, 0.0, false), &[], &c), "За границей базы");
    assert_eq!((turned(170.0, 15.0), turned(-180.0, 0.0), turned(0.0, -15.0)), (-175.0, 180.0, -15.0));
}
