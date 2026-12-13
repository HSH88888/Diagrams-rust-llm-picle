//! Line-first exact tracing with a self-checking overlay loop (v1.1.2).
//!
//! v1.1.1 은 검출한 부품 상자를 잇는 선만 남겨서, 종이에 그어진 대부분의 선
//! (모선·변압기 리드·접지·개방된 전선·대각 스위치)이 사라졌다. 여기서는 상자와
//! 무관하게 **종이의 모든 획**을 먼저 따라간다.
//!
//!   1. 선 잉크(글자 제외) → 1px 골격 → 교차점·꺾임에서 나눈 폴리라인
//!   2. 다시 그려(래스터화) 원본 잉크와 겹쳐 **선 재현율·정밀도·일치율**을 잰다
//!   3. 일치율이 99% 미만이면 **빠진 잉크(residual)** 만 골라 더 느슨한 조건으로
//!      다시 따라가 붙인다 (최대 4차). 갭 2~5px 잇기, 짧은 획·가는 획·대각선 회수.

use crate::color;
use crate::cutout::Cutout;
use crate::graph::{self, Graph};
use crate::png::Image;

/// 다시 그린 선이 잉크에서 떨어진 허용 거리(px, 확대 공간)
pub const TOL_RECALL: f32 = 2.0;
/// 그린 선이 잉크 위에 있다고 볼 허용 거리(px)
pub const TOL_PRECISION: f32 = 2.5;
/// 자가검증 목표 — 이 아래면 한 번 더 따라간다
pub const TARGET_MATCH: f32 = 99.0;
pub const MAX_PASSES: usize = 4;

#[derive(Clone, Debug)]
pub struct TracedLine {
    /// 확대 공간 좌표의 폴리라인 (밖으로 낼 때 scale 로 나눈다)
    pub pts: Vec<(f32, f32)>,
    /// 이 선의 실제 획 두께(px) — 다시 그릴 때 같은 굵기로 그린다
    pub width: f32,
    pub color: [u8; 3],
    pub len: f32,
    /// 몇 차에서 찾았는가 (1 = 첫 추적)
    pub pass: u8,
    /// 양 끝에 닿은 부품 id (없으면 -1)
    pub a: i32,
    pub b: i32,
    /// 참이면 폴리곤 내부를 채운다 (꽉 찬 기호·버튼 같은 면)
    pub fill: bool,
}

#[derive(Clone, Debug)]
pub struct LineTrace {
    pub lines: Vec<TracedLine>,
    /// 글자를 뺀 선 잉크 픽셀 수
    pub ink_px: usize,
    /// 다시 그린 선이 덮은 픽셀 수
    pub drawn_px: usize,
    /// 겹침이 남은 픽셀 수 (마지막 측정)
    pub residual_px: usize,
    pub recall: f32,
    pub precision: f32,
    pub match_pct: f32,
    pub passes: usize,
    /// 차수마다의 재현율 (검증 기록)
    pub pass_recall: Vec<f32>,
}

impl Default for LineTrace {
    fn default() -> Self {
        LineTrace {
            lines: Vec::new(),
            ink_px: 0,
            drawn_px: 0,
            residual_px: 0,
            recall: 0.0,
            precision: 0.0,
            match_pct: 0.0,
            passes: 0,
            pass_recall: Vec::new(),
        }
    }
}

struct Blob {
    x0: usize,
    y0: usize,
    x1: usize,
    y1: usize,
    area: usize,
    seed: usize,
}

impl Blob {
    fn w(&self) -> usize {
        self.x1 - self.x0 + 1
    }
    fn h(&self) -> usize {
        self.y1 - self.y0 + 1
    }
    /// 꽉 찬 면(기호·버튼)인가 — 선이 아니라 채워서 그려야 하는 덩어리
    fn solid(&self) -> bool {
        let (bw, bh) = (self.w(), self.h());
        if bw < 5 || bh < 5 || bw > 160 || bh > 160 || self.area < 60 || self.area > 6000 {
            return false;
        }
        self.area as f32 / (bw * bh) as f32 >= 0.55
    }
}

/// 추적 설정 — 1차의 최소 길이를 시험에서 크게 주면 "빠진 선"을 만들어
/// 자가검증 루프가 그것을 되살리는지 확인할 수 있다.
#[derive(Clone, Copy, Debug)]
pub struct TraceOpts {
    pub first_min_len: f32,
}

impl Default for TraceOpts {
    fn default() -> Self {
        TraceOpts { first_min_len: 5.0 }
    }
}

/// 종이의 모든 선을 따라가고, 스스로 겹쳐 보며 빠진 선을 다시 따라간다.
pub fn trace(cut: &Cutout, img: &Image, g: &Graph) -> LineTrace {
    trace_opts(cut, img, g, TraceOpts::default())
}

pub fn trace_opts(cut: &Cutout, img: &Image, g: &Graph, opts: TraceOpts) -> LineTrace {
    let w = cut.w;
    let h = cut.h;
    let ink = &g.line_mask;
    let ink_px = ink.iter().filter(|&&v| v > 0).count();
    let mut out = LineTrace::default();
    if ink_px == 0 || w < 8 || h < 8 {
        return out;
    }
    out.ink_px = ink_px;

    // ── 1차: 골격 → 폴리라인 ─────────────────────────────────────────
    let sw = median_stroke(ink, w, h);
    let skel = graph::thin(ink, w, h);
    let mut lines: Vec<TracedLine> = Vec::new();
    for p in skel_paths(&skel, w, h, opts.first_min_len) {
        if let Some(l) = make_line(&p, ink, w, h, img, 1) {
            lines.push(l);
        }
    }
    bridge_gaps(ink, w, h, &mut lines, 4.0);
    let mut drawn = rasterize(&lines, w, h);
    let (mut rec, mut pre, mut m) = measure(ink, &drawn, w, h);
    out.pass_recall.push(rec);

    // ── 2~4차: 빠진 선만 다시 따라가 붙인다 ──────────────────────────
    let mut pass = 1usize;
    while pass < MAX_PASSES && m < TARGET_MATCH {
        let dist = chamfer(&drawn, w, h);
        let mut residual = vec![0u8; w * h];
        let mut residual_px = 0usize;
        for i in 0..w * h {
            if ink[i] > 0 && dist[i] > TOL_RECALL {
                residual[i] = 255;
                residual_px += 1;
            }
        }
        out.residual_px = residual_px;
        if residual_px == 0 {
            break;
        }
        let min_area = match pass {
            1 => 40,
            2 => 14,
            _ => 6,
        };
        let blobs = blobs_of(&residual, w, h, min_area);
        if std::env::var("DG_DEBUG").is_ok() {
            eprintln!("trace pass {} residual={} blobs={} (min_area {})", pass, residual_px, blobs.len(), min_area);
        }
        if blobs.is_empty() {
            break;
        }
        let min_len = match pass {
            1 => 6.0,
            2 => 4.0,
            _ => 3.0,
        };
        let grow = (pass as i32).min(2);
        let before = lines.len();
        for b in blobs {
            if b.solid() {
                if let Some(l) = solid_line(&b, &residual, w, h, img, (pass + 1) as u8) {
                    lines.push(l);
                }
                continue;
            }
            let (local, lw, lh, ox, oy) = crop(ink, w, h, &b, grow + 2);
            if lw < 4 || lh < 4 {
                continue;
            }
            let bridged = if grow > 0 { dilate(&local, lw, lh, grow) } else { local };
            let lsk = graph::thin(&bridged, lw, lh);
            for mut p in skel_paths(&lsk, lw, lh, min_len) {
                for q in p.iter_mut() {
                    q.0 += ox as f32;
                    q.1 += oy as f32;
                }
                // 이미 그린 선 곁의 테두리(두께를 살짝 못 미더라 난 잔여)는 새 선이 아니다
                let mut fringe = 0usize;
                for q in &p {
                    if sample_dist(&dist, w, h, q.0, q.1) <= TOL_RECALL {
                        fringe += 1;
                    }
                }
                if p.len() > 3 && fringe * 6 >= p.len() * 5 && poly_len(&p) < 12.0 {
                    continue;
                }
                if let Some(l) = make_line(&p, ink, w, h, img, (pass + 1) as u8) {
                    lines.push(l);
                }
            }
        }
        if std::env::var("DG_DEBUG").is_ok() {
            eprintln!("  pass {} added {} lines", pass, lines.len() - before);
        }
        {
            let dink = chamfer(ink, w, h);
            lines.retain(|l| on_ink_share(l, &dink, w, h) >= 0.5);
        }
        if lines.len() <= before {
            // 더 따라갈 것이 없다 — 남은 잉크는 점·얼룩이라 선으로 그리지 않는다
            out.residual_px = residual_px;
            break;
        }
        // 새로 따라간 선만 한 번 잇는다 — 같은 선을 여러 차수에 걸쳐 이으면
        // 획을 벗어나 허공을 가로지르는 선이 생긴다.
        let fresh: Vec<usize> = (before.min(lines.len())..lines.len()).collect();
        bridge_fresh(ink, w, h, &mut lines, &fresh, 5.0);
        for l in lines.iter_mut() {
            l.width = line_width(&l.pts, ink, w, h).max(1.0);
        }
        drawn = rasterize(&lines, w, h);
        let (r2, p2, m2) = measure(ink, &drawn, w, h);
        out.pass_recall.push(r2);
        let improved = m2 > m + 0.001 || r2 > rec + 0.001;
        rec = r2;
        pre = p2;
        m = m2;
        pass += 1;
        if !improved {
            break;
        }
    }
    let _ = sw;

    // 마지막 상태의 빠진 잉크 (보고용)
    {
        let d = chamfer(&drawn, w, h);
        out.residual_px = (0..w * h).filter(|&i| ink[i] > 0 && d[i] > TOL_RECALL).count();
    }
    out.drawn_px = drawn.iter().filter(|&&v| v > 0).count();
    out.recall = rec;
    out.precision = pre;
    out.match_pct = ((m * 1000.0).round() / 10.0).clamp(0.0, 100.0);
    out.passes = pass;
    out.lines = lines;
    attach_nodes(&mut out.lines, g);
    out
}

/* ── 잉크 → 폴리라인 ────────────────────────────────────────────────── */

const DIRS: [(i32, i32); 8] = [(1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1), (0, -1), (1, -1)];

/// 골격 픽셀을 교차점(차수≥3)과 끝점(차수=1)에서 나눠 폴리라인으로 만든다.
fn skel_paths(skel: &[u8], w: usize, h: usize, min_len: f32) -> Vec<Vec<(f32, f32)>> {
    if w < 3 || h < 3 {
        return Vec::new();
    }
    let n = w * h;
    let mut deg = vec![0u8; n];
    for y in 1..h - 1 {
        for x in 1..w - 1 {
            let i = y * w + x;
            if skel[i] == 0 {
                continue;
            }
            let mut c = 0u8;
            for (dx, dy) in DIRS {
                let xx = (x as i32 + dx) as usize;
                let yy = (y as i32 + dy) as usize;
                if skel[yy * w + xx] > 0 {
                    c += 1;
                }
            }
            deg[i] = c;
        }
    }
    let is_node = |i: usize| skel[i] > 0 && (deg[i] == 1 || deg[i] >= 3);
    // 걸어간 방향을 픽셀마다 8비트로 표시 (왕복 중복 방지)
    let mut used = vec![0u8; n];
    let mut seen = vec![false; n];
    let mut paths: Vec<Vec<(f32, f32)>> = Vec::new();

    let mut walks: Vec<usize> = (0..n).filter(|&i| is_node(i)).collect();
    if walks.is_empty() {
        walks = (0..n).filter(|&i| skel[i] > 0).take(1).collect();
    }
    for &start in &walks {
        if skel[start] == 0 {
            continue;
        }
        let (sx, sy) = ((start % w) as i32, (start / w) as i32);
        for (k, (dx, dy)) in DIRS.iter().enumerate() {
            if used[start] & (1 << k) != 0 {
                continue;
            }
            let nx = sx + dx;
            let ny = sy + dy;
            if nx < 0 || ny < 0 || nx >= w as i32 || ny >= h as i32 {
                continue;
            }
            let nb = ny as usize * w + nx as usize;
            if skel[nb] == 0 {
                continue;
            }
            let rk = (k + 4) % 8;
            used[start] |= 1 << k;
            used[nb] |= 1 << rk;
            seen[start] = true;
            seen[nb] = true;
            let mut path: Vec<(f32, f32)> = vec![(sx as f32, sy as f32), (nx as f32, ny as f32)];
            let mut prev = start;
            let mut cur = nb;
            let mut guard = 0usize;
            loop {
                guard += 1;
                if guard > 40_000 {
                    break;
                }
                if cur != start && is_node(cur) {
                    break;
                }
                let (cx, cy) = ((cur % w) as i32, (cur / w) as i32);
                let mut next: Option<(usize, usize)> = None;
                for (kk, (ddx, ddy)) in DIRS.iter().enumerate() {
                    if used[cur] & (1 << kk) != 0 {
                        continue;
                    }
                    let xx = cx + ddx;
                    let yy = cy + ddy;
                    if xx < 0 || yy < 0 || xx >= w as i32 || yy >= h as i32 {
                        continue;
                    }
                    let q = yy as usize * w + xx as usize;
                    if q == prev || skel[q] == 0 {
                        continue;
                    }
                    next = Some((q, kk));
                    break;
                }
                match next {
                    Some((q, kk)) => {
                        let rkk = (kk + 4) % 8;
                        used[cur] |= 1 << kk;
                        used[q] |= 1 << rkk;
                        seen[q] = true;
                        path.push(((q % w) as f32, (q / w) as f32));
                        prev = cur;
                        cur = q;
                    }
                    None => break,
                }
            }
            push_path(&mut paths, &path, min_len);
        }
    }
    // 고리(차수 2 만 있는 닫힌 선)도 빠뜨리지 않는다
    for i in 0..n {
        if skel[i] == 0 || seen[i] {
            continue;
        }
        let mut path: Vec<(f32, f32)> = vec![((i % w) as f32, (i / w) as f32)];
        let mut cur = i;
        let mut prev = usize::MAX;
        seen[cur] = true;
        let mut guard = 0usize;
        loop {
            guard += 1;
            if guard > 40_000 {
                break;
            }
            let (cx, cy) = ((cur % w) as i32, (cur / w) as i32);
            let mut next = None;
            for (dx, dy) in DIRS {
                let xx = cx + dx;
                let yy = cy + dy;
                if xx < 0 || yy < 0 || xx >= w as i32 || yy >= h as i32 {
                    continue;
                }
                let q = yy as usize * w + xx as usize;
                if q == prev || skel[q] == 0 || seen[q] {
                    continue;
                }
                next = Some(q);
                break;
            }
            match next {
                Some(q) if q != i => {
                    seen[q] = true;
                    path.push(((q % w) as f32, (q / w) as f32));
                    prev = cur;
                    cur = q;
                }
                _ => break,
            }
        }
        push_path(&mut paths, &path, min_len);
    }
    paths
}

fn push_path(paths: &mut Vec<Vec<(f32, f32)>>, raw: &[(f32, f32)], min_len: f32) {
    if raw.len() < 2 {
        return;
    }
    let mut pts = simplify(raw, 1.3);
    if pts.len() < 2 {
        pts = raw.to_vec();
    }
    let len = poly_len(&pts);
    if len < min_len {
        return;
    }
    paths.push(pts);
}

fn poly_len(pts: &[(f32, f32)]) -> f32 {
    pts.windows(2)
        .map(|p| ((p[1].0 - p[0].0).powi(2) + (p[1].1 - p[0].1).powi(2)).sqrt())
        .sum()
}

/// RDP 직선 근사 — 꺾임만 남긴다
fn simplify(path: &[(f32, f32)], eps: f32) -> Vec<(f32, f32)> {
    if path.len() < 3 {
        return path.to_vec();
    }
    let a = path[0];
    let b = path[path.len() - 1];
    let dx = b.0 - a.0;
    let dy = b.1 - a.1;
    let denom = (dx * dx + dy * dy).sqrt().max(1e-4);
    let mut worst = 0.0f32;
    let mut idx = 0usize;
    for (i, p) in path.iter().enumerate().take(path.len() - 1).skip(1) {
        let d = ((p.0 - a.0) * dy - (p.1 - a.1) * dx).abs() / denom;
        if d > worst {
            worst = d;
            idx = i;
        }
    }
    if worst > eps {
        let mut left = simplify(&path[..=idx], eps);
        let right = simplify(&path[idx..], eps);
        left.pop();
        left.extend(right);
        left
    } else {
        vec![a, b]
    }
}

fn make_line(p: &[(f32, f32)], ink: &[u8], w: usize, h: usize, img: &Image, pass: u8) -> Option<TracedLine> {
    if p.len() < 2 {
        return None;
    }
    let len = poly_len(p);
    if len < 3.0 {
        return None;
    }
    let width = line_width(p, ink, w, h).max(1.0).min(27.0);
    let color = color::path_color(img, p);
    Some(TracedLine {
        pts: p.to_vec(),
        width,
        color,
        len,
        pass,
        a: -1,
        b: -1,
        fill: false,
    })
}

/// 선을 따라가며 수직으로 잉크 두께를 재서 중간값을 쓴다 (굵은 모선도 같은 굵기로 다시 그린다).
fn line_width(pts: &[(f32, f32)], ink: &[u8], w: usize, h: usize) -> f32 {
    let mut samples: Vec<f32> = Vec::new();
    let mut carry = 0.0f32;
    for win in pts.windows(2) {
        let (x1, y1) = win[0];
        let (x2, y2) = win[1];
        let dx = x2 - x1;
        let dy = y2 - y1;
        let seg = (dx * dx + dy * dy).sqrt();
        if seg < 0.5 {
            continue;
        }
        let (ux, uy) = (dx / seg, dy / seg);
        let (nx, ny) = (-uy, ux);
        let mut t = carry;
        while t < seg {
            let px = x1 + ux * t;
            let py = y1 + uy * t;
            let mut up = 0i32;
            while up < 12 && ink_at(ink, w, h, px + nx * (up + 1) as f32, py + ny * (up + 1) as f32) {
                up += 1;
            }
            let mut dn = 0i32;
            while dn < 12 && ink_at(ink, w, h, px - nx * (dn + 1) as f32, py - ny * (dn + 1) as f32) {
                dn += 1;
            }
            // 양쪽으로 같은 만큼만 센다 — 교차점·모서리에서 한쪽만 길게 이어지는 것을
            // 두께로 착각하면 선이 실제 획보다 굵게 그려진다.
            samples.push((2 * up.min(dn) + 1) as f32);
            t += 5.0;
        }
        carry = (t - seg).max(0.0);
    }
    if samples.is_empty() {
        return 1.0;
    }
    samples.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    // 중간값 대신 낮은 쪽(30%) — 교차점·기호 내부에서 한두 번 크게 잰 값에
    // 휘둘리지 않는다. 굵은 모선은 대부분의 표본이 굵어서 그대로 굵게 나온다.
    samples[(samples.len() * 3) / 10]
}

fn ink_at(ink: &[u8], w: usize, h: usize, x: f32, y: f32) -> bool {
    let xi = x.round() as i32;
    let yi = y.round() as i32;
    xi >= 0 && yi >= 0 && (xi as usize) < w && (yi as usize) < h && ink[yi as usize * w + xi as usize] > 0
}

/// 선 끝에서 진행 방향으로 2~5px 만큼 잉크를 더듬어 끊긴 획을 잇는다.
fn bridge_gaps(ink: &[u8], w: usize, h: usize, lines: &mut [TracedLine], gap: f32) {
    let all: Vec<usize> = (0..lines.len()).collect();
    bridge_fresh(ink, w, h, lines, &all, gap);
}

fn bridge_fresh(ink: &[u8], w: usize, h: usize, lines: &mut [TracedLine], idx: &[usize], gap: f32) {
    for &i in idx {
        let l = &mut lines[i];
        if l.pts.len() < 2 {
            continue;
        }
        for at_end in [true, false] {
            let (tip, from) = if at_end {
                (l.pts[l.pts.len() - 1], l.pts[l.pts.len() - 2])
            } else {
                (l.pts[0], l.pts[1])
            };
            let dx = tip.0 - from.0;
            let dy = tip.1 - from.1;
            let d = (dx * dx + dy * dy).sqrt();
            if d < 0.5 {
                continue;
            }
            let (ux, uy) = (dx / d, dy / d);
            let mut reached: Option<(f32, f32)> = None;
            let mut step = 1.0f32;
            while step <= gap {
                let px = tip.0 + ux * step;
                let py = tip.1 + uy * step;
                if ink_at(ink, w, h, px, py) {
                    reached = Some((px, py));
                } else if reached.is_some() {
                    // 잉크가 끊겼다 — 마지막으로 닿은 점까지만 잇는다
                    break;
                }
                step += 0.5;
            }
            if let Some(p) = reached {
                if at_end {
                    l.pts.push(p);
                } else {
                    l.pts.insert(0, p);
                }
            }
        }
        l.len = poly_len(&l.pts);
    }
}

/* ── 다시 그리기 + 비교 ─────────────────────────────────────────────── */

fn stamp(r: usize) -> Vec<(i32, i32)> {
    let r = r as i32;
    let mut out = Vec::new();
    for dy in -r..=r {
        for dx in -r..=r {
            if dx * dx + dy * dy <= r * r + r {
                out.push((dx, dy));
            }
        }
    }
    out
}

fn rasterize(lines: &[TracedLine], w: usize, h: usize) -> Vec<u8> {
    let mut m = vec![0u8; w * h];
    let mut stamps: Vec<Vec<(i32, i32)>> = Vec::new();
    for r in 0..=13 {
        stamps.push(stamp(r));
    }
    for l in lines {
        if l.fill {
            fill_polygon(&l.pts, &mut m, w, h);
            continue;
        }
        let r = (((l.width - 1.0) * 0.5).round().max(0.0) as usize).min(13);
        let st = &stamps[r];
        for win in l.pts.windows(2) {
            let (x1, y1) = win[0];
            let (x2, y2) = win[1];
            let dx = x2 - x1;
            let dy = y2 - y1;
            let steps = dx.abs().max(dy.abs()).ceil().max(1.0) as i32;
            for s in 0..=steps {
                let t = s as f32 / steps as f32;
                let x = (x1 + dx * t).round() as i32;
                let y = (y1 + dy * t).round() as i32;
                for (ox, oy) in st {
                    let xx = x + ox;
                    let yy = y + oy;
                    if xx >= 0 && yy >= 0 && (xx as usize) < w && (yy as usize) < h {
                        m[yy as usize * w + xx as usize] = 255;
                    }
                }
            }
        }
    }
    m
}

/// 꽉 찬 덩어리 → 볼록껍질 폴리곤 (내부를 채워 그린다)
fn solid_line(b: &Blob, mask: &[u8], w: usize, h: usize, img: &Image, pass: u8) -> Option<TracedLine> {
    // 덩어리 픽셀을 모아 볼록껍질을 만든다
    let n = w * h;
    let mut seen = vec![false; n];
    let mut stack = vec![b.seed];
    seen[b.seed] = true;
    let mut pts: Vec<(f32, f32)> = Vec::new();
    let mut guard = 0usize;
    while let Some(p) = stack.pop() {
        guard += 1;
        if guard > 20_000 {
            return None;
        }
        let (x, y) = (p % w, p / w);
        // 껍질에는 바깥 테두리 픽셀만 넣으면 충분하다
        let edge = x == 0
            || y == 0
            || x + 1 >= w
            || y + 1 >= h
            || mask[p - 1] == 0
            || mask[p + 1] == 0
            || mask[p - w] == 0
            || mask[p + w] == 0;
        if edge {
            pts.push((x as f32, y as f32));
        }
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
                if mask[q] > 0 && !seen[q] {
                    seen[q] = true;
                    stack.push(q);
                }
            }
        }
    }
    if pts.len() < 3 {
        return None;
    }
    let hull = convex_hull(pts);
    if hull.len() < 3 {
        return None;
    }
    let mut closed = hull;
    let first = closed[0];
    closed.push(first);
    let len = poly_len(&closed);
    let cx = (b.x0 + b.x1) as f32 * 0.5;
    let cy = (b.y0 + b.y1) as f32 * 0.5;
    let color = color::sample_color(img, cx, cy, 2).unwrap_or([60, 66, 78]);
    Some(TracedLine {
        pts: closed,
        width: 1.0,
        color,
        len,
        pass,
        a: -1,
        b: -1,
        fill: true,
    })
}

fn convex_hull(mut pts: Vec<(f32, f32)>) -> Vec<(f32, f32)> {
    pts.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal).then(a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal)));
    pts.dedup();
    if pts.len() < 3 {
        return pts;
    }
    let cross = |o: (f32, f32), a: (f32, f32), b: (f32, f32)| -> f32 {
        (a.0 - o.0) * (b.1 - o.1) - (a.1 - o.1) * (b.0 - o.0)
    };
    let mut lower: Vec<(f32, f32)> = Vec::new();
    for p in pts.iter() {
        while lower.len() >= 2 && cross(lower[lower.len() - 2], lower[lower.len() - 1], *p) <= 0.0 {
            lower.pop();
        }
        lower.push(*p);
    }
    let mut upper: Vec<(f32, f32)> = Vec::new();
    for p in pts.iter().rev() {
        while upper.len() >= 2 && cross(upper[upper.len() - 2], upper[upper.len() - 1], *p) <= 0.0 {
            upper.pop();
        }
        upper.push(*p);
    }
    lower.pop();
    upper.pop();
    lower.extend(upper);
    lower
}

fn fill_polygon(pts: &[(f32, f32)], m: &mut [u8], w: usize, h: usize) {
    if pts.len() < 3 {
        return;
    }
    let mut ymin = f32::MAX;
    let mut ymax = f32::MIN;
    for p in pts {
        ymin = ymin.min(p.1);
        ymax = ymax.max(p.1);
    }
    let y0 = (ymin.floor() as i32).max(0);
    let y1 = (ymax.ceil() as i32).min(h as i32 - 1);
    let mut xs: Vec<f32> = Vec::new();
    for y in y0..=y1 {
        let py = y as f32 + 0.5;
        xs.clear();
        for i in 0..pts.len() {
            let a = pts[i];
            let b = pts[(i + 1) % pts.len()];
            if (a.1 <= py && b.1 > py) || (b.1 <= py && a.1 > py) {
                let t = (py - a.1) / (b.1 - a.1);
                xs.push(a.0 + (b.0 - a.0) * t);
            }
        }
        if xs.len() < 2 {
            continue;
        }
        xs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let mut k = 0;
        while k + 1 < xs.len() {
            let xa = (xs[k].ceil() as i32).max(0);
            let xb = (xs[k + 1].floor() as i32).min(w as i32 - 1);
            for x in xa..=xb {
                m[y as usize * w + x as usize] = 255;
            }
            k += 2;
        }
    }
}

/// 두 패스 chamfer 거리 변환 (a=1, 대각=√2)
fn chamfer(mask: &[u8], w: usize, h: usize) -> Vec<f32> {
    let inf = 1e9f32;
    let mut d: Vec<f32> = mask.iter().map(|&v| if v > 0 { 0.0 } else { inf }).collect();
    let a = 1.0f32;
    let b = 1.4142135f32;
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let mut v = d[i];
            if x > 0 {
                v = v.min(d[i - 1] + a);
            }
            if y > 0 {
                v = v.min(d[i - w] + a);
                if x > 0 {
                    v = v.min(d[i - w - 1] + b);
                }
                if x + 1 < w {
                    v = v.min(d[i - w + 1] + b);
                }
            }
            d[i] = v;
        }
    }
    for y in (0..h).rev() {
        for x in (0..w).rev() {
            let i = y * w + x;
            let mut v = d[i];
            if x + 1 < w {
                v = v.min(d[i + 1] + a);
            }
            if y + 1 < h {
                v = v.min(d[i + w] + a);
                if x + 1 < w {
                    v = v.min(d[i + w + 1] + b);
                }
                if x > 0 {
                    v = v.min(d[i + w - 1] + b);
                }
            }
            d[i] = v;
        }
    }
    d
}

/// (재현율, 정밀도, 일치율 F1) — 재현율은 잉크가 그린 선 가까이에 있는 비율,
/// 정밀도는 그린 선이 잉크 위에 있는 비율.
fn measure(ink: &[u8], drawn: &[u8], w: usize, h: usize) -> (f32, f32, f32) {
    let d_drawn = chamfer(drawn, w, h);
    let d_ink = chamfer(ink, w, h);
    let mut ink_n = 0usize;
    let mut ink_hit = 0usize;
    let mut drawn_n = 0usize;
    let mut drawn_hit = 0usize;
    for i in 0..w * h {
        if ink[i] > 0 {
            ink_n += 1;
            if d_drawn[i] <= TOL_RECALL {
                ink_hit += 1;
            }
        }
        if drawn[i] > 0 {
            drawn_n += 1;
            if d_ink[i] <= TOL_PRECISION {
                drawn_hit += 1;
            }
        }
    }
    let rec = if ink_n > 0 { ink_hit as f32 / ink_n as f32 } else { 1.0 };
    let pre = if drawn_n > 0 { drawn_hit as f32 / drawn_n as f32 } else { 0.0 };
    let m = if pre + rec > 0.0 { 2.0 * pre * rec / (pre + rec) } else { 0.0 };
    (rec, pre, m)
}

/// 선의 점들이 잉크 위에 앉아 있는 비율 (허공을 가로지르는 선을 걸러낸다)
fn on_ink_share(l: &TracedLine, dink: &[f32], w: usize, h: usize) -> f32 {
    let mut on = 0usize;
    let mut n = 0usize;
    let mut carry = 0.0f32;
    for win in l.pts.windows(2) {
        let (x1, y1) = win[0];
        let (x2, y2) = win[1];
        let seg = ((x2 - x1).powi(2) + (y2 - y1).powi(2)).sqrt();
        if seg < 0.01 {
            continue;
        }
        let mut t = carry;
        while t <= seg {
            let f = t / seg;
            let x = x1 + (x2 - x1) * f;
            let y = y1 + (y2 - y1) * f;
            n += 1;
            if sample_dist(dink, w, h, x, y) <= TOL_PRECISION {
                on += 1;
            }
            t += 1.0;
        }
        carry = 0.0;
    }
    if n == 0 {
        0.0
    } else {
        on as f32 / n as f32
    }
}

fn sample_dist(d: &[f32], w: usize, h: usize, x: f32, y: f32) -> f32 {
    let xi = x.round() as i32;
    let yi = y.round() as i32;
    if xi < 0 || yi < 0 || xi as usize >= w || yi as usize >= h {
        return 1e9;
    }
    d[yi as usize * w + xi as usize]
}

/* ── 잉크 통계 · 영역 자르기 ────────────────────────────────────────── */

/// 가는 획의 대표 두께 — 가로·세로 짧은 런의 중간값
fn median_stroke(ink: &[u8], w: usize, h: usize) -> usize {
    let mut hist = [0u32; 13];
    for y in 0..h {
        let mut run = 0usize;
        for x in 0..=w {
            let on = x < w && ink[y * w + x] > 0;
            if on {
                run += 1;
            } else if run > 0 {
                if run <= 12 {
                    hist[run] += 1;
                }
                run = 0;
            }
        }
    }
    let mut total: u32 = hist.iter().sum();
    if total == 0 {
        return 1;
    }
    let half = total / 2;
    let mut acc = 0;
    for (len, &c) in hist.iter().enumerate() {
        acc += c;
        if acc >= half {
            return len.max(1);
        }
    }
    let _ = &mut total;
    2
}

fn blobs_of(mask: &[u8], w: usize, h: usize, min_area: usize) -> Vec<Blob> {
    let n = w * h;
    let mut seen = vec![false; n];
    let mut out: Vec<Blob> = Vec::new();
    let mut stack: Vec<usize> = Vec::new();
    for start in 0..n {
        if mask[start] == 0 || seen[start] {
            continue;
        }
        stack.clear();
        stack.push(start);
        seen[start] = true;
        let mut area = 0usize;
        let mut x0 = w;
        let mut y0 = h;
        let mut x1 = 0usize;
        let mut y1 = 0usize;
        let mut overflow = false;
        while let Some(p) = stack.pop() {
            area += 1;
            if area > 600_000 {
                overflow = true;
                break;
            }
            let (x, y) = (p % w, p / w);
            x0 = x0.min(x);
            x1 = x1.max(x);
            y0 = y0.min(y);
            y1 = y1.max(y);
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
                    if mask[q] > 0 && !seen[q] {
                        seen[q] = true;
                        stack.push(q);
                    }
                }
            }
        }
        if overflow || area < min_area {
            continue;
        }
        out.push(Blob { x0, y0, x1, y1, area, seed: start });
    }
    // 큰 덩어리부터 (골격을 그릴 가치가 큰 순서)
    out.sort_by(|a, b| b.area.cmp(&a.area));
    out
}

fn crop(
    ink: &[u8],
    w: usize,
    h: usize,
    b: &Blob,
    pad: i32,
) -> (Vec<u8>, usize, usize, usize, usize) {
    let x0 = (b.x0 as i32 - pad).max(0) as usize;
    let y0 = (b.y0 as i32 - pad).max(0) as usize;
    let x1 = ((b.x1 as i32 + pad) as usize).min(w - 1);
    let y1 = ((b.y1 as i32 + pad) as usize).min(h - 1);
    let lw = x1 - x0 + 1;
    let lh = y1 - y0 + 1;
    let mut local = vec![0u8; lw * lh];
    for y in 0..lh {
        for x in 0..lw {
            local[y * lw + x] = ink[(y + y0) * w + (x + x0)];
        }
    }
    (local, lw, lh, x0, y0)
}

/// 끊긴 획 잇기 — 마스크를 r 만큼 부풀린다 (2r px 갭까지 이어진다)
fn dilate(mask: &[u8], w: usize, h: usize, r: i32) -> Vec<u8> {
    let mut out = vec![0u8; w * h];
    for y in 0..h as i32 {
        for x in 0..w as i32 {
            if mask[y as usize * w + x as usize] == 0 {
                continue;
            }
            for dy in -r..=r {
                for dx in -r..=r {
                    if dx * dx + dy * dy > r * r + r {
                        continue;
                    }
                    let xx = x + dx;
                    let yy = y + dy;
                    if xx >= 0 && yy >= 0 && (xx as usize) < w && (yy as usize) < h {
                        out[yy as usize * w + xx as usize] = 255;
                    }
                }
            }
        }
    }
    out
}

/// 선 끝이 부품 상자에 닿으면 그 부품 id 를 붙인다 (탭하면 무엇을 잇는 선인지 안다)
fn attach_nodes(lines: &mut [TracedLine], g: &Graph) {
    for l in lines.iter_mut() {
        if l.pts.len() < 2 {
            continue;
        }
        for at_end in [true, false] {
            let p = if at_end { l.pts[l.pts.len() - 1] } else { l.pts[0] };
            let mut best: Option<(i32, f32)> = None;
            for n in &g.nodes {
                let dx = (p.0 - n.cx()).abs() - n.w as f32 * 0.5;
                let dy = (p.1 - n.cy()).abs() - n.h as f32 * 0.5;
                let d = dx.max(0.0).hypot(dy.max(0.0));
                if d <= 5.0 && best.map(|(_, bd)| d < bd).unwrap_or(true) {
                    best = Some((n.base as i32, d));
                }
            }
            if let Some((id, _)) = best {
                if at_end {
                    l.b = id;
                } else {
                    l.a = id;
                }
            }
        }
    }
}

/* ── 시험·확인용 그림 ───────────────────────────────────────────────── */

/// 원본 위에 따라간 선을 겹쳐 그린 그림 (선이 종이 선 위에 앉았는지 눈으로 본다)
/// scale 은 엔진이 읽은 확대 배수 — 좌표를 원본 사진 자리로 되돌려 그린다.
pub fn paint_lines(img: &Image, lines: &[TracedLine], scale: f32) -> Image {
    let mut out = Image::new(img.w, img.h);
    out.rgba.copy_from_slice(&img.rgba);
    let inv = 1.0 / scale.max(0.01);
    for l in lines {
        for win in l.pts.windows(2) {
            let (x1, y1) = (win[0].0 * inv, win[0].1 * inv);
            let (x2, y2) = (win[1].0 * inv, win[1].1 * inv);
            let dx = x2 - x1;
            let dy = y2 - y1;
            let steps = dx.abs().max(dy.abs()).ceil().max(1.0) as i32;
            for s in 0..=steps {
                let t = s as f32 / steps as f32;
                let x = (x1 + dx * t).round() as i32;
                let y = (y1 + dy * t).round() as i32;
                for (ox, oy) in [(0i32, 0i32), (0, 1)] {
                    let xx = x + ox;
                    let yy = y + oy;
                    if xx >= 0 && yy >= 0 && (xx as usize) < out.w && (yy as usize) < out.h {
                        out.set(xx as usize, yy as usize, [232, 32, 148, 255]);
                    }
                }
            }
        }
    }
    out
}

/// 겹침 판정 그림 — 따라간 잉크는 연회색, 빠진 잉크는 빨강, 그린 선은 파랑.
pub fn coverage_image(ink: &[u8], drawn: &[u8], w: usize, h: usize) -> Image {
    let d = chamfer(drawn, w, h);
    let mut out = Image::filled(w, h, [255, 255, 255, 255]);
    for i in 0..w * h {
        let (x, y) = (i % w, i / w);
        if ink[i] > 0 {
            if d[i] <= TOL_RECALL {
                out.set(x, y, [206, 210, 218, 255]);
            } else {
                out.set(x, y, [220, 32, 32, 255]);
            }
        }
    }
    let dink = chamfer(ink, w, h);
    for i in 0..w * h {
        if drawn[i] > 0 {
            let (x, y) = (i % w, i / w);
            let c = out.get(x, y);
            if c[0] == 255 && c[1] == 255 {
                if dink[i] <= TOL_PRECISION {
                    out.set(x, y, [120, 160, 235, 255]);
                } else {
                    out.set(x, y, [245, 150, 20, 255]);
                }
            }
        }
    }
    out
}

pub fn redraw_drawn(lines: &[TracedLine], w: usize, h: usize) -> Vec<u8> {
    rasterize(lines, w, h)
}

/* ── 시험 ───────────────────────────────────────────────────────────── */

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cutout;
    use crate::png::Image;

    fn paper(w: usize, h: usize) -> Image {
        Image::filled(w, h, [252, 250, 244, 255])
    }

    fn line(img: &mut Image, x1: i32, y1: i32, x2: i32, y2: i32, thick: i32) {
        let dx = (x2 - x1) as f32;
        let dy = (y2 - y1) as f32;
        let steps = dx.abs().max(dy.abs()).ceil().max(1.0) as i32;
        for s in 0..=steps {
            let t = s as f32 / steps as f32;
            let x = (x1 as f32 + dx * t).round() as i32;
            let y = (y1 as f32 + dy * t).round() as i32;
            for oy in -thick / 2..=thick / 2 {
                for ox in -thick / 2..=thick / 2 {
                    let xx = x + ox;
                    let yy = y + oy;
                    if xx >= 0 && yy >= 0 && (xx as usize) < img.w && (yy as usize) < img.h {
                        img.set(xx as usize, yy as usize, [28, 32, 42, 255]);
                    }
                }
            }
        }
    }

    fn trace_img(img: &Image) -> LineTrace {
        let cut = cutout::cutout(img);
        let g = graph::build(&cut, img, 1);
        trace(&cut, img, &g)
    }

    #[test]
    fn traces_every_stroke_of_a_plain_sheet() {
        let mut img = paper(420, 300);
        line(&mut img, 30, 40, 390, 40, 2);
        line(&mut img, 30, 40, 30, 260, 2);
        line(&mut img, 30, 260, 390, 260, 2);
        line(&mut img, 200, 40, 300, 260, 2); // 대각선
        line(&mut img, 60, 120, 380, 120, 6); // 굵은 모선
        let t = trace_img(&img);
        assert!(t.lines.len() >= 4, "선이 {}개뿐", t.lines.len());
        assert!(t.recall > 0.9, "재현율 {:.3}", t.recall);
        assert!(t.match_pct > 90.0, "일치율 {:.1}%", t.match_pct);
    }

    #[test]
    fn traces_every_dash_of_a_broken_line() {
        // 5px 획 + 4px 틈의 점선 — 끊긴 획도 하나도 빠드리지 않고 따라간다
        let mut img = paper(400, 260);
        let mut x = 30;
        while x < 370 {
            line(&mut img, x, 130, (x + 6).min(370), 130, 1);
            x += 11;
        }
        let t = trace_img(&img);
        assert!(t.lines.len() >= 10, "점선 조각이 {}개뿐", t.lines.len());
        assert!(t.recall > 0.95, "재현율 {:.3}", t.recall);
        assert!(t.match_pct > 95.0, "일치율 {:.1}%", t.match_pct);
    }

    #[test]
    fn self_check_loop_recovers_missed_lines() {
        // 1차에서 250px 이상만 남기면 짧은 선(160px)은 빠진다 — 2차 자가검증이 되살려야 한다
        let mut img = paper(400, 260);
        line(&mut img, 20, 40, 380, 40, 2);
        line(&mut img, 40, 150, 200, 150, 2);
        let cut = cutout::cutout(&img);
        let g = graph::build(&cut, &img, 1);
        let t = trace_opts(&cut, &img, &g, TraceOpts { first_min_len: 250.0 });
        assert!(t.passes >= 2, "자가검증 차수 {}", t.passes);
        let first = t.pass_recall.first().copied().unwrap_or(1.0);
        let last = t.pass_recall.last().copied().unwrap_or(0.0);
        assert!(first < 0.9, "1차에서 빠진 선이 없습니다 {:.3}", first);
        assert!(last > first + 0.05, "차수를 거듭해도 나아지지 않음 {:.3} -> {:.3}", first, last);
        assert!(t.match_pct > 95.0, "일치율 {:.1}%", t.match_pct);
    }

    #[test]
    fn ignores_printed_labels() {
        let mut img = paper(400, 220);
        line(&mut img, 20, 60, 380, 60, 2);
        // 글자처럼 빽빽한 덩어리 — 선으로 따라가면 안 된다
        for gy in 0..12 {
            for gx in 0..10 {
                let x = 120 + gx * 4;
                let y = 150 + gy * 3;
                if (gx + gy) % 3 != 0 {
                    img.set(x, y, [30, 30, 30, 255]);
                }
            }
        }
        let t = trace_img(&img);
        assert!(t.match_pct > 80.0, "일치율 {:.1}%", t.match_pct);
    }
}
