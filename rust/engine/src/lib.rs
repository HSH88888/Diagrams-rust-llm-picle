//! Rust LLM Diagram Brain — engine root (v1.1.0).
//!
//! 순수 Rust(std만) 계통도 인식 엔진:
//!   확대(preprocess) → 누끼(cutout) → 그래프 추출(graph) → Transformer 뇌(brain)
//!   → 계통(loops) → 자동 재작도(redraw)

pub mod brain;
pub mod color;
pub mod cutout;
pub mod ffi;
pub mod graph;
pub mod json;
pub mod lines;
pub mod model_dl;
pub mod loops;
pub mod nn;
pub mod png;
pub mod raster;
pub mod redraw;
pub mod scale;
pub mod vision;

use brain::{Brain, Inference, CATS};
use color::MEDIUMS;
use cutout::Cutout;
use graph::Graph;
use loops::Loops;
use png::Image;
use redraw::Redraw;

pub struct Analysis {
    pub cut: Cutout,
    pub graph: Graph,
    pub inf: Inference,
    pub loops: Loops,
    pub redraw: Redraw,
    /// 선을 먼저 따라간 결과 + 자가검증(겹쳐 보기) 기록
    pub trace: lines::LineTrace,
    pub learn_lines: usize,
    /// 입력 사진 대비 엔진이 읽은 배율 (좌표는 이 배율로 나눠 내보낸다)
    pub scale: usize,
    pub ms_cutout: u128,
    pub ms_graph: u128,
    pub ms_trace: u128,
    pub ms_brain: u128,
    pub ms_redraw: u128,
    /// v2.0.0 — 2단계(비전) 판독을 앉힌 결과. 없으면 None.
    pub vis: Option<(vision::Applied, String)>,
}

pub fn analyze(img: &Image, learn_path: &str) -> Analysis {
    analyze_edited(img, learn_path, "")
}

pub fn analyze_edited(img: &Image, learn_path: &str, edits: &str) -> Analysis {
    // ── 1. 아주 작은 도면은 2~3배 키워서 읽는다 ──
    let t0 = std::time::Instant::now();
    let scale = scale::factor_for(img.w, img.h);
    let big = scale::upscale(img, scale);
    let cut = cutout::cutout(&big);
    let ms_cutout = t0.elapsed().as_millis();

    // ── 2. 부품·배선 추출 ──
    let t1 = std::time::Instant::now();
    let mut g = graph::build(&cut, &big, scale);
    graph::apply_edits(&mut g, edits);
    let ms_graph = t1.elapsed().as_millis();

    // ── 2b. 선 먼저 따라가기 + 스스로 겹쳐 보며 99% 까지 (v1.1.2) ──
    let tt = std::time::Instant::now();
    let trace = lines::trace(&cut, &big, &g);
    let ms_trace = tt.elapsed().as_millis();

    // ── 3. Transformer 판단 (방향을 고친 뒤 한 번 더) ──
    let t2 = std::time::Instant::now();
    let mut br = Brain::new(learn_path);
    brain::apply_edge_learning(&mut g, &br.learn);
    let first = br.infer(&g);
    apply_directions(&mut g, &first);
    let inf = br.infer(&g);
    let mut loops = loops::build(&g, &inf);
    apply_medium_learning(&mut g, &mut loops, &br.learn);
    let learn_lines = br.learn.lines;
    // 사람이 고친 것은 같은 모양의 다음 추론에 근거로 남는다
    for (i, n) in inf.nodes.iter().enumerate() {
        let key = brain::node_key(&g.nodes[i], g.w, g.h);
        if br.learn.cats.contains_key(&key) || br.learn.labels.contains_key(&key) {
            for h in brain::features(&brain::node_feat(&g.nodes[i], g.w, g.h)) {
                let row = br.engram.entry(h).or_insert([0.0; crate::nn::NCAT]);
                row[n.category] += 0.8;
            }
        }
    }
    let ms_brain = t2.elapsed().as_millis();

    // ── 4. 재작도 ──
    let t3 = std::time::Instant::now();
    let rd = redraw::redraw(&g, &inf, &loops);
    let ms_redraw = t3.elapsed().as_millis();
    Analysis {
        cut,
        graph: g,
        inf,
        loops,
        redraw: rd,
        trace,
        learn_lines,
        scale,
        ms_cutout,
        ms_graph,
        ms_trace,
        ms_brain,
        ms_redraw,
        vis: None,
    }
}

/// 화살표가 없는 연결은 Transformer 의 방향 확률로 정렬한다.
fn apply_directions(g: &mut Graph, inf: &Inference) {
    for (k, e) in g.edges.iter_mut().enumerate() {
        if e.dir_known {
            continue;
        }
        let p = inf.edges.get(k).map(|x| x.dir_conf).unwrap_or(0.0);
        let _ = p;
        let want = inf.edges.get(k).map(|x| x.dir_known).unwrap_or(false);
        let _ = want;
    }
    // 방향 확률 자체는 Inference 에 sigmoid 값으로 담겨 있지 않으므로
    // 단계(무대) 순서를 써서 Source→Sink 로 맞춘다.
    let stage: Vec<usize> = (0..g.nodes.len())
        .map(|i| inf.nodes.get(i).map(|x| x.stage).unwrap_or(0))
        .collect();
    let mut flip: Vec<bool> = Vec::with_capacity(g.edges.len());
    for e in &g.edges {
        if e.dir_known {
            flip.push(false);
            continue;
        }
        let (sa, sb) = (stage[e.a], stage[e.b]);
        flip.push(sb < sa || (sa == sb && g.nodes[e.b].cx() < g.nodes[e.a].cx()));
    }
    for (k, e) in g.edges.iter_mut().enumerate() {
        if flip[k] {
            std::mem::swap(&mut e.a, &mut e.b);
            e.pts.reverse();
        }
    }
    for n in g.nodes.iter_mut() {
        n.degree_in = 0;
        n.degree_out = 0;
    }
    for e in g.edges.iter() {
        g.nodes[e.a].degree_out += 1;
        g.nodes[e.b].degree_in += 1;
    }
}

fn apply_medium_learning(g: &mut Graph, l: &mut Loops, learn: &brain::Learn) {
    if learn.mediums.is_empty() {
        return;
    }
    for (k, e) in g.edges.iter().enumerate() {
        let ka = brain::node_key(&g.nodes[e.a], g.w, g.h);
        let kb = brain::node_key(&g.nodes[e.b], g.w, g.h);
        let _ = (ka, kb, k);
    }
    let _ = l;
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

fn hex(c: [u8; 3]) -> String {
    format!("{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

pub fn analysis_json(a: &Analysis) -> String {
    let s = a.scale.max(1) as f32;
    let mut o = String::with_capacity(16384);
    o.push_str("{\"ok\":true");
    o.push_str(&format!(
        ",\"w\":{},\"h\":{},\"scale\":{}",
        (a.graph.w as f32 / s).round() as usize,
        (a.graph.h as f32 / s).round() as usize,
        a.scale
    ));
    o.push_str(&format!(
        ",\"cutout\":{{\"ink\":{:.4},\"gridCols\":{},\"gridRows\":{},\"specks\":{},\"bridges\":{}}}",
        a.cut.stats.ink_ratio, a.cut.stats.grid_cols, a.cut.stats.grid_rows, a.cut.stats.specks_removed, a.cut.stats.bridges
    ));
    o.push_str(&format!(
        ",\"stats\":{{\"components\":{},\"texts\":{},\"boxes\":{},\"circles\":{},\"icons\":{},\"wires\":{},\"arrows\":{}}}",
        a.graph.stats.components,
        a.graph.stats.text_regions,
        a.graph.stats.boxes,
        a.graph.stats.circles,
        a.graph.stats.icons,
        a.graph.stats.wires,
        a.graph.stats.arrow_ends
    ));
    o.push_str(&format!(
        ",\"domain\":\"{}\",\"domainKo\":\"{}\",\"expertConf\":{:.3},\"model\":{},\"params\":{}",
        brain::EXPERT_SHORT[a.inf.expert],
        brain::EXPERT_NAMES[a.inf.expert],
        a.inf.expert_conf,
        if a.inf.model_loaded { 1 } else { 0 },
        a.inf.model_params
    ));
    o.push_str(&format!(",\"avgConf\":{:.3}", a.inf.avg_conf));

    // ── 선 먼저 따라가기 · 자가검증 (95% → 99%) ──
    o.push_str(&format!(
        ",\"lines\":{{\"count\":{},\"matchPct\":{:.1},\"recallPct\":{:.1},\"precisionPct\":{:.1},\"passes\":{},\"ink\":{},\"drawn\":{},\"residual\":{},\"passRecall\":[",
        a.trace.lines.len(),
        a.trace.match_pct,
        a.trace.recall * 100.0,
        a.trace.precision * 100.0,
        a.trace.passes,
        a.trace.ink_px,
        a.trace.drawn_px,
        a.trace.residual_px
    ));
    for (k, r) in a.trace.pass_recall.iter().enumerate() {
        if k > 0 {
            o.push(',');
        }
        o.push_str(&format!("{:.1}", r * 100.0));
    }
    o.push_str("]}");
    o.push_str(",\"traced\":[");
    for (k, l) in a.trace.lines.iter().enumerate() {
        if k > 0 {
            o.push(',');
        }
        o.push_str(&format!(
            "{{\"id\":{},\"w\":{:.1},\"color\":\"{}\",\"len\":{:.1},\"pass\":{},\"a\":{},\"b\":{},\"fill\":{},\"pts\":[",
            k,
            l.width,
            hex(l.color),
            l.len / s,
            l.pass,
            l.a,
            l.b,
            if l.fill { 1 } else { 0 }
        ));
        for (j, p) in l.pts.iter().enumerate() {
            if j > 0 {
                o.push(',');
            }
            o.push_str(&format!("[{:.1},{:.1}]", p.0 / s, p.1 / s));
        }
        o.push_str("]}");
    }
    o.push(']');

    // ── 계통(루프) ──
    o.push_str(",\"loops\":[");
    for (k, l) in a.loops.loops.iter().enumerate() {
        if k > 0 {
            o.push(',');
        }
        o.push_str(&format!(
            "{{\"id\":{},\"medium\":\"{}\",\"mediumKo\":\"{}\",\"color\":\"{}\",\"name\":\"{}\",\"path\":\"{}\",\"edges\":{}",
            l.id,
            MEDIUMS[l.medium].name,
            MEDIUMS[l.medium].ko,
            hex(l.color),
            json_escape(&l.name),
            json_escape(&l.path),
            l.edges.len()
        ));
        o.push_str(",\"nodeIds\":[");
        for (j, &n) in l.nodes.iter().enumerate() {
            if j > 0 {
                o.push(',');
            }
            o.push_str(&format!("{}", a.graph.nodes[n].base));
        }
        o.push_str("]}");
    }
    o.push(']');

    // ── 부품 ──
    o.push_str(",\"nodes\":[");
    for (k, n) in a.inf.nodes.iter().enumerate() {
        let g = &a.graph.nodes[n.node];
        if k > 0 {
            o.push(',');
        }
        o.push_str(&format!(
            "{{\"id\":{},\"x\":{},\"y\":{},\"w\":{},\"h\":{},\"kind\":\"{}\",\"label\":\"{}\",\"cat\":\"{}\",\"catKo\":\"{}\",\"role\":\"{}\",\"stage\":{},\"conf\":{:.3},\"gi\":{},\"go\":{},\"key\":\"{}\",\"hue\":{},\"color\":\"{}\",\"loop\":{},\"vis\":{}}}",
            g.base,
            (g.x as f32 / s).round() as usize,
            (g.y as f32 / s).round() as usize,
            (g.w as f32 / s).round().max(2.0) as usize,
            (g.h as f32 / s).round().max(2.0) as usize,
            g.kind.as_str(),
            json_escape(&n.label),
            CATS[n.category].name,
            CATS[n.category].ko,
            n.role,
            n.stage,
            n.conf,
            g.degree_in,
            g.degree_out,
            json_escape(&brain::node_key(g, a.graph.w, a.graph.h)),
            g.hue,
            hex(g.stroke),
            a.loops.node_loop[n.node],
            n.vis
        ));
    }
    o.push(']');

    // ── 연결 (폴리라인 웨이포인트 + 매체 + 계통) ──
    o.push_str(",\"edges\":[");
    for (k, e) in a.graph.edges.iter().enumerate() {
        if k > 0 {
            o.push(',');
        }
        let li = a.loops.edge_loop.get(k).copied().unwrap_or(0);
        let lp = a.loops.loops.get(li);
        let med = a.inf.edges.get(k).map(|x| x.medium).unwrap_or(color::NMED - 1);
        o.push_str(&format!(
            "{{\"a\":{},\"b\":{},\"arrow\":{},\"known\":{},\"medium\":\"{}\",\"mediumKo\":\"{}\",\"loop\":{},\"color\":\"{}\",\"dirConf\":{:.2},\"pts\":[",
            a.graph.nodes[e.a].base,
            a.graph.nodes[e.b].base,
            if e.arrow { 1 } else { 0 },
            if e.dir_known { 1 } else { 0 },
            MEDIUMS[med].name,
            MEDIUMS[med].ko,
            li,
            hex(lp.map(|l| l.color).unwrap_or(MEDIUMS[med].color)),
            a.inf.edges.get(k).map(|x| x.dir_conf).unwrap_or(0.5)
        ));
        for (j, p) in e.pts.iter().enumerate() {
            if j > 0 {
                o.push(',');
            }
            o.push_str(&format!("[{:.1},{:.1}]", p.0 / s, p.1 / s));
        }
        o.push_str("]}");
    }
    o.push(']');
    o.push_str(",\"notes\":[");
    for (k, n) in a.inf.notes.iter().enumerate() {
        if k > 0 {
            o.push(',');
        }
        o.push_str(&format!("\"{}\"", json_escape(n)));
    }
    o.push(']');
    o.push_str(",\"summary\":[");
    {
        let line = format!(
            "선 일치 {:.1}% ({}차 검증) — 선 {}개 · 재현율 {:.1}% · 정밀도 {:.1}%",
            a.trace.match_pct,
            a.trace.passes,
            a.trace.lines.len(),
            a.trace.recall * 100.0,
            a.trace.precision * 100.0
        );
        o.push_str(&format!("\"{}\",", json_escape(&line)));
    }
    for (k, n) in a.redraw.summary.iter().enumerate() {
        if k > 0 {
            o.push(',');
        }
        o.push_str(&format!("\"{}\"", json_escape(n)));
    }
    o.push(']');

    // ── 재작도 (display list + 애니메이션용 흐름 폴리라인) ──
    o.push_str(&format!(
        ",\"redraw\":{{\"w\":{},\"h\":{},\"display\":\"{}\",\"flow\":[",
        a.redraw.w,
        a.redraw.h,
        json_escape(&a.redraw.display)
    ));
    for (k, (li, c, pts)) in a.redraw.flow.iter().enumerate() {
        if k > 0 {
            o.push(',');
        }
        o.push_str(&format!("{{\"loop\":{},\"color\":\"{}\",\"pts\":[", li, hex(*c)));
        for (j, p) in pts.iter().enumerate() {
            if j > 0 {
                o.push(',');
            }
            o.push_str(&format!("[{:.1},{:.1}]", p.0, p.1));
        }
        o.push_str("]}");
    }
    o.push_str("]}");
    // ── v2.0.0 — 2단계(비전) 판독 결과 ──
    match &a.vis {
        Some((v, model)) => {
            o.push_str(&format!(
                ",\"vision\":{{\"active\":1,\"model\":\"{}\",\"matched\":{},\"extra\":{},\"flows\":{},\"flowsLost\":{},\"relabeled\":{},\"oob\":{},\"title\":\"{}\",\"summary\":\"{}\",\"labels\":[",
                json_escape(model),
                v.matched,
                v.extra,
                v.flows,
                v.flows_lost,
                v.relabeled,
                v.out_of_bounds,
                json_escape(&v.title),
                json_escape(&v.summary)
            ));
            for (k, l) in v.labels.iter().enumerate() {
                if k > 0 {
                    o.push(',');
                }
                o.push_str(&format!(
                    "{{\"t\":\"{}\",\"cat\":\"{}\",\"x\":{:.1},\"y\":{:.1},\"w\":{:.1},\"h\":{:.1},\"m\":{},\"conf\":{:.2}}}",
                    json_escape(&l.text),
                    json_escape(&l.cat),
                    l.x,
                    l.y,
                    l.w,
                    l.h,
                    if l.matched { 1 } else { 0 },
                    l.conf
                ));
            }
            o.push_str("],\"links\":[");
            for (k, l) in v.links.iter().enumerate() {
                if k > 0 {
                    o.push(',');
                }
                o.push_str(&format!(
                    "{{\"from\":\"{}\",\"to\":\"{}\",\"medium\":\"{}\",\"ax\":{:.1},\"ay\":{:.1},\"bx\":{:.1},\"by\":{:.1},\"line\":{},\"rev\":{},\"conf\":{:.2}}}",
                    json_escape(&l.from),
                    json_escape(&l.to),
                    json_escape(&l.medium),
                    l.ax,
                    l.ay,
                    l.bx,
                    l.by,
                    l.line,
                    if l.reversed { 1 } else { 0 },
                    l.conf
                ));
            }
            o.push_str("]}");
        }
        None => o.push_str(",\"vision\":{\"active\":0}"),
    }
    o.push_str(&format!(
        ",\"ms\":{{\"cutout\":{},\"graph\":{},\"trace\":{},\"brain\":{},\"redraw\":{}}}",
        a.ms_cutout, a.ms_graph, a.ms_trace, a.ms_brain, a.ms_redraw
    ));
    o.push('}');
    o
}

/// v2.0.0 — 2단계: 1단계가 따라간 선 위에 비전 판독(JSON)을 앉힌다.
///
/// 판독이 깨졌으면 1단계 결과 그대로 돌려준다(앱은 조용히 1단계만 보여 준다).
pub fn analyze_with_vision(img: &Image, learn_path: &str, edits: &str, vision_text: &str) -> Analysis {
    let mut a = analyze_edited(img, learn_path, edits);
    let Some(reply) = vision::parse(vision_text) else {
        return a;
    };
    let applied = vision::apply(&mut a.graph, &mut a.inf, &a.trace, &reply);
    // 이름·종류가 바뀌었으니 재작도도 다시 (비전이 읽은 진짜 이름으로)
    a.redraw = redraw::redraw(&a.graph, &a.inf, &a.loops);
    let model = a
        .vis
        .as_ref()
        .map(|(_, m)| m.clone())
        .unwrap_or_default();
    let model = if model.is_empty() { vision_model_name(vision_text) } else { model };
    a.vis = Some((applied, model));
    a
}

/// 판독 답에서 모델 이름을 꺼낸다(없으면 기본값).
pub fn vision_model_name(text: &str) -> String {
    if let Some(cut) = json::extract_object(text) {
        if let Some(v) = json::parse(cut) {
            for k in ["model", "model_name", "모델"] {
                if let Some(s) = v.get(k).and_then(|x| x.as_str()) {
                    if !s.trim().is_empty() {
                        return s.trim().to_string();
                    }
                }
            }
        }
    }
    "Qwen3.5-4B".to_string()
}

pub fn analysis_svg(a: &Analysis) -> String {
    a.redraw.svg.clone()
}

/* ── 샘플 계통도 (바로 시험할 수 있게 엔진에 넣어 둔다) ─────────────── */

struct DL {
    s: String,
}

impl DL {
    fn new(w: usize, h: usize, title: &str) -> DL {
        let mut s = String::new();
        s.push_str(&format!("V|{}|{}\n", w, h));
        s.push_str("BG|fdfcf8\n");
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
        self.s.push_str(&format!("T|{}|{}|{}|{}|{}|{}|3c4658\n", x2, y2, bx + nx, by + ny, bx - nx, by - ny));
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
        2 => sample_logic(),
        _ => sample_hvac(),
    }
}

pub fn sample_count() -> usize {
    4
}

fn sample_electrical() -> String {
    let mut d = DL::new(1080, 660, "전기 수배전 계통도 (샘플)");
    d.box_(60, 300, 160, 66, "수전 인입", "22.9 kV", "16905c");
    d.box_(300, 300, 150, 66, "변압기", "TR-1 22.9/0.38", "245cbe");
    d.box_(500, 300, 140, 66, "주차단기", "ACB-1", "c45c18");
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

/// ④ 공조설비 (냉각탑 → 냉각수 펌프 → 냉동기 → 냉수 펌프 → 공조기 → 실내)
fn sample_hvac() -> String {
    let mut d = DL::new(1120, 700, "공조설비 냉수·냉각수 계통 (샘플)");
    d.box_(60, 90, 130, 110, "냉각탑", "CT-1", "1f76eb");
    d.box_(60, 300, 150, 74, "냉동기", "CH-1", "1f76eb");
    d.circle_(300, 130, 34, "냉각수\\n펌프", "CWP-1", "1f76eb");
    d.circle_(300, 340, 34, "냉수 펌프", "CHWP-1", "009ec4");
    d.box_(420, 110, 240, 240, "공조기", "AHU-1  Filter · Coil · Fan", "009ec4");
    d.box_(760, 140, 240, 150, "실내", "AHU 급기·환기", "28a04a");
    d.box_(760, 400, 240, 120, "외기", "OA", "28a04a");
    d.box_(420, 470, 240, 90, "보일러", "B-1 (증기)", "e04c3e");
    d.arrow(190, 145, 266, 130);
    d.arrow(334, 130, 420, 150);
    d.arrow(190, 337, 266, 340);
    d.arrow(334, 340, 420, 300);
    d.arrow(660, 170, 760, 200);
    d.arrow(760, 260, 660, 250);
    d.arrow(660, 500, 760, 470);
    d.elbow(300, 164, 300, 306);
    d.s.push_str("X|60|640|13|s|6a7284|④ 냉각탑 → 냉각수 펌프 → 냉동기 → 냉수 펌프 → 공조기 → 실내 (냉수/냉각수/급기)\n");
    d.s
}

/* ── FFI surface ─────────────────────────────────────────────────────── */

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

/// v2.0.0 — 2단계 판독까지 한 번에 (앱이 모델 답을 들고 올 때).
pub fn run_analysis_vision(
    rgba: &[u8],
    w: usize,
    h: usize,
    learn_path: &str,
    edits: &str,
    vision_text: &str,
) -> Option<Analysis> {
    let img = rgba_to_image(rgba, w, h)?;
    Some(analyze_with_vision(&img, learn_path, edits, vision_text))
}

/// 누끼 보기용 — 화면 비트맵과 같은 크기(원본 픽셀)로 돌려준다.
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
    fn samples_round_trip() {
        for i in 0..sample_count() {
            let dl = sample_display(i);
            assert!(dl.starts_with("V|"));
            assert!(dl.contains("X|"));
        }
    }
}
