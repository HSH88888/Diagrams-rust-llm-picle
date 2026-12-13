//! 계통도 그래프 추출: 선분·사각형·채움 블록·원 검출 + 골격 추적.
//!
//! 실제 사진·스캔에서는 상자와 배선이 붙어 있고, 라벨이 상자 안에 겹치고,
//! 화살촉이 작은 덩어리로 흩어진다. 그래서 연결 요소 하나로 노드를 정하지 않고
//! ① 글자 영역을 먼저 분리해 후보에서 빼고 ② 긴 선분의 짝과 변 검증으로 상자를
//! 찾고 ③ 색으로 채워진 큰 덩어리는 밀집 핵(core)을 뽑아 노드로 삼는다.

use crate::cutout::Cutout;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ShapeKind {
    Rect,
    Rounded,
    Circle,
    Diamond,
    Tank,
    Icon,
    Other,
}

impl ShapeKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            ShapeKind::Rect => "rect",
            ShapeKind::Rounded => "rounded",
            ShapeKind::Circle => "circle",
            ShapeKind::Diamond => "diamond",
            ShapeKind::Tank => "tank",
            ShapeKind::Icon => "icon",
            ShapeKind::Other => "other",
        }
    }
    pub fn from_str(s: &str) -> ShapeKind {
        match s {
            "rect" => ShapeKind::Rect,
            "rounded" => ShapeKind::Rounded,
            "circle" => ShapeKind::Circle,
            "diamond" => ShapeKind::Diamond,
            "tank" => ShapeKind::Tank,
            "icon" => ShapeKind::Icon,
            _ => ShapeKind::Other,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Node {
    pub id: usize,
    /// stable id from detection (survives deletions for the UI)
    pub base: usize,
    pub x: usize,
    pub y: usize,
    pub w: usize,
    pub h: usize,
    pub kind: ShapeKind,
    pub hollow: f32,
    pub ink_ratio: f32,
    /// bbox 대비 채움 비율 (area / w·h)
    pub fill: f32,
    pub label: String,
    pub glyphs: usize,
    pub text_h: usize,
    pub degree_in: usize,
    pub degree_out: usize,
    pub stroke: [u8; 3],
    /// 획 색의 색상환 칸(0..8)과 채도 — Transformer 입력
    pub hue: u8,
    pub sat: f32,
}

impl Node {
    pub fn cx(&self) -> f32 {
        self.x as f32 + self.w as f32 * 0.5
    }
    pub fn cy(&self) -> f32 {
        self.y as f32 + self.h as f32 * 0.5
    }
    pub fn aspect(&self) -> f32 {
        self.w as f32 / self.h.max(1) as f32
    }
    pub fn contains(&self, px: f32, py: f32, pad: f32) -> bool {
        px >= self.x as f32 - pad
            && py >= self.y as f32 - pad
            && px <= (self.x + self.w) as f32 + pad
            && py <= (self.y + self.h) as f32 + pad
    }
}

#[derive(Clone, Debug)]
pub struct Edge {
    pub a: usize,
    pub b: usize,
    /// 실제 배관·전선을 따라간 웨이포인트(꺾이는 점 포함)
    pub pts: Vec<(f32, f32)>,
    pub arrow: bool,
    pub dir_known: bool,
    pub len: f32,
    /// 선에서 잰 획 색 (컬러 P&ID 의 매체 구분)
    pub color: [u8; 3],
}

#[derive(Clone, Debug)]
pub struct TextRegion {
    pub x: usize,
    pub y: usize,
    pub w: usize,
    pub h: usize,
    pub glyphs: usize,
    pub node: Option<usize>,
}

#[derive(Clone, Default, Debug)]
pub struct GraphStats {
    pub components: usize,
    pub text_regions: usize,
    pub boxes: usize,
    pub circles: usize,
    pub icons: usize,
    pub wires: usize,
    pub arrow_ends: usize,
}

pub struct Graph {
    pub w: usize,
    pub h: usize,
    /// 입력 사진 대비 확대 배수 (좌표는 확대 공간; 밖으로 낼 때 나눈다)
    pub scale: usize,
    /// 사람이 고른 영역 힌트(0 전기 · 1 배관 · 2 로직). 없으면 뇌가 스스로 고른다.
    pub hint: Option<usize>,
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    pub texts: Vec<TextRegion>,
    pub stats: GraphStats,
    /// 글자(부품 이름·설명)를 뺀 선 잉크. 부품 상자는 지우지 않는다 —
    /// 선을 먼저 그리는 추적기(v1.1.2)가 종이의 모든 획을 그대로 따라간다.
    pub line_mask: Vec<u8>,
}

struct Comp {
    area: usize,
    minx: usize,
    miny: usize,
    maxx: usize,
    maxy: usize,
    cx: f32,
    cy: f32,
}

fn ccl(mask: &[u8], w: usize, h: usize) -> (Vec<u32>, Vec<Comp>) {
    let mut label = vec![0u32; w * h];
    let mut comps = vec![Comp { area: 0, minx: 0, miny: 0, maxx: 0, maxy: 0, cx: 0.0, cy: 0.0 }];
    let mut stack: Vec<usize> = Vec::new();
    let mut next = 1u32;
    for start in 0..w * h {
        if mask[start] == 0 || label[start] != 0 {
            continue;
        }
        stack.clear();
        stack.push(start);
        label[start] = next;
        let mut area = 0usize;
        let mut minx = w;
        let mut miny = h;
        let mut maxx = 0usize;
        let mut maxy = 0usize;
        let mut sx = 0u64;
        let mut sy = 0u64;
        while let Some(p) = stack.pop() {
            area += 1;
            let (x, y) = (p % w, p / w);
            minx = minx.min(x);
            maxx = maxx.max(x);
            miny = miny.min(y);
            maxy = maxy.max(y);
            sx += x as u64;
            sy += y as u64;
            for dy in -1i32..=1 {
                for dx in -1i32..=1 {
                    if dx == 0 && dy == 0 {
                        continue;
                    }
                    let xx = x as i32 + dx;
                    let yy = y as i32 + dy;
                    if xx < 0 || yy < 0 || xx >= w as i32 || yy >= h as i32 {
                        continue;
                    }
                    let q = yy as usize * w + xx as usize;
                    if mask[q] > 0 && label[q] == 0 {
                        label[q] = next;
                        stack.push(q);
                    }
                }
            }
        }
        comps.push(Comp {
            area,
            minx,
            miny,
            maxx,
            maxy,
            cx: sx as f32 / area as f32,
            cy: sy as f32 / area as f32,
        });
        next += 1;
    }
    (label, comps)
}

#[derive(Clone, Copy)]
struct Seg {
    horiz: bool,
    a0: usize,
    a1: usize,
    b0: usize,
    b1: usize,
}

impl Seg {
    fn len(&self) -> usize {
        self.a1 - self.a0
    }
    fn thick(&self) -> usize {
        self.b1 - self.b0
    }
    fn mid_b(&self) -> usize {
        (self.b0 + self.b1) / 2
    }
}

fn extract_segments(mask: &[u8], w: usize, h: usize, min_len: usize, max_thick: usize) -> Vec<Seg> {
    let mut segs: Vec<Seg> = Vec::new();
    let mut open: Vec<Seg> = Vec::new();
    for y in 0..h {
        let mut runs: Vec<(usize, usize)> = Vec::new();
        let mut x = 0;
        while x < w {
            if mask[y * w + x] == 0 {
                x += 1;
                continue;
            }
            let s = x;
            while x < w && mask[y * w + x] > 0 {
                x += 1;
            }
            if x - s >= min_len {
                runs.push((s, x));
            }
        }
        let mut next_open: Vec<Seg> = Vec::new();
        let mut used = vec![false; runs.len()];
        for seg in open.drain(..) {
            let mut matched = false;
            for (i, &(s, e)) in runs.iter().enumerate() {
                if used[i] {
                    continue;
                }
                let ov = (seg.a1.min(e)).saturating_sub(seg.a0.max(s));
                let uni = (seg.a1.max(e)).saturating_sub(seg.a0.min(s));
                if uni > 0 && ov as f32 / uni as f32 > 0.72 {
                    let mut m = seg;
                    m.a0 = m.a0.min(s);
                    m.a1 = m.a1.max(e);
                    m.b1 = y + 1;
                    next_open.push(m);
                    used[i] = true;
                    matched = true;
                    break;
                }
            }
            if !matched {
                segs.push(seg);
            }
        }
        for (i, &(s, e)) in runs.iter().enumerate() {
            if !used[i] {
                next_open.push(Seg { horiz: true, a0: s, a1: e, b0: y, b1: y + 1 });
            }
        }
        open = next_open;
    }
    segs.extend(open.drain(..));
    let mut out: Vec<Seg> = segs.iter().copied().filter(|s| s.thick() <= max_thick).collect();

    let mut open: Vec<Seg> = Vec::new();
    for x in 0..w {
        let mut runs: Vec<(usize, usize)> = Vec::new();
        let mut y = 0;
        while y < h {
            if mask[y * w + x] == 0 {
                y += 1;
                continue;
            }
            let s = y;
            while y < h && mask[y * w + x] > 0 {
                y += 1;
            }
            if y - s >= min_len {
                runs.push((s, y));
            }
        }
        let mut next_open: Vec<Seg> = Vec::new();
        let mut used = vec![false; runs.len()];
        for seg in open.drain(..) {
            let mut matched = false;
            for (i, &(s, e)) in runs.iter().enumerate() {
                if used[i] {
                    continue;
                }
                let ov = (seg.a1.min(e)).saturating_sub(seg.a0.max(s));
                let uni = (seg.a1.max(e)).saturating_sub(seg.a0.min(s));
                if uni > 0 && ov as f32 / uni as f32 > 0.72 {
                    let mut m = seg;
                    m.a0 = m.a0.min(s);
                    m.a1 = m.a1.max(e);
                    m.b1 = x + 1;
                    next_open.push(m);
                    used[i] = true;
                    matched = true;
                    break;
                }
            }
            if !matched {
                segs.push(seg);
            }
        }
        for (i, &(s, e)) in runs.iter().enumerate() {
            if !used[i] {
                next_open.push(Seg { horiz: false, a0: s, a1: e, b0: x, b1: x + 1 });
            }
        }
        open = next_open;
    }
    segs.extend(open.drain(..));
    out.extend(segs.into_iter().filter(|s| s.thick() <= max_thick));
    out
}

fn ink_frac(mask: &[u8], w: usize, h: usize, x0: i32, y0: i32, x1: i32, y1: i32) -> f32 {
    let x0 = x0.max(0) as usize;
    let y0 = y0.max(0) as usize;
    let x1 = (x1.max(0) as usize).min(w);
    let y1 = (y1.max(0) as usize).min(h);
    if x1 <= x0 || y1 <= y0 {
        return 0.0;
    }
    let mut n = 0u32;
    for y in y0..y1 {
        for x in x0..x1 {
            if mask[y * w + x] > 0 {
                n += 1;
            }
        }
    }
    n as f32 / ((x1 - x0) * (y1 - y0)) as f32
}

fn mask_frac(region: &[u8], w: usize, x: usize, y: usize, bw: usize, bh: usize) -> f32 {
    if bw == 0 || bh == 0 {
        return 0.0;
    }
    let mut n = 0u32;
    for yy in y..(y + bh) {
        for xx in x..(x + bw) {
            n += (region[yy * w + xx] > 0) as u32;
        }
    }
    n as f32 / (bw * bh) as f32
}

fn box_corners(mask: &[u8], w: usize, h: usize, x: usize, y: usize, bw: usize, bh: usize) -> (f32, f32, f32) {
    let t = (bw.min(bh) / 8).clamp(3, 8);
    let c1 = ink_frac(mask, w, h, x as i32, y as i32, (x + t) as i32, (y + t) as i32);
    let c2 = ink_frac(mask, w, h, (x + bw - t) as i32, y as i32, (x + bw) as i32, (y + t) as i32);
    let c3 = ink_frac(mask, w, h, x as i32, (y + bh - t) as i32, (x + t) as i32, (y + bh) as i32);
    let c4 = ink_frac(mask, w, h, (x + bw - t) as i32, (y + bh - t) as i32, (x + bw) as i32, (y + bh) as i32);
    let m1 = ink_frac(mask, w, h, (x + bw / 2 - 2) as i32, y as i32, (x + bw / 2 + 2) as i32, (y + t) as i32);
    let m2 = ink_frac(mask, w, h, (x + bw / 2 - 2) as i32, (y + bh - t) as i32, (x + bw / 2 + 2) as i32, (y + bh) as i32);
    let m3 = ink_frac(mask, w, h, x as i32, (y + bh / 2 - 2) as i32, (x + t) as i32, (y + bh / 2 + 2) as i32);
    let m4 = ink_frac(mask, w, h, (x + bw - t) as i32, (y + bh / 2 - 2) as i32, (x + bw) as i32, (y + bh / 2 + 2) as i32);
    let corner = (c1 + c2 + c3 + c4) / 4.0;
    let mid = (m1 + m2 + m3 + m4) / 4.0;
    let inner = ink_frac(
        mask,
        w,
        h,
        (x + bw / 4) as i32,
        (y + bh / 4) as i32,
        (x + bw * 3 / 4) as i32,
        (y + bh * 3 / 4) as i32,
    );
    (corner, mid, inner)
}

fn classify_shape(corner: f32, mid: f32, inner: f32, bw: usize, bh: usize) -> ShapeKind {
    let aspect = bw as f32 / bh as f32;
    if corner < 0.18 && mid > 0.12 {
        if aspect > 1.5 {
            ShapeKind::Rounded
        } else {
            ShapeKind::Circle
        }
    } else if corner > 0.26 && mid < 0.14 {
        ShapeKind::Diamond
    } else if inner < 0.20 {
        if aspect < 0.62 {
            ShapeKind::Tank
        } else {
            ShapeKind::Rect
        }
    } else {
        ShapeKind::Other
    }
}

/// A box already proved itself by having both sides and both rails: pick the
/// shape family only, never reject it for having a label inside.
fn box_kind(corner: f32, mid: f32, inner: f32, bw: usize, bh: usize) -> ShapeKind {
    let aspect = bw as f32 / bh as f32;
    if corner < 0.12 && mid > 0.10 && inner < 0.35 {
        if aspect > 1.5 {
            return ShapeKind::Rounded;
        }
        return ShapeKind::Circle;
    }
    if corner > 0.30 && mid < 0.10 {
        return ShapeKind::Diamond;
    }
    if aspect < 0.62 {
        return ShapeKind::Tank;
    }
    if corner < 0.20 && aspect > 1.4 {
        return ShapeKind::Rounded;
    }
    ShapeKind::Rect
}

fn perimeter_coverage(mask: &[u8], w: usize, h: usize, x: usize, y: usize, bw: usize, bh: usize) -> f32 {
    let mut hit = 0u32;
    let mut total = 0u32;
    // 선을 따라(±3) 그리고 선에 수직으로(±5) 함께 본다 — 후보 상자가 몇 px
    // 패딩되어 있어도 진짜 테두리를 찾는다.
    let check = |px: i32, py: i32, vertical: bool| -> bool {
        for d in -3i32..=3 {
            for e in -5i32..=5 {
                let xx = if vertical { px + e } else { px + d };
                let yy = if vertical { py + d } else { py + e };
                if xx >= 0 && yy >= 0 && (xx as usize) < w && (yy as usize) < h && mask[yy as usize * w + xx as usize] > 0 {
                    return true;
                }
            }
        }
        false
    };
    let mut xx = 0;
    while xx <= bw {
        total += 2;
        if check((x + xx) as i32, y as i32, false) {
            hit += 1;
        }
        if check((x + xx) as i32, (y + bh) as i32, false) {
            hit += 1;
        }
        xx += 2;
    }
    let mut yy = 0;
    while yy <= bh {
        total += 2;
        if check(x as i32, (y + yy) as i32, true) {
            hit += 1;
        }
        if check((x + bw) as i32, (y + yy) as i32, true) {
            hit += 1;
        }
        yy += 2;
    }
    hit as f32 / total.max(1) as f32
}

fn text_mask_coverage(tm: &[u8], w: usize, c: &BoxCand) -> f32 {
    mask_frac(tm, w, c.x, c.y, c.w, c.h)
}

fn iou(ax: usize, ay: usize, aw: usize, ah: usize, bx: usize, by: usize, bw: usize, bh: usize) -> f32 {
    let x0 = ax.max(bx);
    let y0 = ay.max(by);
    let x1 = (ax + aw).min(bx + bw);
    let y1 = (ay + ah).min(by + bh);
    if x1 <= x0 || y1 <= y0 {
        return 0.0;
    }
    let inter = ((x1 - x0) * (y1 - y0)) as f32;
    let ua = (aw * ah) as f32 + (bw * bh) as f32 - inter;
    if ua <= 0.0 {
        0.0
    } else {
        inter / ua
    }
}

/* ── 1. text regions ─────────────────────────────────────────────────── */

fn find_text(_mask: &[u8], w: usize, h: usize, comps: &[Comp], labels: &[u32]) -> (Vec<TextRegion>, Vec<u8>, Vec<bool>) {
    let mut glyph_idx: Vec<usize> = Vec::new();
    let mut is_glyph = vec![false; comps.len()];
    for (i, c) in comps.iter().enumerate().skip(1) {
        let cw = c.maxx - c.minx + 1;
        let ch = c.maxy - c.miny + 1;
        // 글자 한 글자: small, taller than wide-ish, moderate fill, not a long line
        if ch >= 7 && ch <= 54 && cw <= 60 && c.area >= 5 && c.area <= 3000 && cw <= ch * 3 + 6 {
            let fill = c.area as f32 / (cw * ch) as f32;
            if fill > 0.04 && fill < 0.92 {
                glyph_idx.push(i);
                is_glyph[i] = true;
            }
        }
    }
    glyph_idx.sort_by_key(|&i| (comps[i].miny / 6, comps[i].minx));
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for gi in glyph_idx {
        let c = &comps[gi];
        let ch = (c.maxy - c.miny + 1) as f32;
        let mut best: Option<(usize, f32)> = None;
        for (k, g) in groups.iter().enumerate() {
            let last = &comps[*g.last().unwrap()];
            let last_h = (last.maxy - last.miny + 1) as f32;
            let mh = ch.min(last_h).max(4.0);
            let vov = (last.maxy.min(c.maxy)).saturating_sub(last.miny.max(c.miny)) as f32;
            let hgap = c.minx as f32 - last.maxx as f32;
            if vov / mh > 0.35 && hgap < mh * 2.2 && hgap > -mh * 0.9 {
                let score = hgap.abs();
                if best.map(|(_, s)| score < s).unwrap_or(true) {
                    best = Some((k, score));
                }
            }
        }
        match best {
            Some((k, _)) => groups[k].push(gi),
            None => groups.push(vec![gi]),
        }
    }
    let mut texts: Vec<TextRegion> = Vec::new();
    for g in &groups {
        let mut minx = w;
        let mut miny = h;
        let mut maxx = 0;
        let mut maxy = 0;
        for &gi in g {
            let c = &comps[gi];
            minx = minx.min(c.minx);
            maxx = maxx.max(c.maxx);
            miny = miny.min(c.miny);
            maxy = maxy.max(c.maxy);
        }
        let bw = maxx - minx + 1;
        let bh = maxy - miny + 1;
        if bw < 6 || bh < 6 {
            continue;
        }
        // a lone arrowhead or speck is not text
        if g.len() == 1 && bw < 13 && bh < 13 {
            continue;
        }
        texts.push(TextRegion { x: minx, y: miny, w: bw, h: bh, glyphs: g.len(), node: None });
    }
    // merge multi-line label blocks (words stacked like "LEAN OIL / CIRCULATION PUMPS")
    let mut merged = true;
    while merged {
        merged = false;
        'outer: for i in 0..texts.len() {
            for j in 0..texts.len() {
                if i == j {
                    continue;
                }
                let a = &texts[i];
                let b = &texts[j];
                let ax1 = a.x + a.w;
                let bx1 = b.x + b.w;
                let hov = (ax1.min(bx1)).saturating_sub(a.x.max(b.x)) as f32;
                let hmin = a.w.min(b.w) as f32;
                let vgap = ((b.y as i32 - (a.y + a.h) as i32).max(b.y as i32 - (a.y + a.h) as i32))
                    .max((a.y as i32 - (b.y + b.h) as i32).max(0) as i32);
                if vgap >= 0 && (vgap as f32) < a.h.min(b.h) as f32 * 0.9 && hov / hmin.max(1.0) > 0.30 {
                    let nx = a.x.min(b.x);
                    let ny = a.y.min(b.y);
                    let nw = ax1.max(bx1) - nx;
                    let nh = (a.y + a.h).max(b.y + b.h) - ny;
                    let glyphs = a.glyphs + b.glyphs;
                    texts[i] = TextRegion { x: nx, y: ny, w: nw, h: nh, glyphs, node: None };
                    texts.remove(j);
                    merged = true;
                    break 'outer;
                }
            }
        }
    }
    let mut text_mask = vec![0u8; w * h];
    for t in &texts {
        for y in t.y.saturating_sub(2)..(t.y + t.h + 2).min(h) {
            for x in t.x.saturating_sub(2)..(t.x + t.w + 2).min(w) {
                text_mask[y * w + x] = 1;
            }
        }
    }
    let (_, compp) = (labels, ());
    let _ = compp;
    (texts, text_mask, is_glyph)
}

/* ── 2. boxes from paired long segments ──────────────────────────────── */

#[derive(Clone)]
struct BoxCand {
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    kind: ShapeKind,
    score: f32,
}

fn detect_boxes(mask: &[u8], w: usize, h: usize, text_mask: &[u8]) -> Vec<BoxCand> {
    let dbg = std::env::var("DG_DEBUG").is_ok();
    let segs = extract_segments(mask, w, h, 18, 11);
    let mut hs: Vec<Seg> = segs.iter().copied().filter(|s| s.horiz).collect();
    let mut vs: Vec<Seg> = segs.iter().copied().filter(|s| !s.horiz).collect();
    hs.sort_by_key(|s| s.a0);
    vs.sort_by_key(|s| s.a0);
    let mut out: Vec<BoxCand> = Vec::new();

    // side lookup: x bucket → list of vertical spans
    let mut side: std::collections::HashMap<usize, Vec<(usize, usize)>> = std::collections::HashMap::new();
    for s in &vs {
        side.entry(s.mid_b() / 3).or_default().push((s.a0, s.a1));
    }
    let side_cover = |x: usize, y0: usize, y1: usize| -> f32 {
        let span = (y1.saturating_sub(y0)).max(1) as f32;
        let mut best = 0.0f32;
        for k in (x / 3).saturating_sub(3)..=(x / 3) + 3 {
            if let Some(list) = side.get(&k) {
                for &(a0, a1) in list {
                    let ov = (a1.min(y1)).saturating_sub(a0.max(y0)) as f32;
                    if ov / span > best {
                        best = ov / span;
                    }
                }
            }
        }
        best
    };

    let mut n_pair = 0;
    let mut n_geom = 0;
    let mut n_side = 0;
    let mut n_text = 0;
    let mut n_inner = 0;
    let mut n_other = 0;
    // horizontal pairs (top/bottom)
    for i in 0..hs.len() {
        for j in i + 1..hs.len() {
            if hs[j].a0 > hs[i].a0 + 8 {
                break;
            }
            let (a, b) = (hs[i], hs[j]);
            if (a.a1 as i32 - b.a1 as i32).abs() > 9 {
                continue;
            }
            let x0 = a.a0.min(b.a0);
            let x1 = a.a1.max(b.a1);
            let bw = x1 - x0;
            let y0 = a.mid_b();
            let y1 = b.mid_b();
            if y1 <= y0 {
                continue;
            }
            let bh = y1 - y0;
            n_pair += 1;
            if bw < 34 || bh < 20 || bw > w * 9 / 10 || bh > h * 9 / 10 {
                continue;
            }
            if bw < bh / 6 || bh < bw / 14 {
                continue;
            }
            if a.len() < bw * 6 / 10 || b.len() < bw * 6 / 10 {
                continue;
            }
            n_geom += 1;
            let lc = side_cover(x0, y0, y1);
            let rc = side_cover(x1, y0, y1);
            if lc < 0.55 || rc < 0.55 {
                continue;
            }
            n_side += 1;
            if perimeter_coverage(mask, w, h, x0, y0, bw, bh) < 0.72 {
                continue;
            }
            if mask_frac(text_mask, w, x0, y0, bw, bh) > 0.74 {
                n_text += 1;
                continue;
            }
            let inner = ink_frac(mask, w, h, (x0 + bw / 4) as i32, (y0 + bh / 4) as i32, (x1 - bw / 4) as i32, (y1 - bh / 4) as i32);
            if false {
                n_inner += 1;
                continue;
            }
            let (corner, mid, _inner2) = box_corners(mask, w, h, x0, y0, bw, bh);
            let kind = box_kind(corner, mid, inner, bw, bh);
            let _ = &mut n_other;
            if out.iter().any(|c| iou(c.x, c.y, c.w, c.h, x0, y0, bw, bh) > 0.40) {
                continue;
            }
            out.push(BoxCand { x: x0, y: y0, w: bw, h: bh, kind, score: 1.0 + lc + rc });
        }
    }

    // vertical pairs (portrait shapes, e.g. columns / cabinets)
    for i in 0..vs.len() {
        for j in i + 1..vs.len() {
            if vs[j].a0 > vs[i].a0 + 8 {
                break;
            }
            let (a, b) = (vs[i], vs[j]);
            if (a.a1 as i32 - b.a1 as i32).abs() > 9 {
                continue;
            }
            let y0 = a.a0.min(b.a0);
            let y1 = a.a1.max(b.a1);
            let bh = y1 - y0;
            let x0 = a.mid_b().min(b.mid_b());
            let x1 = a.mid_b().max(b.mid_b());
            if x1 <= x0 {
                continue;
            }
            let bw = x1 - x0;
            if bw < 20 || bh < 34 || bw > w * 9 / 10 || bh > h * 9 / 10 {
                continue;
            }
            if a.len() < bh * 6 / 10 || b.len() < bh * 6 / 10 {
                continue;
            }
            if perimeter_coverage(mask, w, h, x0, y0, bw, bh) < 0.72 {
                continue;
            }
            let top = ink_frac(mask, w, h, x0 as i32, y0 as i32 - 14, x1 as i32, y0 as i32 + 12);
            let bot = ink_frac(mask, w, h, x0 as i32, y1 as i32 - 12, x1 as i32, y1 as i32 + 14);
            if top < 0.30 || bot < 0.30 {
                continue;
            }
            if mask_frac(text_mask, w, x0, y0, bw, bh) > 0.30 {
                continue;
            }
            let inner = ink_frac(mask, w, h, (x0 + bw / 4) as i32, (y0 + bh / 4) as i32, (x1 - bw / 4) as i32, (y1 - bh / 4) as i32);
            if false {
                continue;
            }
            let (corner, mid, _i) = box_corners(mask, w, h, x0, y0, bw, bh);
            let kind = box_kind(corner, mid, inner, bw, bh);
            if out.iter().any(|c| iou(c.x, c.y, c.w, c.h, x0, y0, bw, bh) > 0.40) {
                continue;
            }
            out.push(BoxCand { x: x0, y: y0, w: bw, h: bh, kind, score: 1.0 });
        }
    }
    if dbg {
        eprintln!(
            "boxes: segs={} h={} v={} pairs={} geom={} side={} text={} inner={} out={}",
            segs.len(), hs.len(), vs.len(), n_pair, n_geom, n_side, n_text, n_inner, out.len()
        );
    }
    out.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap());
    out.truncate(260);
    out
}

/* ── 3. filled blobs → dense core ────────────────────────────────────── */

fn detect_blobs(mask: &[u8], w: usize, h: usize, comps: &[Comp], labels: &[u32], text_mask: &[u8], long_line: &[u8]) -> Vec<BoxCand> {
    let mut out: Vec<BoxCand> = Vec::new();
    for (ci, c) in comps.iter().enumerate().skip(1) {
        let cw = c.maxx - c.minx + 1;
        let ch = c.maxy - c.miny + 1;
        if c.area < 320 || cw < 22 || ch < 20 {
            continue;
        }
        let bbox_fill = c.area as f32 / (cw * ch) as f32;
        // a fill glued to long wires has a huge bbox: judge by its dense core
        if bbox_fill < 0.02 {
            continue;
        }
        if mask_frac(text_mask, w, c.minx, c.miny, cw, ch) > 0.45 {
            continue;
        }
        // dense core: rows/cols where the component covers most of the line
        let mut col = vec![0u32; cw];
        let mut row = vec![0u32; ch];
        for y in c.miny..=c.maxy {
            for x in c.minx..=c.maxx {
                if labels[y * w + x] as usize == ci {
                    col[x - c.minx] += 1;
                    row[y - c.miny] += 1;
                }
            }
        }
        let cmax = col.iter().cloned().max().unwrap_or(1).max(1) as f32;
        let rmax = row.iter().cloned().max().unwrap_or(1).max(1) as f32;
        let cthr = cmax * 0.5;
        let rthr = rmax * 0.5;
        let mut cx0 = 0;
        let mut cx1 = cw;
        let mut best_run = (0usize, 0usize);
        let mut run_start: Option<usize> = None;
        for x in 0..cw {
            let hit = col[x] as f32 >= cthr;
            match (hit, run_start) {
                (true, None) => run_start = Some(x),
                (false, Some(s)) => {
                    if x - s > best_run.1 - best_run.0 {
                        best_run = (s, x);
                    }
                    run_start = None;
                }
                _ => {}
            }
        }
        if let Some(s) = run_start {
            if cw - s > best_run.1 - best_run.0 {
                best_run = (s, cw);
            }
        }
        if best_run.1 - best_run.0 >= 18 {
            cx0 = best_run.0;
            cx1 = best_run.1;
        }
        let mut best_run = (0usize, 0usize);
        let mut run_start: Option<usize> = None;
        for y in 0..ch {
            let hit = row[y] as f32 >= rthr;
            match (hit, run_start) {
                (true, None) => run_start = Some(y),
                (false, Some(s)) => {
                    if y - s > best_run.1 - best_run.0 {
                        best_run = (s, y);
                    }
                    run_start = None;
                }
                _ => {}
            }
        }
        if let Some(s) = run_start {
            if ch - s > best_run.1 - best_run.0 {
                best_run = (s, ch);
            }
        }
        let mut cy0 = 0;
        let mut cy1 = ch;
        if best_run.1 - best_run.0 >= 16 {
            cy0 = best_run.0;
            cy1 = best_run.1;
        }
        let bx = c.minx + cx0;
        let by = c.miny + cy0;
        let bw = cx1 - cx0;
        let bh = cy1 - cy0;
        if bw < 22 || bh < 20 || bw > w * 9 / 10 || bh > h * 9 / 10 {
            continue;
        }
        let core_fill = ink_frac(mask, w, h, bx as i32, by as i32, (bx + bw) as i32, (by + bh) as i32);
        if core_fill < 0.35 {
            continue;
        }
        // arrowheads: tiny solid wedges sitting on a wire
        if bw < 40 && bh < 40 {
            let mut on_line = false;
            for yy in by.saturating_sub(6)..(by + bh + 6).min(h) {
                for xx in bx.saturating_sub(6)..(bx + bw + 6).min(w) {
                    if long_line[yy * w + xx] > 0 {
                        on_line = true;
                        break;
                    }
                }
                if on_line {
                    break;
                }
            }
            if on_line && bbox_fill > 0.45 {
                continue;
            }
        }
        let (corner, mid, inner) = box_corners(mask, w, h, bx, by, bw, bh);
        let aspect = bw as f32 / bh as f32;
        let kind = if aspect < 0.62 && inner > 0.5 {
            ShapeKind::Tank
        } else if aspect > 3.2 && bh < 30 {
            ShapeKind::Rect
        } else if bbox_fill > 0.7 {
            if aspect > 2.4 {
                ShapeKind::Rect
            } else {
                ShapeKind::Icon
            }
        } else {
            classify_shape(corner, mid, inner, bw, bh)
        };
        let kind = if kind == ShapeKind::Other { ShapeKind::Rect } else { kind };
        if out.iter().any(|o| iou(o.x, o.y, o.w, o.h, bx, by, bw, bh) > 0.35) {
            continue;
        }
        out.push(BoxCand { x: bx, y: by, w: bw, h: bh, kind, score: 0.8 + core_fill });
    }
    out
}

/* ── 3b. enclosed interiors: every closed outline is a shape ─────────── */

fn detect_enclosed(mask: &[u8], long_line: &[u8], w: usize, h: usize, text_mask: &[u8]) -> Vec<BoxCand> {
    // A drawing sheet has a border rectangle: it blocks the outside flood and
    // turns the whole page into one enclosed region. Erase that rim and retry.
    let mut m = mask.to_vec();
    {
        // page frames and title-block borders are ultra-long straight lines:
        // remove them so the outside flood can come in
        let segs = extract_segments(mask, w, h, (w * 55 / 100).max(60), 12);
        for sg in &segs {
            if sg.horiz && sg.len() > w * 55 / 100 {
                for y in sg.b0..sg.b1.min(h) {
                    for x in sg.a0..sg.a1.min(w) {
                        m[y * w + x] = 0;
                    }
                }
            } else if !sg.horiz && sg.len() > h * 55 / 100 {
                for x in sg.b0..sg.b1.min(w) {
                    for y in sg.a0..sg.a1.min(h) {
                        m[y * w + x] = 0;
                    }
                }
            }
        }
    }
    let (first, flooded) = enclosed_pass(&m, long_line, w, h, text_mask);
    if flooded < 0.30 {
        // the page is walled in by a frame: open it by clearing the outer rim
        let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0usize, 0usize);
        for y in 0..h {
            for x in 0..w {
                if m[y * w + x] > 0 {
                    x0 = x0.min(x);
                    y0 = y0.min(y);
                    x1 = x1.max(x);
                    y1 = y1.max(y);
                }
            }
        }
        if x1 > x0 + 10 && y1 > y0 + 10 {
            for t in 0..7usize {
                for x in x0..=x1 {
                    m[(y0 + t).min(h - 1) * w + x] = 0;
                    m[y1.saturating_sub(t) * w + x] = 0;
                }
                for y in y0..=y1 {
                    m[y * w + (x0 + t).min(w - 1)] = 0;
                    m[y * w + x1.saturating_sub(t)] = 0;
                }
            }
        }
        return enclosed_pass(&m, long_line, w, h, text_mask).0;
    }
    let mut cands0 = first;
    for _pass in 0..3 {
        let big = cands0.iter().max_by_key(|c| c.w * c.h).cloned();
        let frame = match &big {
            Some(b) => b.w > w * 55 / 100 && b.h > h * 55 / 100,
            None => false,
        };
        if !frame {
            return cands0;
        }
        let b = big.unwrap();
        let (x0, y0) = (b.x.saturating_sub(8), b.y.saturating_sub(8));
        let (x1, y1) = ((b.x + b.w + 8).min(w - 1), (b.y + b.h + 8).min(h - 1));
        let (ax0, ay0) = (b.x.min(x0), b.y.min(y0));
        let (ax1, ay1) = ((b.x + b.w).max(x1), (b.y + b.h).max(y1));
        for t in 0..10usize {
            for x in ax0..=ax1.min(w - 1) {
                m[(ay0 + t).min(h - 1) * w + x] = 0;
                m[ay1.saturating_sub(t).min(h - 1) * w + x] = 0;
            }
            for y in ay0..=ay1.min(h - 1) {
                m[y * w + (ax0 + t).min(w - 1)] = 0;
                m[y * w + ax1.saturating_sub(t).min(w - 1)] = 0;
            }
        }
        cands0 = enclosed_pass(&m, long_line, w, h, text_mask).0;
    }
    cands0
}

fn enclosed_pass(mask: &[u8], long_line: &[u8], w: usize, h: usize, text_mask: &[u8]) -> (Vec<BoxCand>, f32) {
    let is_long_line = |x: usize, y: usize| -> bool { long_line[y * w + x] > 0 };
    // flood the outside background; whatever stays unvisited is enclosed by ink
    let mut outside = vec![false; w * h];
    let mut stack: Vec<usize> = Vec::new();
    for x in 0..w {
        for &y in &[0usize, h - 1] {
            let i = y * w + x;
            if mask[i] == 0 && !outside[i] {
                outside[i] = true;
                stack.push(i);
            }
        }
    }
    for y in 0..h {
        for &x in &[0usize, w - 1] {
            let i = y * w + x;
            if mask[i] == 0 && !outside[i] {
                outside[i] = true;
                stack.push(i);
            }
        }
    }
    while let Some(p) = stack.pop() {
        let (x, y) = (p % w, p / w);
        let mut push = |xx: usize, yy: usize, outside: &mut Vec<bool>, stack: &mut Vec<usize>| {
            let q = yy * w + xx;
            if mask[q] == 0 && !outside[q] {
                outside[q] = true;
                stack.push(q);
            }
        };
        if x > 0 {
            push(x - 1, y, &mut outside, &mut stack);
        }
        if x + 1 < w {
            push(x + 1, y, &mut outside, &mut stack);
        }
        if y > 0 {
            push(x, y - 1, &mut outside, &mut stack);
        }
        if y + 1 < h {
            push(x, y + 1, &mut outside, &mut stack);
        }
    }
    let mut inside = vec![0u8; w * h];
    for i in 0..w * h {
        if mask[i] == 0 && !outside[i] {
            inside[i] = 255;
        }
    }
    let (_, comps) = ccl(&inside, w, h);
    let mut cands: Vec<BoxCand> = Vec::new();
    for c in comps.iter().skip(1) {
        let bw = c.maxx - c.minx + 1;
        let bh = c.maxy - c.miny + 1;
        // single-line symbols: a small closed shape threaded on a wire
        if c.area >= 60 && c.area < 1800 && bw >= 8 && bh >= 12 && bw <= 70 && bh <= 70 {
            let mut on_line = false;
            'probe: for y in c.miny.saturating_sub(4)..(c.maxy + 5).min(h) {
                for x in c.minx.saturating_sub(4)..(c.maxx + 5).min(w) {
                    if text_mask[y * w + x] > 0 {
                        continue;
                    }
                    if is_long_line(x, y) {
                        on_line = true;
                        break 'probe;
                    }
                }
            }
            if on_line {
                let x = c.minx.saturating_sub(3);
                let y = c.miny.saturating_sub(3);
                let ww = (bw + 6).min(w - x);
                let hh = (bh + 6).min(h - y);
                cands.push(BoxCand { x, y, w: ww, h: hh, kind: ShapeKind::Icon, score: 0.9 });
            }
            continue;
        }
        if c.area < 180 || bw < 18 || bh < 14 {
            continue;
        }
        if bw > w * 92 / 100 || bh > h * 92 / 100 {
            continue;
        }
        let fill = c.area as f32 / (bw * bh) as f32;
        if fill < 0.30 {
            continue;
        }
        // skip letter holes and tiny instrument bubbles
        if bw < 22 || bh < 18 {
            continue;
        }
        let x = c.minx.saturating_sub(4);
        let y = c.miny.saturating_sub(4);
        let bw2 = (bw + 8).min(w - x);
        let bh2 = (bh + 8).min(h - y);
        let aspect = bw2 as f32 / bh2 as f32;
        if !(0.18..=8.0).contains(&aspect) {
            continue;
        }
        let has_text = mask_frac(text_mask, w, c.minx, c.miny, bw, bh) > 0.02;
        let kind = if fill > 0.93 {
            ShapeKind::Rect
        } else if fill > 0.80 {
            if aspect > 1.35 {
                ShapeKind::Rounded
            } else {
                ShapeKind::Circle
            }
        } else if fill > 0.62 {
            if aspect > 0.75 && aspect < 1.35 {
                ShapeKind::Diamond
            } else {
                ShapeKind::Rounded
            }
        } else {
            ShapeKind::Icon
        };
        let mut score = 0.7 + fill * 0.4;
        if has_text {
            score += 0.25;
        }
        if kind == ShapeKind::Icon && !has_text {
            continue;
        }
        cands.push(BoxCand { x, y, w: bw2, h: bh2, kind, score });
    }
    // a page frame encloses the whole drawing: drop regions that contain others
    let mut kept: Vec<BoxCand> = Vec::new();
    cands.sort_by(|a, b| (b.w * b.h).cmp(&(a.w * a.h)));
    for c in cands {
        let inside_other = kept.iter().any(|k| {
            c.x >= k.x && c.y >= k.y && c.x + c.w <= k.x + k.w && c.y + c.h <= k.y + k.h
        });
        if inside_other {
            continue;
        }
        // the frame is the one region that contains several shapes
        let contains = kept.iter().filter(|k| k.x >= c.x && k.y >= c.y && k.x + k.w <= c.x + c.w && k.y + k.h <= c.y + c.h).count();
        if contains >= 3 && c.w > w / 2 {
            continue;
        }
        kept.push(c);
    }
    kept.truncate(200);
    let flooded = outside.iter().filter(|&&v| v).count() as f32 / (w * h) as f32;
    (kept, flooded)
}

/* ── 4. icons / circles from components ──────────────────────────────── */

fn detect_icons(
    mask: &[u8],
    w: usize,
    h: usize,
    comps: &[Comp],
    text_mask: &[u8],
    boxes: &[BoxCand],
) -> Vec<BoxCand> {
    let mut out: Vec<BoxCand> = Vec::new();
    for c in comps.iter().skip(1) {
        let cw = c.maxx - c.minx + 1;
        let ch = c.maxy - c.miny + 1;
        if cw < 20 || ch < 18 || cw > 420 || ch > 420 {
            continue;
        }
        if mask_frac(text_mask, w, c.minx, c.miny, cw, ch) > 0.28 {
            continue;
        }
        if boxes.iter().any(|b| iou(b.x, b.y, b.w, b.h, c.minx, c.miny, cw, ch) > 0.45) {
            continue;
        }
        let fill = c.area as f32 / (cw * ch) as f32;
        if fill < 0.05 {
            continue;
        }
        // thin long shapes are wires
        if cw.max(ch) as f32 / cw.min(ch).max(1) as f32 > 7.0 {
            continue;
        }
        let (corner, mid, inner) = box_corners(mask, w, h, c.minx, c.miny, cw, ch);
        let kind = classify_shape(corner, mid, inner, cw, ch);
        let kind = if kind == ShapeKind::Other {
            if fill > 0.18 && cw.min(ch) >= 22 {
                ShapeKind::Icon
            } else {
                continue;
            }
        } else {
            kind
        };
        out.push(BoxCand { x: c.minx, y: c.miny, w: cw, h: ch, kind, score: 0.5 + fill });
    }
    out.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap());
    let mut kept: Vec<BoxCand> = Vec::new();
    for cand in out {
        if kept.iter().any(|k| iou(k.x, k.y, k.w, k.h, cand.x, cand.y, cand.w, cand.h) > 0.35) {
            continue;
        }
        kept.push(cand);
    }
    kept.truncate(180);
    kept
}

/* ── 5. assemble ─────────────────────────────────────────────────────── */

pub fn build(cut: &Cutout, img: &crate::png::Image, scale: usize) -> Graph {
    let w = cut.w;
    let h = cut.h;
    let mask = &cut.mask;
    let mut stats = GraphStats::default();
    let (labels, comps) = ccl(mask, w, h);
    stats.components = comps.len().saturating_sub(1);

    let (mut texts, text_mask, is_glyph) = find_text(mask, w, h, &comps, &labels);
    stats.text_regions = texts.len();

    let boxes = detect_boxes(mask, w, h, &text_mask);
    let mut long_line = vec![0u8; w * h];
    {
        let segs = extract_segments(mask, w, h, 30, 14);
        for s in &segs {
            if s.horiz {
                for y in s.b0..s.b1.min(h) {
                    for x in s.a0..s.a1.min(w) {
                        long_line[y * w + x] = 1;
                    }
                }
            } else {
                for x in s.b0..s.b1.min(w) {
                    for y in s.a0..s.a1.min(h) {
                        long_line[y * w + x] = 1;
                    }
                }
            }
        }
    }
    let blobs = detect_blobs(mask, w, h, &comps, &labels, &text_mask, &long_line);
    let icons = detect_icons(mask, w, h, &comps, &text_mask, &boxes);
    let enclosed = detect_enclosed(mask, &long_line, w, h, &text_mask);
    if std::env::var("DG_DEBUG").is_ok() {
        eprintln!("enclosed={} boxes={} blobs={} icons={}", enclosed.len(), boxes.len(), blobs.len(), icons.len());
        for c in enclosed.iter().take(6) {
            eprintln!("  enc {}x{}@({},{}) {:?} score={:.2}", c.w, c.h, c.x, c.y, c.kind, c.score);
        }
    }
    stats.boxes = boxes.len();
    stats.circles = icons.iter().filter(|b| b.kind == ShapeKind::Circle).count();
    stats.icons = icons.iter().filter(|b| b.kind != ShapeKind::Circle).count();

    let mut allbo: Vec<BoxCand> = Vec::new();
    allbo.extend(enclosed);
    allbo.extend(boxes);
    allbo.extend(blobs);
    allbo.extend(icons);
    allbo.retain(|c| !(c.w > w * 60 / 100 && c.h > h * 60 / 100) && !(c.w > w * 92 / 100) && !(c.h > h * 92 / 100));
    allbo.sort_by(|a, b| (b.w * b.h).cmp(&(a.w * a.h)));
    let mut kept: Vec<BoxCand> = Vec::new();
    for c in allbo {
        // drop duplicates and boxes inside bigger boxes (instrument bubbles inside panels)
        if kept.iter().any(|k| iou(k.x, k.y, k.w, k.h, c.x, c.y, c.w, c.h) > 0.42) {
            continue;
        }
        // a nested component inside a panel is still its own node
        kept.push(c);
    }
    // drop page frames / giant blocks (a component is never most of the sheet)
    kept.retain(|c| !(c.w > w * 60 / 100 && c.h > h * 60 / 100) && !(c.w > w * 92 / 100) && !(c.h > h * 92 / 100));
    // a big outline that encloses several components is a panel/frame, not a
    // component: keeping it would erase every wire inside it
    {
        let mut drop = vec![false; kept.len()];
        for i in 0..kept.len() {
            let a = &kept[i];
            let mut inside = 0;
            for j in 0..kept.len() {
                if i == j {
                    continue;
                }
                let b = &kept[j];
                if b.x >= a.x && b.y >= a.y && b.x + b.w <= a.x + a.w && b.y + b.h <= a.y + a.h {
                    inside += 1;
                }
            }
            if inside >= 2 {
                drop[i] = true;
            }
        }
        let nd = drop.iter().filter(|&&d| d).count();
        if std::env::var("DG_DEBUG").is_ok() {
            eprintln!("parent-merge dropped {}", nd);
        }
        let mut k = 0;
        kept.retain(|_| {
            let d = drop[k];
            k += 1;
            !d
        });
    }
    if std::env::var("DG_DEBUG").is_ok() {
        eprintln!("before filters: {}", kept.len());
    }
    // 글자가 차지한 후보(제목·설명 글줄)는 부품이 아니다
    let mut dbg_drop_text = 0;
    let mut dbg_drop_asp = 0;
    let mut dbg_drop_area = 0;
    let mut dbg_drop_blank = 0;
    kept.retain(|c| {
        if c.w < 14 || c.h < 12 {
            return false;
        }
        let tf = mask_frac(&text_mask, w, c.x, c.y, c.w, c.h);
        // 글자가 차지했더라도 둘레에 선이 있으면 부품 상자다.
        // 둘레 선이 없으면 제목·설명 글줄이므로 부품이 아니다.
        if c.w < w / 2 && c.h < h / 3 && text_mask_coverage(&text_mask, w, c) > 0.5 {
            let per = perimeter_coverage(mask, w, h, c.x, c.y, c.w, c.h);
            if per < 0.45 {
                if std::env::var("DG_DEBUG").is_ok() {
                    eprintln!("  drop text-only {}x{}@({},{}) per={:.2}", c.w, c.h, c.x, c.y, per);
                }
                dbg_drop_text += 1;
                return false;
            }
        }
        // 화면을 크게 덮는 닫힌 영역은 테두리/도면 틀이나 큰 덩어리
        if c.w > w * 30 / 100 && c.h > h * 30 / 100 {
            let ink = ink_frac(mask, w, h, c.x as i32, c.y as i32, (c.x + c.w) as i32, (c.y + c.h) as i32);
            if ink < 0.06 {
                return false;
            }
        }
        // 배관에 둘러싸인 빈 공간은 부품이 아니다 (부품은 도면의 일부만 차지한다)
        if (c.w * c.h) as f32 > (w * h) as f32 * 0.07 {
            // 큰 영역: 네 모서리에 선이 있는 진짜 상자만 남긴다
            let (corner, _, _) = box_corners(mask, w, h, c.x, c.y, c.w, c.h);
            if corner < 0.45 {
                dbg_drop_blank += 1;
                return false;
            }
        }
        // 너무 길쭉한 조각(세로 배관·덕트 한 토막)은 부품이 아니다
        let asp = c.w as f32 / c.h.max(1) as f32;
        if asp < 0.28 || asp > 14.0 {
            dbg_drop_asp += 1;
            return false;
        }
        if (c.w * c.h) as f32 / (w * h) as f32 > 0.012 || c.w > 60 || c.h > 60 {
            // 설비는 조금 크다 — 아래 글자 검사에서 살아남는다
        } else if c.w * c.h < 260 {
            dbg_drop_area += 1;
            return false;
        }
        // 글자가 빽빽한 작은 덩어리(부품 이름·설명)는 부품이 아니다
        {
            let mut smalls = 0usize;
            let mut sa = 0usize;
            for cc in comps.iter().skip(1) {
                if cc.minx >= c.x && cc.miny >= c.y && cc.maxx < c.x + c.w && cc.maxy < c.y + c.h && cc.area >= 6 && cc.area < 900 {
                    smalls += 1;
                    sa += cc.area;
                }
            }
            let frac = sa as f32 / (c.w * c.h).max(1) as f32;
            if smalls >= 2 && frac > 0.16 && c.w < w / 3 && c.h < h / 4 {
                if perimeter_coverage(mask, w, h, c.x, c.y, c.w, c.h) < 0.45 {
                    return false;
                }
            }
        }
        true
    });
    if std::env::var("DG_DEBUG").is_ok() {
        eprintln!("filters: text={} aspect={} small={} blank={} kept={}", dbg_drop_text, dbg_drop_asp, dbg_drop_area, dbg_drop_blank, kept.len());
    }
    // 설비의 외곽 상자(공조기·배전반처럼 작은 부품을 품은 장비)는 장비 하나로 묶는다.
    // 도면 테두리(전체의 55% 이상)는 여전히 버린다.
    {
        let mut drop = vec![false; kept.len()];
        for i in 0..kept.len() {
            let a = kept[i].clone();
            let area = (a.w * a.h) as f32 / (w * h).max(1) as f32;
            if !(0.02..=0.30).contains(&area) || a.w > w * 55 / 100 || a.h > h * 55 / 100 {
                continue;
            }
            let aspect = a.w as f32 / a.h as f32;
            if !(0.8..=6.0).contains(&aspect) {
                continue;
            }
            let inside: Vec<usize> = (0..kept.len())
                .filter(|&j| {
                    j != i && {
                        let b = &kept[j];
                        let ia = ((b.w * b.h) as f32) / (a.w * a.h).max(1) as f32;
                        b.x >= a.x && b.y >= a.y && b.x + b.w <= a.x + a.w && b.y + b.h <= a.y + a.h && ia < 0.55
                    }
                })
                .collect();
            if inside.len() >= 2 {
                let per = perimeter_coverage(mask, w, h, a.x, a.y, a.w, a.h);
                if per > 0.62 {
                    for j in inside {
                        drop[j] = true;
                    }
                }
            }
        }
        let nd = drop.iter().filter(|&&d| d).count();
        if std::env::var("DG_DEBUG").is_ok() {
            eprintln!("parent-merge dropped {}", nd);
        }
        let mut k = 0;
        kept.retain(|_| {
            let d = drop[k];
            k += 1;
            !d
        });
    }
    if std::env::var("DG_DEBUG").is_ok() {
        eprintln!("kept={} of allbo", kept.len());
        for c in kept.iter().take(60) {
            let tf = mask_frac(&text_mask, w, c.x, c.y, c.w, c.h);
            let ink = ink_frac(mask, w, h, c.x as i32, c.y as i32, (c.x + c.w) as i32, (c.y + c.h) as i32);
            let mut smalls = 0usize;
            let mut sa = 0usize;
            for cc in comps.iter().skip(1) {
                if cc.minx >= c.x && cc.miny >= c.y && cc.maxx < c.x + c.w && cc.maxy < c.y + c.h && cc.area >= 6 && cc.area < 900 {
                    smalls += 1;
                    sa += cc.area;
                }
            }
            eprintln!(
                "  cand {}x{}@({},{}) {:?} ink={:.2} tf={:.2} small={} sa={:.2}",
                c.w,
                c.h,
                c.x,
                c.y,
                c.kind,
                ink,
                tf,
                smalls,
                sa as f32 / (c.w * c.h).max(1) as f32
            );
        }
    }
    kept.sort_by_key(|c| (c.y / 24, c.x));

    let mut nodes: Vec<Node> = Vec::new();
    for c in kept {
        let (_, _, inner) = box_corners(mask, w, h, c.x, c.y, c.w, c.h);
        let mut kind = c.kind;
        let aspect = c.w as f32 / c.h as f32;
        if kind == ShapeKind::Rect && aspect > 4.0 && c.h < 26 {
            // a bus bar drawn as a filled bar — keep as rect but thin
            kind = ShapeKind::Rect;
        }
        let ink = ink_frac(mask, w, h, c.x as i32, c.y as i32, (c.x + c.w) as i32, (c.y + c.h) as i32);
        // 실제 후보 픽셀 밀도: bbox 안의 잉크가 아니라 검출된 덩어리의 채움
        let fill = (ink * (c.w * c.h) as f32 / (c.w * c.h).max(1) as f32).clamp(0.0, 1.0);
        let col = crate::color::sample_color(img, c.x as f32 + c.w as f32 * 0.5, c.y as f32 + c.h as f32 * 0.5, 3)
            .unwrap_or([60, 66, 78]);
        nodes.push(Node {
            id: nodes.len(),
            base: nodes.len(),
            x: c.x,
            y: c.y,
            w: c.w,
            h: c.h,
            kind,
            hollow: 1.0 - inner,
            ink_ratio: ink,
            fill,
            label: String::new(),
            glyphs: 0,
            text_h: 0,
            degree_in: 0,
            degree_out: 0,
            stroke: col,
            hue: crate::color::hue_bucket(col),
            sat: crate::color::chroma(col),
        });
    }

    // attach text to nodes
    for (ti, t) in texts.iter_mut().enumerate() {
        let _ = ti;
        let cxp = t.x as f32 + t.w as f32 * 0.5;
        let cyp = t.y as f32 + t.h as f32 * 0.5;
        let mut best: Option<(usize, f32)> = None;
        for n in &nodes {
            if n.contains(cxp, cyp, 3.0) {
                let d = (n.cx() - cxp).abs() * 0.1 + (n.cy() - cyp).abs();
                if best.map(|(_, bd)| d < bd).unwrap_or(true) {
                    best = Some((n.id, d));
                }
            }
        }
        if best.is_none() {
            for n in &nodes {
                let dx = (cxp - n.cx()).abs() - n.w as f32 * 0.5;
                let dy = (cyp - n.cy()).abs() - n.h as f32 * 0.5;
                if dx < 40.0 && dy < 14.0 && dx > -2.0 {
                    let d = dx.max(0.0) + dy.max(0.0);
                    if best.map(|(_, bd)| d < bd).unwrap_or(true) {
                        best = Some((n.id, d));
                    }
                }
            }
        }
        if let Some((id, _)) = best {
            t.node = Some(id);
            let n = &mut nodes[id];
            if n.glyphs < t.glyphs {
                n.glyphs = t.glyphs;
                n.text_h = t.h;
            }
        }
    }

    // ── line ink: every stroke of the sheet except free-standing print ──
    // (v1.1.2) 부품 상자를 지우지 않은 채로 남긴다. 선 추적기는 상자·기호·모선
    // 까지 종이에 있는 모든 획을 그대로 따라간다.
    let mut line_mask = vec![0u8; w * h];
    line_mask.copy_from_slice(mask);
    {
        // 글자 한 글자로 판정된 덩어리는 선이 아니다 (선 위에 찍힌 이름표 포함 —
        // 선 추적기는 획만 따라가고 글자는 그리지 않는다. 갭은 2~5px 잇기로 메운다)
        for (i, c) in comps.iter().enumerate().skip(1) {
            if i >= is_glyph.len() || !is_glyph[i] {
                continue;
            }
            for y in c.miny..=c.maxy {
                for x in c.minx..=c.maxx {
                    if labels[y * w + x] as usize == i {
                        line_mask[y * w + x] = 0;
                    }
                }
            }
        }
        let (tl, tc) = ccl(&text_mask, w, h);
        for (i, c) in tc.iter().enumerate().skip(1) {
            let mut on_line = false;
            'scan: for y in c.miny..=c.maxy {
                for x in c.minx..=c.maxx {
                    if tl[y * w + x] as usize == i && long_line[y * w + x] > 0 {
                        on_line = true;
                        break 'scan;
                    }
                }
            }
            if !on_line {
                for y in c.miny..=c.maxy {
                    for x in c.minx..=c.maxx {
                        if tl[y * w + x] as usize == i {
                            line_mask[y * w + x] = 0;
                        }
                    }
                }
            }
        }
    }

    // ── wires: skeleton walk from each node port ──────────────────────
    let mut wire = line_mask.clone();
    for n in nodes.iter() {
        for y in n.y.saturating_sub(1)..(n.y + n.h + 2).min(h) {
            for x in n.x.saturating_sub(1)..(n.x + n.w + 2).min(w) {
                wire[y * w + x] = 0;
            }
        }
    }
    let skel = thin(&wire, w, h);
    let (mut edges, wires_n) = walk_edges(&skel, mask, &mut nodes, w, h);
    // 선 색은 원본 사진에서 잰다 — 컬러 P&ID 의 매체(물/회/공기) 구분
    for e in edges.iter_mut() {
        e.color = crate::color::path_color(img, &e.pts);
    }
    stats.wires = wires_n;
    stats.arrow_ends = edges.iter().filter(|e| e.arrow).count();
    Graph { w, h, scale, hint: None, nodes, edges, texts, stats, line_mask }
}

/* ── skeleton walking: straight through crossings, stop at a node ─────── */

fn skel_at(skel: &[u8], w: usize, h: usize, x: i32, y: i32) -> bool {
    x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h && skel[y as usize * w + x as usize] > 0
}

fn walk_edges(skel: &[u8], mask: &[u8], nodes: &mut Vec<Node>, w: usize, h: usize) -> (Vec<Edge>, usize) {
    use std::cmp::Ordering;
    use std::collections::BinaryHeap;

    #[derive(PartialEq)]
    struct State {
        cost: f32,
        idx: u32,
    }
    impl Eq for State {}
    impl Ord for State {
        fn cmp(&self, other: &Self) -> Ordering {
            other.cost.partial_cmp(&self.cost).unwrap_or(Ordering::Equal)
        }
    }
    impl PartialOrd for State {
        fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
            Some(self.cmp(other))
        }
    }

    // compact skeleton index
    let mut sid = vec![-1i32; w * h];
    let mut coords: Vec<(i32, i32)> = Vec::new();
    for y in 0..h as i32 {
        for x in 0..w as i32 {
            if skel_at(skel, w, h, x, y) {
                sid[y as usize * w + x as usize] = coords.len() as i32;
                coords.push((x, y));
            }
        }
    }
    if coords.is_empty() {
        return (Vec::new(), 0);
    }
    const DIRS: [(i32, i32); 8] = [(1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1), (0, -1), (1, -1)];

    // ports: clusters of skeleton pixels hugging a node box
    struct Port {
        node: usize,
        px: i32,
        py: i32,
        out: (f32, f32),
    }
    let mut ports: Vec<Port> = Vec::new();
    for n in nodes.iter() {
        let pad = 7i32;
        let mut cells: Vec<(i32, i32)> = Vec::new();
        for y in (n.y as i32 - pad).max(0)..((n.y + n.h) as i32 + pad).min(h as i32) {
            for x in (n.x as i32 - pad).max(0)..((n.x + n.w) as i32 + pad).min(w as i32) {
                if !skel_at(skel, w, h, x, y) {
                    continue;
                }
                let ix = x >= n.x as i32 - 1 && x <= (n.x + n.w) as i32 + 1;
                let iy = y >= n.y as i32 - 1 && y <= (n.y + n.h) as i32 + 1;
                if ix && iy {
                    continue;
                }
                cells.push((x, y));
            }
        }
        let mut clusters: Vec<Vec<(i32, i32)>> = Vec::new();
        for c in cells {
            let mut placed = false;
            for cl in clusters.iter_mut() {
                if cl.iter().any(|&(x, y)| (x - c.0).abs() <= 10 && (y - c.1).abs() <= 10) {
                    cl.push(c);
                    placed = true;
                    break;
                }
            }
            if !placed {
                clusters.push(vec![c]);
            }
        }
        for cl in clusters {
            if cl.len() < 3 {
                continue;
            }
            // representative: the skeleton endpoint farthest from the box centre
            let mut best = cl[0];
            let mut bestd = -1.0f32;
            for &(x, y) in &cl {
                let d = ((x as f32 - n.cx()).powi(2) + (y as f32 - n.cy()).powi(2)).sqrt();
                if d > bestd + 2.0 {
                    bestd = d;
                    best = (x, y);
                }
            }
            let d = ((best.0 as f32 - n.cx()).powi(2) + (best.1 as f32 - n.cy()).powi(2)).sqrt().max(1.0);
            ports.push(Port { node: n.id, px: best.0, py: best.1, out: ((best.0 as f32 - n.cx()) / d, (best.1 as f32 - n.cy()) / d) });
        }
    }
    let dbg = std::env::var("DG_DEBUG").is_ok();
    if dbg {
        eprintln!("ports={} nodes={} skelpx={}", ports.len(), nodes.len(), coords.len());
    }

    // Dijkstra with turn cost, from each port
    let nsk = coords.len();
    let mut dist = vec![f32::MAX; nsk * 8];
    let mut prev = vec![u32::MAX; nsk * 8];
    let mut edges: Vec<Edge> = Vec::new();
    let mut walked = 0usize;
    for (pi, port) in ports.iter().enumerate() {
        for d in dist.iter_mut() {
            *d = f32::MAX;
        }
        for p in prev.iter_mut() {
            *p = u32::MAX;
        }
        let start_idx = sid[port.py as usize * w + port.px as usize];
        if start_idx < 0 {
            continue;
        }
        // initial direction bucket closest to the outward normal
        let mut best_dir = 0usize;
        let mut best_dot = -2.0f32;
        for (k, d) in DIRS.iter().enumerate() {
            let l = ((d.0 * d.0 + d.1 * d.1) as f32).sqrt();
            let dot = (d.0 as f32 / l) * port.out.0 + (d.1 as f32 / l) * port.out.1;
            if dot > best_dot {
                best_dot = dot;
                best_dir = k;
            }
        }
        let s0 = start_idx as usize * 8 + best_dir;
        dist[s0] = 0.0;
        let mut heap = BinaryHeap::new();
        heap.push(State { cost: 0.0, idx: s0 as u32 });
        let mut goal: Option<(usize, usize)> = None;
        while let Some(State { cost, idx }) = heap.pop() {
            let idx = idx as usize;
            if cost > dist[idx] + 0.0001 {
                continue;
            }
            if cost > 9000.0 {
                break;
            }
            let pixel = idx / 8;
            let dk = idx % 8;
            if cost > 4.0 {
                for (qi, q) in ports.iter().enumerate() {
                    if qi == pi || q.node == port.node {
                        continue;
                    }
                    let qx = q.px;
                    let qy = q.py;
                    let (px, py) = coords[pixel];
                    if (px - qx).abs() <= 2 && (py - qy).abs() <= 2 {
                        goal = Some((qi, idx));
                        break;
                    }
                }
                if goal.is_some() {
                    break;
                }
            }
            let (px, py) = coords[pixel];
            for (nk, d) in DIRS.iter().enumerate() {
                let nx = px + d.0;
                let ny = py + d.1;
                if nx < 0 || ny < 0 || nx >= w as i32 || ny >= h as i32 {
                    continue;
                }
                let ni = sid[ny as usize * w + nx as usize];
                if ni < 0 {
                    continue;
                }
                let step = if d.0 != 0 && d.1 != 0 { 1.414 } else { 1.0 };
                let a = DIRS[dk];
                let al = ((a.0 * a.0 + a.1 * a.1) as f32).sqrt();
                let bl = ((d.0 * d.0 + d.1 * d.1) as f32).sqrt();
                let dot = (a.0 as f32 * d.0 as f32 + a.1 as f32 * d.1 as f32) / (al * bl);
                let turn = (1.0 - dot).max(0.0) * 2.2;
                let nc = cost + step + turn;
                let nidx = ni as usize * 8 + nk;
                if nc < dist[nidx] {
                    dist[nidx] = nc;
                    prev[nidx] = idx as u32;
                    heap.push(State { cost: nc, idx: nidx as u32 });
                }
            }
        }
        let Some((qi, gidx)) = goal else { continue };
        // rebuild path
        let mut path: Vec<(f32, f32)> = Vec::new();
        let mut cur = gidx;
        while cur != u32::MAX as usize {
            let (x, y) = coords[cur / 8];
            path.push((x as f32, y as f32));
            let p = prev[cur];
            if p == u32::MAX || p as usize == cur {
                break;
            }
            cur = p as usize;
            if path.len() > 6000 {
                break;
            }
        }
        path.reverse();
        let other = ports[qi].node;
        if other == port.node {
            continue;
        }
        let (ax, ay) = (path[0].0, path[0].1);
        let (bx, by) = (*path.last().unwrap());
        let euclid = ((bx - ax).powi(2) + (by - ay).powi(2)).sqrt();
        let plen: f32 = path.windows(2).map(|p| ((p[1].0 - p[0].0).powi(2) + (p[1].1 - p[0].1).powi(2)).sqrt()).sum();
        if plen < 12.0 || plen > euclid * 2.6 + 60.0 {
            continue;
        }
        // 같은 두 부품 사이에도 급수/환수처럼 두 줄이 지나간다: 경로가 다르면 따로 센다
        {
            let mut dup = false;
            for e in edges.iter() {
                let same = (e.a == port.node && e.b == other) || (e.a == other && e.b == port.node);
                if !same {
                    continue;
                }
                let (mx1, my1) = e.pts[e.pts.len() / 2];
                let (mx2, my2) = path[path.len() / 2];
                if ((mx1 - mx2).powi(2) + (my1 - my2).powi(2)).sqrt() < 26.0 {
                    dup = true;
                    break;
                }
            }
            if dup {
                continue;
            }
        }
        let a_arrow = solid_at(mask, w, h, ax, ay, 6) > 0.52;
        let b_arrow = solid_at(mask, w, h, bx, by, 6) > 0.52;
        let (mut from, mut to, arrow, known) = if b_arrow && !a_arrow {
            (port.node, other, true, true)
        } else if a_arrow && !b_arrow {
            (other, port.node, true, true)
        } else {
            let (l, r) = order_lr(nodes, port.node, other);
            (l, r, a_arrow && b_arrow, false)
        };
        if from != port.node {
            // 경로 방향을 from→to 로 맞춘다(애니메이션이 이 방향으로 흐른다)
            path.reverse();
        }
        let pts = waypoints(&path);
        if pts.len() < 2 {
            continue;
        }
        let len2: f32 = pts.windows(2).map(|p| ((p[1].0 - p[0].0).powi(2) + (p[1].1 - p[0].1).powi(2)).sqrt()).sum();
        nodes[from].degree_out += 1;
        nodes[to].degree_in += 1;
        walked += 1;
        edges.push(Edge { a: from, b: to, pts, arrow, dir_known: known, len: len2, color: [80, 86, 98] });
    }
    if dbg {
        eprintln!("edges from walk={} walked={}", edges.len(), walked);
    }
    (edges, walked)
}

fn xy_dir(x: f32, y: f32, tx: f32, ty: f32) -> (f32, f32) {
    let dx = tx - x;
    let dy = ty - y;
    let l = (dx * dx + dy * dy).sqrt().max(1.0);
    (dx / l, dy / l)
}

fn solid_at(mask: &[u8], w: usize, h: usize, x: f32, y: f32, r: i32) -> f32 {
    let mut n = 0u32;
    let mut t = 0u32;
    for dy in -r..=r {
        for dx in -r..=r {
            if dx * dx + dy * dy > r * r {
                continue;
            }
            let xx = x as i32 + dx;
            let yy = y as i32 + dy;
            if xx < 0 || yy < 0 || xx >= w as i32 || yy >= h as i32 {
                continue;
            }
            t += 1;
            if mask[yy as usize * w + xx as usize] > 0 {
                n += 1;
            }
        }
    }
    n as f32 / t.max(1) as f32
}

fn nearest_node(nodes: &[Node], x: f32, y: f32, maxd: f32) -> Option<usize> {
    let mut best: Option<(usize, f32)> = None;
    for n in nodes {
        let dx = (x - n.cx()).abs() - n.w as f32 * 0.5;
        let dy = (y - n.cy()).abs() - n.h as f32 * 0.5;
        let d = dx.max(0.0).hypot(dy.max(0.0)) + fn_neg(dx).max(fn_neg(dy));
        if d <= maxd && best.map(|(_, bd)| d < bd).unwrap_or(true) {
            best = Some((n.id, d));
        }
    }
    best.map(|(i, _)| i)
}

fn fn_neg(v: f32) -> f32 {
    if v < 0.0 {
        -v
    } else {
        0.0
    }
}

fn order_lr(nodes: &[Node], a: usize, b: usize) -> (usize, usize) {
    let na = &nodes[a];
    let nb = &nodes[b];
    if (na.cx(), na.cy()) <= (nb.cx(), nb.cy()) {
        (a, b)
    } else {
        (b, a)
    }
}

fn push_edge(edges: &mut Vec<Edge>, nodes: &mut [Node], from: usize, to: usize, path: &[(usize, usize)], arrow: bool, known: bool) {
    let pts: Vec<(f32, f32)> = waypoints(&path.iter().map(|&(x, y)| (x as f32, y as f32)).collect::<Vec<_>>());
    let len: f32 = pts.windows(2).map(|p| ((p[1].0 - p[0].0).powi(2) + (p[1].1 - p[0].1).powi(2)).sqrt()).sum();
    if len < 10.0 {
        return;
    }
    nodes[from].degree_out += 1;
    nodes[to].degree_in += 1;
    edges.push(Edge { a: from, b: to, pts, arrow, dir_known: known, len, color: [80, 86, 98] });
}

/// 골격 픽셀 경로 → 꺾이는 점만 남긴 웨이포인트.
/// RDP(직선 근사)로 줄이고, 거의 수평/수직인 구간은 정확히 축에 붙인다.
/// 애니메이션 펄스는 이 점들을 따라가므로 90° 꺾임이 그대로 살아난다.
pub fn waypoints(path: &[(f32, f32)]) -> Vec<(f32, f32)> {
    if path.len() < 2 {
        return path.to_vec();
    }
    let mut pts = rdp(path, 2.2);
    // 축 정렬 스냅: 이웃과의 dx/dy 가 작으면 0 으로
    for i in 0..pts.len() {
        let (x, y) = pts[i];
        let prev = if i > 0 { Some(pts[i - 1]) } else { None };
        let next = if i + 1 < pts.len() { Some(pts[i + 1]) } else { None };
        let (mut nx, mut ny) = (x, y);
        if let (Some(p), Some(n)) = (prev, next) {
            if (p.1 - y).abs() < 3.0 && (n.1 - y).abs() < 3.0 {
                ny = (p.1 + n.1) * 0.5;
            }
            if (p.0 - x).abs() < 3.0 && (n.0 - x).abs() < 3.0 {
                nx = (p.0 + n.0) * 0.5;
            }
        }
        pts[i] = (nx, ny);
    }
    // 중복 제거
    let mut out: Vec<(f32, f32)> = Vec::new();
    for p in pts {
        if out.last().map(|&q| (q.0 - p.0).abs() + (q.1 - p.1).abs() < 0.8).unwrap_or(false) {
            continue;
        }
        out.push(p);
    }
    if out.len() < 2 {
        out = path.to_vec();
    }
    out
}

fn rdp(path: &[(f32, f32)], eps: f32) -> Vec<(f32, f32)> {
    if path.len() < 3 {
        return path.to_vec();
    }
    let a = path[0];
    let b = path[path.len() - 1];
    let mut worst = 0.0f32;
    let mut idx = 0usize;
    let dx = b.0 - a.0;
    let dy = b.1 - a.1;
    let denom = (dx * dx + dy * dy).sqrt().max(1e-4);
    for (i, p) in path.iter().enumerate().take(path.len() - 1).skip(1) {
        let d = ((p.0 - a.0) * dy - (p.1 - a.1) * dx).abs() / denom;
        if d > worst {
            worst = d;
            idx = i;
        }
    }
    if worst > eps {
        let mut left = rdp(&path[..=idx], eps);
        let right = rdp(&path[idx..], eps);
        left.pop();
        left.extend(right);
        left
    } else {
        vec![a, b]
    }
}

fn arrowhead(mask: &[u8], w: usize, h: usize, end: (usize, usize), path: &[(usize, usize)], nodes: &[Node]) -> bool {
    for n in nodes {
        if n.contains(end.0 as f32, end.1 as f32, 3.0) {
            return false;
        }
    }
    let base = if end == path[0] { 0 } else { path.len().saturating_sub(1) };
    let back_step: isize = if end == path[0] { 1 } else { -1 };
    let mut back_idx = base;
    let mut walked = 0.0f32;
    loop {
        let nb = back_idx as isize + back_step;
        if nb < 0 || nb as usize >= path.len() {
            break;
        }
        let q = path[nb as usize];
        walked += ((q.0 as f32 - path[back_idx].0 as f32).powi(2) + (q.1 as f32 - path[back_idx].1 as f32).powi(2)).sqrt();
        back_idx = nb as usize;
        if walked > 10.0 {
            break;
        }
    }
    let (tx, ty) = (end.0 as f32, end.1 as f32);
    let (bx, by) = (path[back_idx].0 as f32, path[back_idx].1 as f32);
    let dlen = ((tx - bx).powi(2) + (ty - by).powi(2)).sqrt();
    if dlen < 1.0 {
        return false;
    }
    let (ux, uy) = ((tx - bx) / dlen, (ty - by) / dlen);
    let (nx, ny) = (-uy, ux);
    let mut tip_w = 0u32;
    let mut body_w = 0u32;
    for t in -7..=7i32 {
        for s in -5..=3i32 {
            let px = tx + nx * t as f32 + ux * s as f32;
            let py = ty + ny * t as f32 + uy * s as f32;
            let xi = px as i32;
            let yi = py as i32;
            if xi < 0 || yi < 0 || xi >= w as i32 || yi >= h as i32 {
                continue;
            }
            if mask[yi as usize * w + xi as usize] > 0 {
                tip_w += 1;
            }
        }
    }
    for t in -7..=7i32 {
        for s in -5..=3i32 {
            let px = bx + nx * t as f32 + ux * s as f32;
            let py = by + ny * t as f32 + uy * s as f32;
            let xi = px as i32;
            let yi = py as i32;
            if xi < 0 || yi < 0 || xi >= w as i32 || yi >= h as i32 {
                continue;
            }
            if mask[yi as usize * w + xi as usize] > 0 {
                body_w += 1;
            }
        }
    }
    tip_w > body_w + 12 && tip_w > 40
}

/* ── Zhang-Suen thinning ─────────────────────────────────────────────── */

pub fn thin(src: &[u8], w: usize, h: usize) -> Vec<u8> {
    let mut img: Vec<u8> = src.iter().map(|&v| if v > 127 { 1 } else { 0 }).collect();
    let mut changed = true;
    let mut pass = 0;
    while changed && pass < 30 {
        changed = false;
        pass += 1;
        for step in 0..2 {
            let snapshot = img.clone();
            let mut edit: Vec<usize> = Vec::new();
            for y in 1..h.saturating_sub(1) {
                for x in 1..w.saturating_sub(1) {
                    if snapshot[y * w + x] == 0 {
                        continue;
                    }
                    let p = |dx: isize, dy: isize| -> u8 {
                        snapshot[(y as isize + dy) as usize * w + (x as isize + dx) as usize]
                    };
                    let (p2, p3, p4, p5, p6, p7, p8, p9) = (p(0, -1), p(1, -1), p(1, 0), p(1, 1), p(0, 1), p(-1, 1), p(-1, 0), p(-1, -1));
                    let b = p2 + p3 + p4 + p5 + p6 + p7 + p8 + p9;
                    if !(2..=6).contains(&b) {
                        continue;
                    }
                    let seq = [p2, p3, p4, p5, p6, p7, p8, p9, p2];
                    let mut a = 0;
                    for k in 0..8 {
                        if seq[k] == 0 && seq[k + 1] == 1 {
                            a += 1;
                        }
                    }
                    if a != 1 {
                        continue;
                    }
                    if step == 0 {
                        if p2 * p4 * p6 != 0 || p4 * p6 * p8 != 0 {
                            continue;
                        }
                    } else if p2 * p4 * p8 != 0 || p2 * p6 * p8 != 0 {
                        continue;
                    }
                    edit.push(y * w + x);
                }
            }
            for &i in &edit {
                img[i] = 0;
                changed = true;
            }
        }
    }
    img.iter().map(|&v| v * 255).collect()
}

fn trace_skeleton(skel: &[u8], w: usize, h: usize) -> Vec<Vec<(usize, usize)>> {
    let mut deg = vec![0u8; w * h];
    for y in 1..h.saturating_sub(1) {
        for x in 1..w.saturating_sub(1) {
            if skel[y * w + x] == 0 {
                continue;
            }
            let mut n = 0;
            for dy in -1i32..=1 {
                for dx in -1i32..=1 {
                    if dx == 0 && dy == 0 {
                        continue;
                    }
                    let xx = (x as i32 + dx) as usize;
                    let yy = (y as i32 + dy) as usize;
                    if skel[yy * w + xx] > 0 {
                        n += 1;
                    }
                }
            }
            deg[y * w + x] = n;
        }
    }
    let mut visited = vec![false; w * h];
    let mut paths: Vec<Vec<(usize, usize)>> = Vec::new();
    let neighbors = |idx: usize| -> Vec<usize> {
        let (x, y) = (idx % w, idx / w);
        let mut out = Vec::new();
        for dy in -1i32..=1 {
            for dx in -1i32..=1 {
                if dx == 0 && dy == 0 {
                    continue;
                }
                let xx = x as i32 + dx;
                let yy = y as i32 + dy;
                if xx < 0 || yy < 0 || xx >= w as i32 || yy >= h as i32 {
                    continue;
                }
                let q = yy as usize * w + xx as usize;
                if skel[q] > 0 {
                    out.push(q);
                }
            }
        }
        out
    };
    let mut starts: Vec<usize> = Vec::new();
    for i in 0..w * h {
        if skel[i] > 0 && (deg[i] == 1 || deg[i] >= 3) {
            starts.push(i);
        }
    }
    for s in starts {
        for nb in neighbors(s) {
            if visited[nb] {
                continue;
            }
            let mut path = vec![s];
            let mut prev = s;
            let mut cur = nb;
            visited[cur] = true;
            path.push(cur);
            loop {
                if deg[cur] == 1 || deg[cur] >= 3 {
                    break;
                }
                let mut next = None;
                for q in neighbors(cur) {
                    if q != prev && !visited[q] {
                        next = Some(q);
                        break;
                    }
                }
                match next {
                    Some(q) => {
                        visited[q] = true;
                        path.push(q);
                        prev = cur;
                        cur = q;
                        if path.len() > 20000 {
                            break;
                        }
                    }
                    None => break,
                }
            }
            paths.push(path.into_iter().map(|i| (i % w, i / w)).collect());
        }
    }
    for i in 0..w * h {
        if skel[i] > 0 && !visited[i] {
            let mut path = vec![i];
            visited[i] = true;
            let mut cur = i;
            loop {
                let mut next = None;
                for q in neighbors(cur) {
                    if !visited[q] {
                        next = Some(q);
                        break;
                    }
                }
                match next {
                    Some(q) => {
                        visited[q] = true;
                        path.push(q);
                        cur = q;
                        if path.len() > 20000 {
                            break;
                        }
                    }
                    None => break,
                }
            }
            if path.len() > 4 {
                paths.push(path.into_iter().map(|i| (i % w, i / w)).collect());
            }
        }
    }
    paths
}

/// Human graph edits from the editing screen:
///   del|<baseId> · add|<label>|<catEn>|<x>|<y> · con|<baseA>|<baseB>
pub fn apply_edits(g: &mut Graph, edits: &str) {
    if edits.trim().is_empty() {
        return;
    }
    let mut del: Vec<usize> = Vec::new();
    let mut add: Vec<(String, String, usize, usize)> = Vec::new();
    let mut con: Vec<(usize, usize)> = Vec::new();
    for line in edits.lines() {
        let f: Vec<&str> = line.split('|').collect();
        match f.first().copied() {
            Some("del") if f.len() >= 2 => {
                if let Ok(id) = f[1].parse::<usize>() {
                    del.push(id);
                }
            }
            Some("add") if f.len() >= 5 => {
                let label = f[1].to_string();
                let cat = f[2].to_string();
                let x = f[3].parse().unwrap_or(40);
                let y = f[4].parse().unwrap_or(40);
                add.push((label, cat, x, y));
            }
            Some("domain") if f.len() >= 2 => {
                if let Ok(e) = f[1].parse::<usize>() {
                    if e < 3 {
                        g.hint = Some(e);
                    }
                }
            }
            Some("con") if f.len() >= 3 => {
                if let (Ok(a), Ok(b)) = (f[1].parse::<usize>(), f[2].parse::<usize>()) {
                    con.push((a, b));
                }
            }
            _ => {}
        }
    }
    if !del.is_empty() {
        let mut map: Vec<Option<usize>> = vec![None; g.nodes.len()];
        let mut fresh: Vec<Node> = Vec::new();
        for (old, n) in g.nodes.drain(..).enumerate() {
            if del.contains(&n.base) {
                continue;
            }
            map[old] = Some(fresh.len());
            let mut keep = n;
            keep.id = fresh.len();
            fresh.push(keep);
        }
        g.nodes = fresh;
        let mut edges: Vec<Edge> = Vec::new();
        for e in g.edges.drain(..) {
            if let (Some(a), Some(b)) = (map[e.a], map[e.b]) {
                let mut keep = e;
                keep.a = a;
                keep.b = b;
                edges.push(keep);
            }
        }
        g.edges = edges;
        for n in g.nodes.iter_mut() {
            n.degree_in = 0;
            n.degree_out = 0;
        }
        for e in &g.edges {
            g.nodes[e.a].degree_out += 1;
            g.nodes[e.b].degree_in += 1;
        }
    }
    let mut added = 0usize;
    for (label, cat, x, y) in add {
        let kind = crate::brain::CATS.iter().position(|c| c.name == cat).map(|_| ShapeKind::Rect).unwrap_or(ShapeKind::Rect);
        let id = g.nodes.len();
        g.nodes.push(Node {
            id,
            base: 1000 + added,
            x,
            y,
            w: 128,
            h: 56,
            kind,
            hollow: 1.0,
            ink_ratio: 0.0,
            fill: 0.0,
            label,
            glyphs: 2,
            text_h: 16,
            degree_in: 0,
            degree_out: 0,
            stroke: [40, 46, 58],
            hue: 7,
            sat: 0.0,
        });
        added += 1;
    }
    for (a, b) in con {
        let ia = g.nodes.iter().position(|n| n.base == a);
        let ib = g.nodes.iter().position(|n| n.base == b);
        if let (Some(ia), Some(ib)) = (ia, ib) {
            if ia != ib {
                let (x1, y1) = (g.nodes[ia].x + g.nodes[ia].w, g.nodes[ia].y + g.nodes[ia].h / 2);
                let (x2, y2) = (g.nodes[ib].x, g.nodes[ib].y + g.nodes[ib].h / 2);
                g.nodes[ia].degree_out += 1;
                g.nodes[ib].degree_in += 1;
                g.edges.push(Edge {
                    a: ia,
                    b: ib,
                    pts: vec![(x1 as f32, y1 as f32), (x2 as f32, y2 as f32)],
                    arrow: true,
                    dir_known: true,
                    len: (((x2 - x1).pow(2) + (y2 - y1).pow(2)) as f32).sqrt(),
                    color: [60, 66, 78],
                });
            }
        }
    }
}

/* ── preview overlay ─────────────────────────────────────────────────── */

pub fn overlay_png(cut: &Cutout, graph: &Graph, labels: &[String]) -> Vec<u8> {
    use crate::raster::{Canvas, Rgb};
    let mut c = Canvas::from_image(cut_on_white(cut));
    for t in &graph.texts {
        c.rounded_rect(t.x as f32 - 1.0, t.y as f32 - 1.0, t.w as f32 + 2.0, t.h as f32 + 2.0, 2.0, Some((Rgb::new(255, 226, 120), 0.45)), None);
    }
    for e in &graph.edges {
        let pts: Vec<(f32, f32)> = e.pts.clone();
        c.polyline(&pts, 2.0, Rgb::new(230, 60, 60), 0.9);
        if let Some(&(x, y)) = pts.last() {
            let (px, py) = if pts.len() >= 2 { pts[pts.len() - 2] } else { (x - 1.0, y) };
            c.arrow(x, y, x - px, y - py, 8.0, Rgb::new(230, 60, 60));
        }
    }
    for (i, n) in graph.nodes.iter().enumerate() {
        c.rounded_rect(n.x as f32, n.y as f32, n.w as f32, n.h as f32, 2.0, None, Some((Rgb::new(20, 110, 220), 0.6, 2.0)));
        let lab = labels.get(i).cloned().unwrap_or_default();
        let txt = format!("#{}{}", i + 1, if lab.is_empty() { String::new() } else { format!(" {}", ascii_only(&lab)) });
        let size = (n.h as f32 * 0.18).clamp(8.0, 13.0);
        let ty = (n.y as f32 - size - 3.0).max(2.0);
        let tw = Canvas::measure_text(&txt, size) + 8.0;
        c.fill_rect(n.x as f32, ty - 1.0, tw, size + 3.0, Rgb::new(255, 255, 255), 0.8);
        c.text(&txt, n.x as f32 + 2.0, ty, size, Rgb::new(20, 110, 220), true);
    }
    c.to_png()
}

pub fn cut_on_white(cut: &Cutout) -> crate::png::Image {
    let mut img = crate::png::Image::filled(cut.w, cut.h, [255, 255, 255, 255]);
    for y in 0..cut.h {
        for x in 0..cut.w {
            let a = cut.at(x, y);
            if a > 0 {
                let i = (y * cut.w + x) * 4;
                let c = [cut.rgba[i], cut.rgba[i + 1], cut.rgba[i + 2], 255];
                let k = a as u32;
                img.set(
                    x,
                    y,
                    [
                        ((c[0] as u32 * k + 255 * (255 - k)) / 255) as u8,
                        ((c[1] as u32 * k + 255 * (255 - k)) / 255) as u8,
                        ((c[2] as u32 * k + 255 * (255 - k)) / 255) as u8,
                        255,
                    ],
                );
            }
        }
    }
    img
}

pub fn ascii_only(s: &str) -> String {
    s.chars().map(|c| if c.is_ascii() { c } else { '#' }).collect()
}
