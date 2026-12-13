//! 자동 재작도: 위상(레이어) 배치 + 직교 배선 + 화살표 + 벡터/래스터 출력.
//!
//! 배치와 좌표는 Rust 가 계산하고, 화면·PNG·SVG 는 같은 배치를 쓴다.
//! 한글 라벨은 Rust 가 좌표를 정해 display list(그리기 목록)로 넘기고
//! Android Canvas / SVG <text> 가 그 좌표에 그린다 — 어디서나 또렷하다.

use crate::brain::{Inference, CATS};
use crate::color::MEDIUMS;
use crate::graph::{Graph, ShapeKind};
use crate::loops::{self, Loops};
use crate::raster::{Canvas, Rgb};

#[derive(Clone, Debug)]
pub struct LayoutNode {
    pub node: usize,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub rank: usize,
    pub order: usize,
    pub label: String,
    pub sub: String,
    pub tint: Rgb,
    pub role: &'static str,
}

pub struct Redraw {
    pub w: usize,
    pub h: usize,
    pub display: String,
    pub svg: String,
    pub png: Vec<u8>,
    pub summary: Vec<String>,
    pub layout: Vec<LayoutNode>,
    /// 애니메이션용: (계통 id, 색, 재작도 좌표 폴리라인)
    pub flow: Vec<(usize, [u8; 3], Vec<(f32, f32)>)>,
}

fn role_color(role: &str) -> Rgb {
    match role {
        "Source" => Rgb::new(22, 128, 92),
        "Control" => Rgb::new(196, 92, 24),
        "Transform" => Rgb::new(36, 92, 190),
        "Actuator" => Rgb::new(148, 52, 150),
        "Sink" => Rgb::new(84, 92, 108),
        _ => Rgb::new(84, 92, 108),
    }
}

fn text_w(s: &str, size: f32) -> f32 {
    let mut w = 0.0;
    for ch in s.chars() {
        w += if ch.is_ascii() { size * 0.56 } else { size * 1.02 };
    }
    w
}

pub fn redraw(g: &Graph, inf: &Inference, loops: &Loops) -> Redraw {
    let n = g.nodes.len();
    // ── 1. ranks (stage) and order within rank (barycentre) ───────────
    let mut ranks: Vec<usize> = (0..n).map(|i| inf.nodes.get(i).map(|x| x.stage).unwrap_or(0)).collect();
    let mut max_rank = ranks.iter().cloned().max().unwrap_or(0);
    if max_rank == 0 && n > 1 {
        // no topology: fall back to a simple left→right placement
        for (i, r) in ranks.iter_mut().enumerate() {
            *r = i % 4;
        }
        max_rank = 3;
    }
    let ncols = (max_rank + 1).min(6);
    for r in ranks.iter_mut() {
        *r = (*r).min(ncols - 1);
    }
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&a, &b| ranks[a].cmp(&ranks[b]).then(g.nodes[a].cy().partial_cmp(&g.nodes[b].cy()).unwrap()));
    // barycentre passes
    let mut pos: Vec<f32> = vec![0.0; n];
    for (k, &i) in order.iter().enumerate() {
        pos[i] = k as f32;
    }
    for _ in 0..3 {
        let mut bary = vec![0f32; n];
        for i in 0..n {
            let mut sum = 0.0;
            let mut cnt = 0.0;
            for e in &g.edges {
                let j = if e.a == i {
                    e.b
                } else if e.b == i {
                    e.a
                } else {
                    continue;
                };
                if ranks[j] != ranks[i] {
                    sum += pos[j];
                    cnt += 1.0;
                }
            }
            bary[i] = if cnt > 0.0 { sum / cnt } else { pos[i] };
        }
        order.sort_by(|&a, &b| {
            ranks[a]
                .cmp(&ranks[b])
                .then(bary[a].partial_cmp(&bary[b]).unwrap())
                .then(g.nodes[a].cy().partial_cmp(&g.nodes[b].cy()).unwrap())
        });
        for (k, &i) in order.iter().enumerate() {
            pos[i] = k as f32;
        }
    }

    // ── 2. node boxes sized to their labels ──────────────────────────
    let mut boxes_w: Vec<f32> = vec![0.0; n];
    let mut boxes_h: Vec<f32> = vec![52.0; n];
    let labels: Vec<String> = (0..n)
        .map(|i| inf.nodes.get(i).map(|x| x.label.clone()).unwrap_or_else(|| format!("N{}", i + 1)))
        .collect();
    let subs: Vec<String> = (0..n)
        .map(|i| {
            inf.nodes
                .get(i)
                .map(|x| format!("{} · {}", CATS[x.category].en, x.role_base()))
                .unwrap_or_default()
        })
        .collect();
    for i in 0..n {
        let lw = text_w(&labels[i], 16.5) + 34.0;
        let sw = text_w(&subs[i], 10.5) + 24.0;
        boxes_w[i] = lw.max(sw).clamp(112.0, 250.0);
        boxes_h[i] = if subs[i].is_empty() { 48.0 } else { 56.0 };
        if g.nodes[i].kind == ShapeKind::Diamond {
            boxes_w[i] += 22.0;
            boxes_h[i] += 12.0;
        }
    }
    // ── 3. column / row metrics ──────────────────────────────────────
    let margin = 40.0;
    let gap_x = 96.0;
    let gap_y = 34.0;
    let mut col_w = vec![0f32; ncols];
    for i in 0..n {
        col_w[ranks[i]] = col_w[ranks[i]].max(boxes_w[i]);
    }
    let mut col_x = vec![0f32; ncols];
    let mut acc = margin;
    for c in 0..ncols {
        col_x[c] = acc;
        acc += col_w[c] + gap_x;
    }
    let total_w = acc - gap_x + margin;
    let mut row_y = vec![0f32; n];
    let mut rank_cursor = vec![margin; ncols];
    for c in 0..ncols {
        let mut hmax = 0f32;
        for i in 0..n {
            if ranks[i] == c {
                hmax = boxes_h[i].max(hmax);
            }
        }
        rank_cursor[c] = margin;
        let _ = hmax;
    }
    for &i in &order {
        let c = ranks[i];
        row_y[i] = rank_cursor[c];
        rank_cursor[c] += boxes_h[i] + gap_y;
    }
    let total_h = (rank_cursor.iter().cloned().fold(margin, f32::max)).max(200.0);

    let mut layout: Vec<LayoutNode> = Vec::new();
    for i in 0..n {
        let c = ranks[i];
        let x = col_x[c] + (col_w[c] - boxes_w[i]) * 0.5;
        let inf_n = inf.nodes.get(i);
        layout.push(LayoutNode {
            node: i,
            x,
            y: row_y[i],
            w: boxes_w[i],
            h: boxes_h[i],
            rank: c,
            order: 0,
            label: labels[i].clone(),
            sub: subs[i].clone(),
            tint: role_color(inf_n.map(|x| x.role).unwrap_or("Sink")),
            role: inf_n.map(|x| x.role).unwrap_or("Sink"),
        });
    }
    let (cw, ch) = (total_w.max(760.0).ceil() as usize, (total_h + margin).max(260.0).ceil() as usize);

    // ── 4. edges routed orthogonally ─────────────────────────────────
    let mut dl = DisplayList::new(cw, ch);
    dl.bg(Rgb::new(250, 251, 253));
    // title band
    dl.text(cw as f32 / 2.0, 14.0, 15.0, "b", Rgb::new(70, 78, 94), "자동 재작도 · Rust LLM Diagram Brain");
    dl.text(cw as f32 / 2.0, 30.0, 10.0, "m", Rgb::new(120, 128, 142), &format!("{} · 계통 {}개 · 연결 {}개", crate::brain::EXPERT_NAMES[inf.expert], loops.loops.len(), g.edges.len()));

    let mut back_edges = 0usize;
    let mut flow: Vec<(usize, [u8; 3], Vec<(f32, f32)>)> = Vec::new();
    for (k, e) in g.edges.iter().enumerate() {
        let (a, b) = (&layout[e.a], &layout[e.b]);
        if e.a == e.b {
            continue;
        }
        let li = loops.edge_loop.get(k).copied().unwrap_or(0);
        let loop_ref = loops.loops.get(li);
        let color = loop_ref.map(|l| l.color).unwrap_or(MEDIUMS[loops::UNKNOWN].color);
        let rgb = Rgb::new(color[0], color[1], color[2]);
        let ax = a.x + a.w;
        let ay = a.y + a.h * 0.5;
        let bx = b.x;
        let by = b.y + b.h * 0.5;
        let pts: Vec<(f32, f32)>;
        if b.rank > a.rank {
            let midx = (ax + bx) * 0.5;
            if (ay - by).abs() < 1.0 {
                pts = vec![(ax, ay), (bx, by)];
            } else {
                pts = vec![(ax, ay), (midx, ay), (midx, by), (bx, by)];
            }
            dl.poly(&pts, 1.9, rgb);
            dl.arrow(bx, by, 1.0, 0.0, 8.0, rgb);
        } else {
            let ych = (a.y + a.h).max(b.y + b.h) + 20.0 + (back_edges as f32 * 12.0);
            back_edges += 1;
            pts = vec![
                (a.x + a.w * 0.5, a.y + a.h),
                (a.x + a.w * 0.5, ych),
                (b.x + b.w * 0.5, ych),
                (b.x + b.w * 0.5, b.y + b.h),
            ];
            dl.poly(&pts, 1.7, rgb);
            dl.arrow(b.x + b.w * 0.5, b.y + b.h, 0.0, -1.0, 7.0, rgb);
        }
        // 애니메이션은 노드 밖(테두리)에서 시작해 테두리로 들어가게 자른다
        let mut fp = pts.clone();
        if fp.len() >= 2 {
            fp[0] = (a.x + a.w + 4.0, ay);
            let n = fp.len();
            fp[n - 1] = (b.x - 4.0, by);
        }
        flow.push((li, color, fp));
    }
    // ── 5. node boxes ────────────────────────────────────────────────
    for ln in &layout {
        let kind = g.nodes[ln.node].kind;
        dl.node(ln, kind);
    }
    // ── 6. SVG (same coordinates, real text) ─────────────────────────
    let svg = to_svg(&dl, cw, ch);
    let display = dl.finish();

    // ── 7. raster preview (ASCII category text) ──────────────────────
    let png = rasterize(&layout, g, cw, ch);

    // ── 8. flow report ───────────────────────────────────────────────
    let mut summary = loops::summary(g, inf, loops);
    summary.extend(flow_summary(g, inf));
    Redraw { w: cw, h: ch, display, svg, png, summary, layout, flow }
}

fn flow_summary(g: &Graph, inf: &Inference) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut by_stage: Vec<Vec<usize>> = Vec::new();
    for (i, n) in inf.nodes.iter().enumerate() {
        if by_stage.len() <= n.stage {
            by_stage.resize(n.stage + 1, Vec::new());
        }
        by_stage[n.stage].push(i);
    }
    for (s, idxs) in by_stage.iter().enumerate() {
        let mut parts: Vec<String> = Vec::new();
        for &i in idxs {
            let n = &inf.nodes[i];
            let deg = &g.nodes[i];
            parts.push(format!("{} ({}, {}→{})", n.label, CATS[n.category].en, deg.degree_in, deg.degree_out));
        }
        if !parts.is_empty() {
            out.push(format!("{}-step: {}", s + 1, parts.join("  /  ")));
        }
    }
    let (arrow, total) = (g.edges.iter().filter(|e| e.arrow).count(), g.edges.len());
    out.push(format!("연결 {}개 중 화살표로 방향을 확인한 것 {}개", total, arrow));
    let mut cats: Vec<(usize, usize)> = vec![(0, 0); CATS.len()];
    for n in &inf.nodes {
        cats[n.category].1 += 1;
    }
    let mut cat_list: Vec<(usize, usize)> = cats.into_iter().filter(|c| c.1 > 0).collect();
    cat_list.sort_by(|a, b| b.1.cmp(&a.1));
    let cat_txt: Vec<String> = cat_list.iter().map(|&(c, k)| format!("{} ×{}", CATS[c].ko, k)).collect();
    if !cat_txt.is_empty() {
        out.push(format!("부품 구성: {}", cat_txt.join(", ")));
    }
    out
}

impl crate::brain::NodeInfer {
    pub fn role_base(&self) -> &'static str {
        self.role
    }
}

struct DisplayList {
    w: usize,
    h: usize,
    out: String,
    svg_items: String,
}

impl DisplayList {
    fn new(w: usize, h: usize) -> DisplayList {
        let mut dl = DisplayList { w, h, out: String::new(), svg_items: String::new() };
        dl.out.push_str(&format!("V|{}|{}\n", w, h));
        dl
    }

    fn bg(&mut self, c: Rgb) {
        self.out.push_str(&format!("BG|{}\n", c.hex()));
        self.svg_items.push_str(&format!(
            "<rect x=\"0\" y=\"0\" width=\"{}\" height=\"{}\" fill=\"{}\"/>",
            self.w,
            self.h,
            c.hex()
        ));
    }

    fn line(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, wdt: f32, c: Rgb) {
        self.out.push_str(&format!("L|{:.1}|{:.1}|{:.1}|{:.1}|{:.1}|{}\n", x1, y1, x2, y2, wdt, c.hex()));
        self.svg_items.push_str(&format!(
            "<line x1=\"{:.1}\" y1=\"{:.1}\" x2=\"{:.1}\" y2=\"{:.1}\" stroke=\"{}\" stroke-width=\"{:.1}\" stroke-linecap=\"round\"/>",
            x1, y1, x2, y2, c.hex(), wdt
        ));
    }

    fn poly(&mut self, pts: &[(f32, f32)], wdt: f32, c: Rgb) {
        if pts.len() < 2 {
            return;
        }
        let mut s = String::new();
        for (i, p) in pts.iter().enumerate() {
            s.push_str(&format!("{}{:.1}:{:.1}", if i == 0 { "" } else { ";" }, p.0, p.1));
        }
        self.out.push_str(&format!("P|{}|{:.1}|{}\n", s, wdt, c.hex()));
        let mut d = String::new();
        for (i, p) in pts.iter().enumerate() {
            d.push_str(&format!("{}{:.1},{:.1}", if i == 0 { "M" } else { "L" }, p.0, p.1));
        }
        self.svg_items.push_str(&format!(
            "<path d=\"{}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{:.1}\" stroke-linejoin=\"round\"/>",
            d, c.hex(), wdt
        ));
    }

    fn arrow(&mut self, x: f32, y: f32, dx: f32, dy: f32, size: f32, c: Rgb) {
        let len = (dx * dx + dy * dy).sqrt().max(0.001);
        let (ux, uy) = (dx / len, dy / len);
        let (bx, by) = (x - ux * size, y - uy * size);
        let (nx, ny) = (-uy * size * 0.45, ux * size * 0.45);
        self.out.push_str(&format!(
            "T|{:.1}|{:.1}|{:.1}|{:.1}|{:.1}|{:.1}|{}\n",
            x,
            y,
            bx + nx,
            by + ny,
            bx - nx,
            by - ny,
            c.hex()
        ));
        self.svg_items.push_str(&format!(
            "<polygon points=\"{:.1},{:.1} {:.1},{:.1} {:.1},{:.1}\" fill=\"{}\"/>",
            x,
            y,
            bx + nx,
            by + ny,
            bx - nx,
            by - ny,
            c.hex()
        ));
    }

    fn text(&mut self, x: f32, y: f32, size: f32, align: &str, c: Rgb, s: &str) {
        let s2 = s.replace('|', "/");
        self.out.push_str(&format!("X|{:.1}|{:.1}|{:.1}|{}|{}|{}\n", x, y, size, align, c.hex(), s2));
        let anchor = match align {
            "m" => "middle",
            "e" => "end",
            _ => "start",
        };
        let esc = s2.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
        self.svg_items.push_str(&format!(
            "<text x=\"{:.1}\" y=\"{:.1}\" font-family=\"-apple-system,'Noto Sans KR','Malgun Gothic',sans-serif\" font-size=\"{:.1}\" fill=\"{}\" text-anchor=\"{}\">{}</text>",
            x, y, size, c.hex(), anchor, esc
        ));
    }

    fn node(&mut self, ln: &LayoutNode, kind: ShapeKind) {
        let (x, y, w, h) = (ln.x, ln.y, ln.w, ln.h);
        let tint = ln.tint;
        let fill = mix(tint, Rgb::new(255, 255, 255), 0.90);
        match kind {
            ShapeKind::Circle => {
                let r = (w.min(h)) * 0.5;
                self.out.push_str(&format!(
                    "C|{:.1}|{:.1}|{:.1}|{}|{}|2.0\n",
                    x + w * 0.5,
                    y + h * 0.5,
                    r,
                    hex(fill),
                    tint.hex()
                ));
                self.svg_items.push_str(&format!(
                    "<ellipse cx=\"{:.1}\" cy=\"{:.1}\" rx=\"{:.1}\" ry=\"{:.1}\" fill=\"{}\" stroke=\"{}\" stroke-width=\"2\"/>",
                    x + w * 0.5,
                    y + h * 0.5,
                    w * 0.5,
                    h * 0.5,
                    hex(fill),
                    tint.hex()
                ));
            }
            ShapeKind::Diamond => {
                let pts = [(x + w * 0.5, y), (x + w, y + h * 0.5), (x + w * 0.5, y + h), (x, y + h * 0.5)];
                self.polyfill(&pts, fill, tint);
            }
            ShapeKind::Tank => {
                self.out.push_str(&format!(
                    "R|{:.1}|{:.1}|{:.1}|{:.1}|{:.1}|{}|{}|2.0\n",
                    x,
                    y,
                    w,
                    h,
                    h * 0.42,
                    hex(fill),
                    tint.hex()
                ));
                self.svg_items.push_str(&format!(
                    "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" rx=\"{:.1}\" fill=\"{}\" stroke=\"{}\" stroke-width=\"2\"/>",
                    x, y, w, h, h * 0.42, hex(fill), tint.hex()
                ));
            }
            _ => {
                let r = if kind == ShapeKind::Rounded { 10.0 } else { 4.0 };
                self.out.push_str(&format!(
                    "R|{:.1}|{:.1}|{:.1}|{:.1}|{:.1}|{}|{}|2.0\n",
                    x,
                    y,
                    w,
                    h,
                    r,
                    hex(fill),
                    tint.hex()
                ));
                self.svg_items.push_str(&format!(
                    "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" rx=\"{:.1}\" fill=\"{}\" stroke=\"{}\" stroke-width=\"2\"/>",
                    x, y, w, h, r, hex(fill), tint.hex()
                ));
            }
        }
        // role stripe (only on box-like shapes; a stripe outside a circle looks broken)
        if !matches!(kind, ShapeKind::Circle | ShapeKind::Diamond) {
            self.out.push_str(&format!("R|{:.1}|{:.1}|3.0|{:.1}|1.5|{}|{}|0\n", x, y + 2.0, h - 4.0, tint.hex(), tint.hex()));
        }
        let ty = if ln.sub.is_empty() { y + h * 0.5 + 5.5 } else { y + h * 0.5 - 1.0 };
        self.text(x + w * 0.5, ty, 16.0, "m", Rgb::new(30, 36, 48), &ln.label);
        if !ln.sub.is_empty() {
            self.text(x + w * 0.5, y + h * 0.5 + 14.0, 10.0, "m", Rgb::new(110, 118, 134), &ln.sub);
        }
    }

    fn polyfill(&mut self, pts: &[(f32, f32)], fill: Rgb, stroke: Rgb) {
        let mut s = String::new();
        for (i, p) in pts.iter().enumerate() {
            s.push_str(&format!("{}{:.1}:{:.1}", if i == 0 { "" } else { ";" }, p.0, p.1));
        }
        self.out.push_str(&format!("F|{}|{}|{}|1.6\n", s, hex(fill), stroke.hex()));
        let mut sp = String::new();
        for p in pts {
            sp.push_str(&format!("{:.1},{:.1} ", p.0, p.1));
        }
        self.svg_items.push_str(&format!(
            "<polygon points=\"{}\" fill=\"{}\" stroke=\"{}\" stroke-width=\"1.6\"/>",
            sp.trim(),
            hex(fill),
            stroke.hex()
        ));
    }

    fn finish(self) -> String {
        self.out
    }
}

fn hex(c: Rgb) -> String {
    format!("{:02x}{:02x}{:02x}", c.r, c.g, c.b)
}

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    Rgb::new(
        (a.r as f32 * (1.0 - t) + b.r as f32 * t) as u8,
        (a.g as f32 * (1.0 - t) + b.g as f32 * t) as u8,
        (a.b as f32 * (1.0 - t) + b.b as f32 * t) as u8,
    )
}

fn to_svg(dl: &DisplayList, w: usize, h: usize) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}\" height=\"{}\" viewBox=\"0 0 {} {}\">\n<title>Rust LLM Diagram Brain — 자동 재작도</title>\n{}\n</svg>\n",
        w, h, w, h, dl.svg_items
    )
}

fn rasterize(layout: &[LayoutNode], g: &Graph, w: usize, h: usize) -> Vec<u8> {
    let mut c = Canvas::new(w, h, Rgb::new(250, 251, 253));
    c.text("AUTO REDRAW - RUST LLM DIAGRAM BRAIN", 20.0, 14.0, 12.0, Rgb::new(70, 78, 94), false);
    for e in &g.edges {
        let a = &layout[e.a];
        let b = &layout[e.b];
        let (ax, ay) = (a.x + a.w, a.y + a.h * 0.5);
        let (bx, by) = (b.x, b.y + b.h * 0.5);
        if b.rank > a.rank {
            let midx = (ax + bx) * 0.5;
            c.polyline(&[(ax, ay), (midx, ay), (midx, by), (bx, by)], 1.6, Rgb::new(96, 106, 124), 1.0);
            c.arrow(bx, by, 1.0, 0.0, 8.0, Rgb::new(96, 106, 124));
        } else {
            c.polyline(&[(a.x + a.w * 0.5, a.y + a.h), (a.x + a.w * 0.5, a.y + a.h + 18.0), (b.x + b.w * 0.5, b.y + b.h + 18.0), (b.x + b.w * 0.5, b.y + b.h)], 1.4, Rgb::new(150, 120, 90), 1.0);
        }
    }
    for ln in layout {
        let fill = mix(ln.tint, Rgb::new(255, 255, 255), 0.9);
        match g.nodes[ln.node].kind {
            ShapeKind::Circle => {
                c.circle(ln.x + ln.w * 0.5, ln.y + ln.h * 0.5, ln.w.min(ln.h) * 0.5, Some(fill), Some((ln.tint, 2.0)));
            }
            _ => {
                c.rounded_rect(ln.x, ln.y, ln.w, ln.h, 6.0, Some((fill, 1.0)), Some((ln.tint, 2.0, 1.0)));
            }
        }
        let txt = crate::graph::ascii_only(&CATS[0].en);
        let _ = txt;
        let ascii = ascii_label(&ln.label);
        c.text(&ascii, ln.x + 10.0, ln.y + ln.h * 0.5 - 6.0, 11.0, Rgb::new(30, 36, 48), true);
        if !ln.sub.is_empty() {
            let sub = crate::graph::ascii_only(&ln.sub);
            c.text(&sub, ln.x + 10.0, ln.y + ln.h * 0.5 + 8.0, 7.5, Rgb::new(110, 118, 134), false);
        }
    }
    c.to_png()
}

fn ascii_label(s: &str) -> String {
    // Keep the raster honest without a Hangul font: show the ASCII part if any
    let a: String = s.chars().filter(|c| c.is_ascii()).collect();
    if a.trim().is_empty() {
        format!("N-{}", s.chars().count())
    } else {
        a
    }
}
