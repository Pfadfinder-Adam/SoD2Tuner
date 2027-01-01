//! The base menu of base_layouts.uasset: slot buttons by their real places and outlines of the buildings.
use super::{i64at, u32at, Iggy};
use crate::R;
use std::collections::HashMap;

/// One base layout in base_layouts: the slot buttons to show. `new` = (new UIName, source UIName) buttons to add.
/// `boxes`: outlines to draw (center x, y, half x, half y, yaw degrees, kind: 0 = building, 1 = room, 2 = base bounds).
pub struct BaseMenu {
    pub slots: Vec<(String, bool, f32, f32)>,
    pub new: Vec<(String, String)>,
    pub boxes: Vec<([f32; 5], u8)>,
}

const W: f32 = 1132.0;
const H: f32 = 860.0;

/// Patch base_layouts.uasset: add buttons, place every button of each base by real slot positions, hide the drawn plan.
pub fn patch_base_layouts(u: &[u8], bases: &[BaseMenu]) -> R<(Vec<u8>, String)> {
    let rd = |o: usize| u32at(u, o) as usize;
    let (len, igo) = (rd(615), i64at(u, 623) as usize);
    if rd(619) != len || igo != 631 {
        return Err("base_layouts header not as expected".into());
    }
    let mut g = Iggy::load(u[igo..igo + len].to_vec())?;
    let mut log = String::new();
    for b in bases {
        patch_base(&mut g, b, &mut log)?;
    }
    let ni = g.build()?;
    let d = ni.len() as i64 - len as i64;
    let mut o = u[..igo].to_vec();
    o.extend(&ni);
    o.extend(&u[igo + len..]);
    let w32 = |o: &mut Vec<u8>, at: usize, v: i64| {
        o[at..at + 4].copy_from_slice(&(v as u32).to_le_bytes())
    };
    w32(&mut o, 615, ni.len() as i64);
    w32(&mut o, 619, ni.len() as i64);
    let bulk = (o.len() - 4) as i64;
    o[189..197].copy_from_slice(&bulk.to_le_bytes());
    w32(&mut o, 497, u32at(u, 497) as i64 + d);
    Ok((o, log))
}

impl Iggy {
    /// all place commands found in the fixup pointer fields (place = type 2 at a field-8 offset... ) : scan every
    /// pointer target that looks like a place command
    pub fn all_places(&self) -> Vec<i64> {
        let mut v: Vec<i64> = self
            .ptr_to
            .keys()
            .cloned()
            .filter(|&c| {
                c >= 0
                    && (c as usize) + 72 <= self.main_size
                    && self.u8at(c + 8) == 2
                    && (self.u8at(c + 9) & 1) != 0
            })
            .collect();
        v.sort();
        v.dedup();
        v
    }
    pub fn hex(&self, at: i64, n: usize) -> String {
        self.raw(at, n)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<Vec<_>>()
            .join(" ")
    }
}

fn corners(b: &[f32; 5]) -> [(f32, f32); 4] {
    let (s, c) = b[4].to_radians().sin_cos();
    [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(u, v)| {
        let (x, y) = (u * b[2], v * b[3]);
        (b[0] + x * c - y * s, b[1] + x * s + y * c)
    })
}

/// The layout of one base: buttons, their places, the plan picture and the outlines.
fn patch_base(g: &mut Iggy, b: &BaseMenu, log: &mut String) -> R<()> {
    let names: Vec<&str> = b
        .slots
        .iter()
        .map(|s| s.0.as_str())
        .filter(|n| !b.new.iter().any(|x| x.0 == *n))
        .collect();
    let first = *names.first().ok_or("base without slots")?;
    let start = find_layout(g, &names, first)?;
    let buttons = add_buttons(g, b, start, log)?;
    let fit = Fit::of(b);
    let places = spread(b, &fit);
    for (s, q) in b.slots.iter().zip(&places) {
        let c = *buttons.get(&s.0).ok_or(format!("no button {}", s.0))?;
        g.set_f32(c + 32, q.0);
        g.set_f32(c + 36, q.1);
    }
    let plan = plan_command(g, start);
    if let Some(pl) = plan {
        g.set_f32(pl + 16, 0.0);
        g.set_f32(pl + 28, 0.0);
    }
    if !b.boxes.is_empty() {
        let pl = plan.ok_or("no plan command")?;
        let n = draw_boxes(g, start, pl, &b.boxes, &fit)?;
        *log += &format!("{n} outline lines\n");
    }
    let (old, new) = raise_depth_limit(g, start)?;
    *log += &format!("depth limit {old} -> {new}\n");
    *log += &format!(
        "layout of {first}: {} buttons placed, scale {:.4} px/unit\n",
        b.slots.len(),
        fit.k
    );
    Ok(())
}

/// Start of the layout sprite list that holds every button of `names` and no other button.
fn find_layout(g: &Iggy, names: &[&str], first: &str) -> R<i64> {
    let mut lists = vec![];
    for c in g.places_named(first) {
        let ch = g.chain(g.list_start(c));
        let have: Vec<String> = ch.iter().filter_map(|&x| g.name_of(x)).collect();
        let holds_all = names.iter().all(|n| have.iter().any(|h| h == n));
        if holds_all && !lists.contains(&(have.len(), ch[0])) {
            lists.push((have.len(), ch[0]));
        }
    }
    let exact: Vec<i64> = lists
        .iter()
        .filter(|x| x.0 == names.len())
        .map(|x| x.1)
        .collect();
    if exact.len() != 1 {
        let (all, one) = (lists.len(), exact.len());
        return Err(format!("layout for {first}: {all} matches, {one} exact").into());
    }
    Ok(exact[0])
}

/// Copy the source button for every new one; returns all buttons of the layout by name.
fn add_buttons(
    g: &mut Iggy,
    b: &BaseMenu,
    start: i64,
    log: &mut String,
) -> R<HashMap<String, i64>> {
    let chain = g.chain(start);
    let mut by: HashMap<String, i64> = chain
        .iter()
        .filter_map(|&c| g.name_of(c).map(|n| (n, c)))
        .collect();
    let mut used: Vec<u16> = chain.iter().map(|&c| g.u16at(c + 40)).collect();
    for (nn, src) in &b.new {
        if by.contains_key(nn) {
            continue;
        }
        let c = *by.get(src).ok_or(format!("no button {src}"))?;
        let n = g.add_copy(c, g.place_size(c));
        let sa = g.add_string(nn);
        g.set_ptr(n + 64, Some(sa));
        let mut d = g.u16at(c + 40) + 1;
        while used.contains(&d) {
            d += 1;
        }
        used.push(d);
        g.set_u16(n + 40, d);
        let nx = g.next(c);
        g.set_ptr(n, nx);
        g.set_ptr(c, Some(n));
        if nx.is_none() {
            g.set_ptr(start - 8, Some(n));
        }
        by.insert(nn.clone(), n);
        *log += &format!("button {nn} (copy of {src}, depth {d})\n");
    }
    Ok(by)
}

/// The record of a sprite before its first command: u16 at -30 = greatest depth + 1, pointer to the first command at -16,
/// to the last one at -8. The game keeps a table of that many entries; a button deeper than that is outside it.
/// Raises the number when needed; returns (old, new).
pub fn raise_depth_limit(g: &mut Iggy, start: i64) -> R<(u16, u16)> {
    let chain = g.chain(start);
    if g.target(start - 16) != Some(start) || g.target(start - 8) != chain.last().copied() {
        return Err("sprite record not as expected".into());
    }
    let deepest = chain.iter().filter(|&&c| g.is_place(c)).map(|&c| g.u16at(c + 40)).max();
    let old = g.u16at(start - 30);
    let new = old.max(deepest.unwrap_or(0) + 1);
    g.set_u16(start - 30, new);
    Ok((old, new))
}

/// The drawn plan: the first unnamed place command of the list.
fn plan_command(g: &Iggy, start: i64) -> Option<i64> {
    let is_plan = |&c: &i64| g.is_place(c) && g.u8at(c + 9) & 64 == 0;
    g.chain(start).into_iter().find(is_plan)
}

/// World units to menu pixels: same orientation as the game drawings (x = X, y = Y), fitted into the window.
struct Fit {
    k: f32,
    ox: f32,
    oy: f32,
}

impl Fit {
    fn of(b: &BaseMenu) -> Fit {
        let (mut x0, mut x1, mut y0, mut y1) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
        let slots = b.slots.iter().map(|s| (s.2, s.3));
        let outlines = b.boxes.iter().flat_map(|(bx, _)| corners(bx));
        for q in slots.chain(outlines) {
            x0 = x0.min(q.0);
            x1 = x1.max(q.0);
            y0 = y0.min(q.1);
            y1 = y1.max(q.1);
        }
        let k = ((W - 220.0) / (x1 - x0).max(1.0)).min((H - 140.0) / (y1 - y0).max(1.0));
        Fit {
            k,
            ox: W / 2.0 - k * (x0 + x1) / 2.0,
            oy: H / 2.0 - k * (y0 + y1) / 2.0,
        }
    }
    fn px(&self, x: f32, y: f32) -> (f32, f32) {
        (self.ox + self.k * x, self.oy + self.k * y)
    }
}

/// Button places in pixels, pushed apart until no two overlap (at most 200 rounds).
fn spread(b: &BaseMenu, fit: &Fit) -> Vec<(f32, f32)> {
    let mut p: Vec<(f32, f32)> = b.slots.iter().map(|s| fit.px(s.2, s.3)).collect();
    for _ in 0..200 {
        let mut moved = false;
        for i in 0..p.len() {
            for j in i + 1..p.len() {
                let big = b.slots[i].1 || b.slots[j].1;
                moved |= push_apart(&mut p, i, j, big);
            }
        }
        for q in p.iter_mut() {
            q.0 = q.0.clamp(40.0, W - 40.0);
            q.1 = q.1.clamp(30.0, H - 30.0);
        }
        if !moved {
            break;
        }
    }
    p
}

/// Move two overlapping buttons apart along the shorter way; false when they do not overlap.
fn push_apart(p: &mut [(f32, f32)], i: usize, j: usize, big: bool) -> bool {
    let gap = 122.0;
    let (gx, gy) = if big {
        (gap * 1.6, gap * 1.6)
    } else {
        (gap, gap * 0.9)
    };
    let (dx, dy) = (p[j].0 - p[i].0, p[j].1 - p[i].1);
    let overlap = dx.abs() < gx && dy.abs() < gy;
    if !overlap {
        return false;
    }
    if gx - dx.abs() < gy - dy.abs() {
        let s = if dx >= 0.0 { 1.0 } else { -1.0 };
        let m = (gx - dx.abs()) / 2.0 + 0.5;
        p[i].0 -= s * m;
        p[j].0 += s * m;
    } else {
        let s = if dy >= 0.0 { 1.0 } else { -1.0 };
        let m = (gy - dy.abs()) / 2.0 + 0.5;
        p[i].1 -= s * m;
        p[j].1 += s * m;
    }
    true
}

/// Outlines as thin bars: copies of the plan command showing the solid bar shape (green, 182 x 28 px, x 0..182,
/// y -14..14). Kind 1 (rooms) gets a color transform (grey test). Bars go right after the plan; buttons move up to
/// depth + 1000 so the bars are under them.
fn draw_boxes(g: &mut Iggy, start: i64, pl: i64, boxes: &[([f32; 5], u8)], fit: &Fit) -> R<usize> {
    let bars: Vec<i64> = g
        .all_places()
        .into_iter()
        .filter(|&c| (g.f32at(c + 16) - 1.0329742).abs() < 1e-5 && g.u16at(c + 40) == 1)
        .collect();
    if bars.len() != 1 {
        return Err(format!("bar shape: {} hits", bars.len()).into());
    }
    let shape = g.target(bars[0] + 48).ok_or("bar shape null")?;
    let cxs: Vec<i64> = g
        .all_places()
        .into_iter()
        .filter(|&c| g.u8at(c + 9) == 7)
        .filter_map(|c| g.target(c + 72))
        .collect();
    let cx_src = *cxs.first().ok_or("no color transform to copy")?;
    for c in g.chain(start) {
        if g.name_of(c).is_some() {
            let d = g.u16at(c + 40);
            g.set_u16(c + 40, d + 1000);
        }
    }
    let mut prev = pl;
    let after = g.next(pl);
    let mut depth = 2u16;
    for (b, kind) in boxes {
        let q = corners(b);
        let t = match kind {
            0 => 3.0,
            1 => 1.5,
            _ => 4.0,
        };
        for i in 0..4 {
            let (p1, p2) = (q[i], q[(i + 1) % 4]);
            let ((x1, y1), (x2, y2)) = (fit.px(p1.0, p1.1), fit.px(p2.0, p2.1));
            let (dx, dy) = (x2 - x1, y2 - y1);
            let len = (dx * dx + dy * dy).sqrt();
            if len < 1.0 {
                continue;
            }
            let (c, s) = (dx / len, dy / len);
            let n = g.add_copy(pl, 64);
            if *kind == 1 {
                tint_gray(g, n, cx_src);
            }
            g.set_ptr(n + 48, Some(shape));
            g.set_u16(n + 40, depth);
            depth += 1;
            for (o, v) in [
                (16, c * len / 182.0),
                (20, s * len / 182.0),
                (24, -s * t / 28.0),
                (28, c * t / 28.0),
                (32, x1),
                (36, y1),
            ] {
                g.set_f32(n + o, v);
            }
            g.set_ptr(prev, Some(n));
            prev = n;
        }
    }
    g.set_ptr(prev, after);
    if depth >= 1000 {
        return Err("too many outline lines".into());
    }
    Ok((depth - 2) as usize)
}

/// Give the copied place `n` a name field (null) and a gray copy of the color transform `cx_src`.
fn tint_gray(g: &mut Iggy, n: i64, cx_src: i64) {
    // 80-byte place: +64 name, +72 color transform
    g.ext.extend([0u8; 16]);
    g.ext_fields.push((n + 64, 2));
    g.ext_fields.push((n + 72, 2));
    g.set_ptr(n + 64, None);
    let cx = g.add_copy(cx_src, 40);
    let gray = [0.0f32, 0.0, 0.0, 1.0, 0.62, 0.62, 0.62];
    for (i, v) in gray.into_iter().enumerate() {
        g.set_f32(cx + 4 + 4 * i as i64, v);
    }
    g.set_ptr(n + 72, Some(cx));
    g.put(n + 9, &[0x03]);
}
