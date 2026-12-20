//! Draws the terrain for one view, smooth edges included (3x3 samples for each pixel).
use super::{Tri, P2};

/// colors as on the map of the game: outside, land, water, road, building
pub const PALETTE: [[u16; 3]; 5] = [[78, 82, 56], [129, 123, 96], [84, 100, 116], [186, 180, 150], [160, 153, 124]];
const SUB: usize = 3;

/// what is visible: world point in the middle and pixels per world unit
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct View { pub center: P2, pub scale: f32, pub size: [usize; 2] }

/// RGB picture of the view
pub fn draw(tris: &[Tri], v: &View) -> Vec<u8> {
    let [w, h] = v.size;
    let mut out = vec![0u8; w * h * 3];
    if w * h == 0 { return out; }
    let shown = visible(tris, v);
    let bands = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(1, 16);
    let rows = h.div_ceil(bands);
    std::thread::scope(|s| {
        for (i, part) in out.chunks_mut(rows * w * 3).enumerate() {
            let shown = &shown;
            s.spawn(move || band(shown, w, i * rows, part));
        }
    });
    out
}

/// triangles of the view in sample coordinates
fn visible(tris: &[Tri], v: &View) -> Vec<([P2; 3], u8)> {
    let k = v.scale * SUB as f32;
    let mid = [v.size[0] as f32 * SUB as f32 / 2.0, v.size[1] as f32 * SUB as f32 / 2.0];
    let place = |p: P2| [(p[0] - v.center[0]) * k + mid[0], (p[1] - v.center[1]) * k + mid[1]];
    let outside = |q: &[P2; 3], axis: usize| q.iter().all(|p| p[axis] < 0.0) || q.iter().all(|p| p[axis] > 2.0 * mid[axis]);
    tris.iter().map(|t| (t.p.map(place), t.color)).filter(|(q, _)| !outside(q, 0) && !outside(q, 1)).collect()
}

/// pixel rows from `top` on
fn band(tris: &[([P2; 3], u8)], w: usize, top: usize, out: &mut [u8]) {
    let (sw, sh) = (w * SUB, out.len() / (w * 3) * SUB);
    let mut ink = vec![0u8; sw * sh];
    for (p, color) in tris { fill(&mut ink, (sw, sh), (top * SUB) as f32, p, *color); }
    for (i, px) in out.chunks_exact_mut(3).enumerate() {
        let (x, y) = (i % w * SUB, i / w * SUB);
        let mut sum = [0u16; 3];
        for row in y..y + SUB {
            for c in &ink[row * sw + x..row * sw + x + SUB] { for k in 0..3 { sum[k] += PALETTE[*c as usize][k]; } }
        }
        for k in 0..3 { px[k] = (sum[k] / (SUB * SUB) as u16) as u8; }
    }
}

/// one triangle, row by row
fn fill(ink: &mut [u8], (w, h): (usize, usize), top: f32, p: &[P2; 3], color: u8) {
    let ys = p.map(|q| q[1] - top);
    let (low, high) = (ys[0].min(ys[1]).min(ys[2]), ys[0].max(ys[1]).max(ys[2]));
    if high < 0.0 || low > h as f32 { return; }
    for y in (low - 0.5).ceil().max(0.0) as usize..((high - 0.5).ceil().max(0.0) as usize).min(h) {
        let at = y as f32 + 0.5;
        let (mut from, mut to) = (f32::MAX, f32::MIN);
        for i in 0..3 {
            let j = (i + 1) % 3;
            if (ys[i] <= at) == (ys[j] <= at) { continue; }
            let x = p[i][0] + (at - ys[i]) / (ys[j] - ys[i]) * (p[j][0] - p[i][0]);
            (from, to) = (from.min(x), to.max(x));
        }
        let a = ((from - 0.5).ceil().max(0.0) as usize).min(w);
        let b = ((to - 0.5).ceil().max(0.0) as usize).min(w);
        if a < b { ink[y * w + a..y * w + b].fill(color); }
    }
}
