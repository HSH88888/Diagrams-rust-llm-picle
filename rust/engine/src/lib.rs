//! Rust LLM Diagram Brain — engine root.
//!
//! 순수 Rust(std만) 계통도 인식 엔진:
//!   누끼(cutout) → 그래프 추출(graph) → 판단 뇌(brain) → 자동 재작도(redraw)

pub mod brain;
pub mod cutout;
pub mod ffi;
pub mod graph;
pub mod png;
pub mod raster;
pub mod redraw;

use brain::{Brain, Inference, CATS};
use cutout::Cutout;
use graph::Graph;
use png::Image;
use redraw::Redraw;

pub struct Analysis {
    pub cut: Cutout,
    pub graph: Graph,
    pub inf: Inference,
    pub redraw: Redraw,
    pub learn_lines: usize,
    pub ms_cutout: u128,
    pub ms_graph: u128,
    pub ms_brain: u128,
    pub ms_redraw: u128,
}

pub fn analyze(img: &Image, learn_path: &str) -> Analysis {
    analyze_edited(img, learn_path, "")
}

pub fn analyze_edited(img: &Image, learn_path: &str, edits: &str) -> Analysis {
    let t0 = std::time::Instant::now();
    let cut = cutout::cutout(img);
    let ms_cutout = t0.elapsed().as_millis();
    let t1 = std::time::Instant::now();
    let mut g = graph::build(&cut);
    graph::apply_edits(&mut g, edits);
    let ms_graph = t1.elapsed().as_millis();
    let t2 = std::time::Instant::now();
    let mut br = Brain::new(learn_path);
    brain::apply_edge_learning(&mut g, &br.learn);
    let inf = br.infer(&g);
    let learn_lines = br.learn.lines;
    // corrections become new evidence for similar shapes
    for (i, n) in inf.nodes.iter().enumerate() {
        let key = brain::node_key(&g.nodes[i], g.w, g.h);
        if br.learn.cats.contains_key(&key) || br.learn.labels.contains_key(&key) {
            for h in brain::features(&brain::node_feat(&g.nodes[i], g.w, g.h)) {
                let row = br.engram.entry(h).or_insert([0.0; brain::NCAT]);
                row[n.category] += 0.8;
            }
        }
    }
    let ms_brain = t2.elapsed().as_millis();
    let t3 = std::time::Instant::now();
    let rd = redraw::redraw(&g, &inf);
    let ms_redraw = t3.elapsed().as_millis();
    Analysis { cut, graph: g, inf, redraw: rd, learn_lines, ms_cutout, ms_graph, ms_brain, ms_redraw }
}

pub fn json_escape(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 0x20 => o.push(' '),
            c => o.push(c),
        }
    }
    o
}

pub fn analysis_json(a: &Analysis) -> String {
    let mut s = String::with_capacity(8192);
    s.push_str("{\"ok\":true");
    s.push_str(&format!(",\"w\":{},\"h\":{}", a.graph.w, a.graph.h));
    s.push_str(&format!(
        ",\"cutout\":{{\"ink\":{:.4},\"gridCols\":{},\"gridRows\":{},\"specks\":{},\"bridges\":{}}}",
        a.cut.stats.ink_ratio,
        a.cut.stats.grid_cols,
        a.cut.stats.grid_rows,
        a.cut.stats.specks_removed,
        a.cut.stats.bridges
    ));
    s.push_str(&format!(
        ",\"stats\":{{\"components\":{},\"texts\":{},\"boxes\":{},\"circles\":{},\"icons\":{},\"wires\":{},\"arrows\":{}}}",
        a.graph.stats.components,
        a.graph.stats.text_regions,
        a.graph.stats.boxes,
        a.graph.stats.circles,
        a.graph.stats.icons,
        a.graph.stats.wires,
        a.graph.stats.arrow_ends
    ));
    s.push_str(&format!(
        ",\"domain\":\"{}\",\"domainKo\":\"{}\",\"expertConf\":{:.3}",
        brain::EXPERT_SHORT[a.inf.expert],
        brain::EXPERT_NAMES[a.inf.expert],
        a.inf.expert_conf
    ));
    s.push_str(&format!(",\"avgConf\":{:.3}", a.inf.avg_conf));
    s.push_str(",\"nodes\":[");
    for (k, n) in a.inf.nodes.iter().enumerate() {
        let g = &a.graph.nodes[n.node];
        if k > 0 {
            s.push(',');
        }
        s.push_str(&format!(
            "{{\"id\":{},\"x\":{},\"y\":{},\"w\":{},\"h\":{},\"kind\":\"{}\",\"label\":\"{}\",\"cat\":\"{}\",\"catKo\":\"{}\",\"role\":\"{}\",\"stage\":{},\"conf\":{:.3},\"gi\":{},\"go\":{},\"key\":\"{}\"}}",
            g.base,
            g.x,
            g.y,
            g.w,
            g.h,
            g.kind.as_str(),
            json_escape(&n.label),
            CATS[n.category].name,
            CATS[n.category].en,
            n.role,
            n.stage,
            n.conf,
            g.degree_in,
            g.degree_out,
            json_escape(&brain::node_key(g, a.graph.w, a.graph.h))
        ));
    }
    s.push(']');
    s.push_str(",\"edges\":[");
    for (k, e) in a.graph.edges.iter().enumerate() {
        if k > 0 {
            s.push(',');
        }
        s.push_str(&format!("{{\"a\":{},\"b\":{},\"arrow\":{},\"known\":{},\"pts\":[", a.graph.nodes[e.a].base, a.graph.nodes[e.b].base, e.arrow, e.dir_known));
        for (j, p) in e.pts.iter().enumerate() {
            if j > 0 {
                s.push(',');
            }
            s.push_str(&format!("[{:.0},{:.0}]", p.0, p.1));
        }
        s.push_str("]}");
    }
    s.push(']');
    s.push_str(",\"notes\":[");
    for (k, n) in a.inf.notes.iter().enumerate() {
        if k > 0 {
            s.push(',');
        }
        s.push_str(&format!("\"{}\"", json_escape(n)));
    }
    s.push(']');
    s.push_str(",\"summary\":[");
    for (k, n) in a.redraw.summary.iter().enumerate() {
        if k > 0 {
            s.push(',');
        }
        s.push_str(&format!("\"{}\"", json_escape(n)));
    }
    s.push(']');
    s.push_str(&format!(
        ",\"redraw\":{{\"w\":{},\"h\":{},\"display\":\"{}\"}}",
        a.redraw.w,
        a.redraw.h,
        json_escape(&a.redraw.display)
    ));
    s.push_str(&format!(
        ",\"ms\":{{\"cutout\":{},\"graph\":{},\"brain\":{},\"redraw\":{}}}",
        a.ms_cutout, a.ms_graph, a.ms_brain, a.ms_redraw
    ));
    s.push('}');
    s
}

pub fn analysis_svg(a: &Analysis) -> String {
    a.redraw.svg.clone()
}

/* ── sample diagrams (bundled so the user can test immediately) ───────── */

struct DL {
    s: String,
}

impl DL {
    fn new(w: usize, h: usize, title: &str) -> DL {
        let mut s = String::new();
        s.push_str(&format!("V|{}|{}\n", w, h));
        s.push_str("BG|fdfcf8\n");
        // faint grid so the cutout has something to remove, like real paper
        let mut x = 0;
        while x < w {
            s.push_str(&format!("L|{}|0|{}|{}|0.6|dfe6f2\n", x, x, h));
            x += 26;
        }
        let mut y = 0;
        while y < h {
            s.push_str(&format!("L|0|{}|{}|{}|0.6|dfe6f2\n", y, w, y));
            y += 26;
        }
        s.push_str(&format!("X|{}|34|20|m|1b2430|{}\n", w / 2, title));
        s.push_str(&format!("L|40|46|{}|46|2.0|1b2430\n", w - 40));
        DL { s }
    }

    fn box_(&mut self, x: i32, y: i32, w: i32, h: i32, label: &str, sub: &str, color: &str) {
        self.s.push_str(&format!("R|{}|{}|{}|{}|8|ffffff|{}|2\n", x, y, w, h, color));
        self.s.push_str(&format!("R|{}|{}|4|{}|2|{}|{}|0\n", x, y + 3, h - 6, color, color));
        let ty = if sub.is_empty() { y + h / 2 + 6 } else { y + h / 2 - 1 };
        self.s.push_str(&format!("X|{}|{}|17|m|1b2430|{}\n", x + w / 2, ty, label));
        if !sub.is_empty() {
            self.s.push_str(&format!("X|{}|{}|11|m|6a7284|{}\n", x + w / 2, y + h / 2 + 15, sub));
        }
    }

    fn circle_(&mut self, cx: i32, cy: i32, r: i32, label: &str, sub: &str, color: &str) {
        self.s.push_str(&format!("C|{}|{}|{}|ffffff|{}|2\n", cx, cy, r, color));
        self.s.push_str(&format!("X|{}|{}|16|m|1b2430|{}\n", cx, cy + 2, label));
        if !sub.is_empty() {
            self.s.push_str(&format!("X|{}|{}|10|m|6a7284|{}\n", cx, cy + 17, sub));
        }
    }

    fn diamond_(&mut self, cx: i32, cy: i32, w: i32, h: i32, label: &str, color: &str) {
        self.s.push_str(&format!(
            "F|{}:{};{}:{};{}:{};{}:{}|ffffff|{}|2\n",
            cx,
            cy - h / 2,
            cx + w / 2,
            cy,
            cx,
            cy + h / 2,
            cx - w / 2,
            cy,
            color
        ));
        self.s.push_str(&format!("X|{}|{}|14|m|1b2430|{}\n", cx, cy + 5, label));
    }

    fn arrow(&mut self, x1: i32, y1: i32, x2: i32, y2: i32) {
        self.s.push_str(&format!("L|{}|{}|{}|{}|2.2|3c4658\n", x1, y1, x2, y2));
        let dx = (x2 - x1) as f32;
        let dy = (y2 - y1) as f32;
        let l = (dx * dx + dy * dy).sqrt().max(1.0);
        let (ux, uy) = (dx / l, dy / l);
        let (bx, by) = (x2 as f32 - ux * 11.0, y2 as f32 - uy * 11.0);
        let (nx, ny) = (-uy * 5.0, ux * 5.0);
        self.s.push_str(&format!(
            "T|{}|{}|{}|{}|{}|{}|3c4658\n",
            x2,
            y2,
            bx + nx,
            by + ny,
            bx - nx,
            by - ny
        ));
    }

    fn elbow(&mut self, x1: i32, y1: i32, x2: i32, y2: i32) {
        let midx = (x1 + x2) / 2;
        self.s.push_str(&format!("P|{}:{};{}:{};{}:{}|2.2|3c4658\n", x1, y1, midx, y1, midx, y2));
        self.arrow(midx, y2, x2, y2);
    }
}

pub fn sample_display(idx: usize) -> String {
    match idx {
        0 => sample_electrical(),
        1 => sample_piping(),
        _ => sample_logic(),
    }
}

fn sample_electrical() -> String {
    let mut d = DL::new(1080, 660, "전기 수배전 계통도 (샘플)");
    d.box_(60, 300, 160, 66, "수전 인입", "22.9 kV", "16905c");
    d.box_(300, 300, 150, 66, "변압기", "TR-1 22.9/0.38", "245cbe");
    d.box_(500, 300, 140, 66, "주차단기", "ACB-1", "c45c18");
    // busbar drawn as a tall bar
    d.s.push_str("R|700|140|26|380|3|3c4a68|3c4a68|0\n");
    d.s.push_str("X|742|330|15|s|1b2430|모선 (MDP)\n");
    d.box_(830, 120, 190, 66, "전동기 1호", "M-1 45 kW", "943496");
    d.box_(830, 300, 190, 66, "조명 분전반", "LP-1", "545c6c");
    d.box_(830, 470, 190, 66, "비상 발전기", "GEN-1", "16905c");
    d.arrow(220, 333, 300, 333);
    d.arrow(450, 333, 500, 333);
    d.arrow(640, 333, 700, 333);
    d.arrow(726, 153, 830, 153);
    d.arrow(726, 333, 830, 333);
    d.arrow(726, 503, 830, 503);
    d.s.push_str("X|60|620|13|s|6a7284|① 전기 수배전 계통도 · 인입 → 변압 → 차단 → 모선 → 부하\n");
    d.s
}

fn sample_piping() -> String {
    let mut d = DL::new(1080, 660, "설비·배관 P&ID (샘플)");
    d.circle_(110, 330, 62, "저장 탱크", "T-101", "16905c");
    d.circle_(300, 348, 44, "펌프", "P-101", "943496");
    d.box_(420, 300, 180, 88, "열교환기", "E-101", "245cbe");
    d.diamond_(700, 344, 120, 100, "제어밸브", "c45c18");
    d.box_(840, 290, 190, 110, "반응기", "R-101", "16905c");
    d.circle_(510, 470, 26, "계기", "PI-101", "545c6c");
    d.arrow(172, 330, 256, 344);
    d.arrow(344, 348, 420, 348);
    d.arrow(600, 344, 640, 344);
    d.arrow(760, 344, 840, 344);
    d.s.push_str("L|510|444|510|414|1.4|6a7284\n");
    d.s.push_str("X|60|620|13|s|6a7284|② 설비·배관 P&ID · 탱크 → 펌프 → 열교환 → 제어밸브 → 반응기\n");
    d.s
}

fn sample_logic() -> String {
    let mut d = DL::new(1080, 660, "제품·로직 블록도 (샘플)");
    d.box_(50, 300, 150, 70, "입력부", "INPUT", "16905c");
    d.box_(250, 300, 160, 70, "센서 처리", "SENSOR", "245cbe");
    d.box_(470, 200, 170, 74, "제어기", "MCU", "c45c18");
    d.diamond_(710, 235, 150, 104, "판단 분기", "545c6c");
    d.box_(880, 130, 150, 66, "출력부", "OUTPUT", "943496");
    d.box_(880, 300, 150, 66, "표시부", "DISPLAY", "545c6c");
    d.arrow(200, 335, 250, 335);
    d.arrow(410, 330, 470, 280);
    d.arrow(640, 240, 635, 240);
    d.elbow(710, 287, 880, 165);
    d.elbow(710, 287, 880, 333);
    d.s.push_str("X|50|620|13|s|6a7284|③ 제품·로직 블록도 · 입력 → 센서 → 제어기 → 분기 → 출력/표시\n");
    d.s
}

/* ── FFI surface (called from the thin C/JNI shim) ────────────────────── */

pub fn rgba_to_image(rgba: &[u8], w: usize, h: usize) -> Option<Image> {
    if w == 0 || h == 0 || rgba.len() < w * h * 4 {
        return None;
    }
    let mut img = Image::new(w, h);
    img.rgba.copy_from_slice(&rgba[..w * h * 4]);
    Some(img)
}

pub fn run_analysis(rgba: &[u8], w: usize, h: usize, learn_path: &str) -> Option<Analysis> {
    run_analysis_edited(rgba, w, h, learn_path, "")
}

pub fn run_analysis_edited(rgba: &[u8], w: usize, h: usize, learn_path: &str, edits: &str) -> Option<Analysis> {
    let img = rgba_to_image(rgba, w, h)?;
    Some(analyze_edited(&img, learn_path, edits))
}

pub fn cutout_rgba(img: &Image) -> Vec<u8> {
    cutout::cutout(img).rgba
}

pub fn redraw_png(img: &Image, learn_path: &str) -> Vec<u8> {
    redraw_png_edited(img, learn_path, "")
}

pub fn redraw_png_edited(img: &Image, learn_path: &str, edits: &str) -> Vec<u8> {
    let a = analyze_edited(img, learn_path, edits);
    a.redraw.png
}

pub fn redraw_svg(img: &Image, learn_path: &str) -> Vec<u8> {
    redraw_svg_edited(img, learn_path, "")
}

pub fn redraw_svg_edited(img: &Image, learn_path: &str, edits: &str) -> Vec<u8> {
    let a = analyze_edited(img, learn_path, edits);
    a.redraw.svg.into_bytes()
}

pub fn teach(learn_path: &str, line: &str) -> bool {
    let mut l = brain::Learn::load(learn_path);
    l.append(line)
}

#[cfg(test)]
mod smoke {
    use super::*;

    #[test]
    fn sample_round_trip() {
        for i in 0..3 {
            let dl = sample_display(i);
            assert!(dl.starts_with("V|"));
            assert!(dl.contains("X|"));
        }
    }
}
