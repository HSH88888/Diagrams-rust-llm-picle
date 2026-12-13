//! Rust LLM Diagram Brain — 순수 Rust 계통도 판단 뇌.
//!
//! 4세대 구조(Engram 특징 해시 표 · 이웃 위상 Sparse Attention · 영역별 MoE)
//! 를 아주 작은 크기로 옮겼다. 노드의 모양·크기·차수·글자수·위치 특징을 해시해
//! 표에서 근거를 꺼내고, 이웃 노드 몇 개만 자세히 읽어(Sparse Attention)
//! 전기/배관/로직 전문가(MoE)가 부품 종류·역할·단계를 정한다.
//! 사람이 고친 이름·종류·화살표 방향은 Engram 표에 즉시 반영되어 다시 순위를 바꾼다.

use crate::graph::{Edge, Graph, Node, ShapeKind};
use std::collections::HashMap;

pub const NFEAT: usize = 6;
pub const N_EXPERTS: usize = 3;
pub const CATS_PER_EXPERT: usize = 10;
pub const NCAT: usize = N_EXPERTS * CATS_PER_EXPERT;

pub const EXPERT_NAMES: [&str; N_EXPERTS] = ["전기·수배전", "배관·설비 P&ID", "제품·로직 블록"];
pub const EXPERT_SHORT: [&str; N_EXPERTS] = ["electrical", "piping", "logic"];

pub struct CatInfo {
    pub name: &'static str,
    pub ko: &'static str,
    pub en: &'static str,
    pub role: &'static str,
}

pub const CATS: [CatInfo; NCAT] = [
    // 전기·수배전
    CatInfo { name: "source", ko: "수전 인입", en: "UTILITY IN", role: "Source" },
    CatInfo { name: "transformer", ko: "변압기", en: "TRANSFORMER", role: "Transform" },
    CatInfo { name: "breaker", ko: "차단기", en: "BREAKER", role: "Control" },
    CatInfo { name: "busbar", ko: "모선", en: "BUSBAR", role: "Transform" },
    CatInfo { name: "meter", ko: "계량기", en: "METER", role: "Sink" },
    CatInfo { name: "motor", ko: "전동기", en: "MOTOR", role: "Actuator" },
    CatInfo { name: "panel", ko: "배전반", en: "PANEL", role: "Transform" },
    CatInfo { name: "generator", ko: "발전기", en: "GENERATOR", role: "Source" },
    CatInfo { name: "load", ko: "부하", en: "LOAD", role: "Sink" },
    CatInfo { name: "protect", ko: "보호계전기", en: "RELAY", role: "Control" },
    // 배관·설비
    CatInfo { name: "tank", ko: "저장 탱크", en: "TANK", role: "Source" },
    CatInfo { name: "pump", ko: "펌프", en: "PUMP", role: "Actuator" },
    CatInfo { name: "valve", ko: "밸브", en: "VALVE", role: "Control" },
    CatInfo { name: "hx", ko: "열교환기", en: "HEAT EXCH", role: "Transform" },
    CatInfo { name: "vessel", ko: "압력 용기", en: "VESSEL", role: "Transform" },
    CatInfo { name: "instrument", ko: "계기", en: "INSTRUMENT", role: "Sink" },
    CatInfo { name: "pid_controller", ko: "제어기", en: "CONTROLLER", role: "Control" },
    CatInfo { name: "filter", ko: "여과기", en: "FILTER", role: "Transform" },
    CatInfo { name: "compressor", ko: "압축기", en: "COMPRESSOR", role: "Actuator" },
    CatInfo { name: "piping", ko: "배관", en: "PIPE RACK", role: "Transform" },
    // 제품·로직
    CatInfo { name: "input", ko: "입력", en: "INPUT", role: "Source" },
    CatInfo { name: "sensor", ko: "센서", en: "SENSOR", role: "Source" },
    CatInfo { name: "processor", ko: "처리부", en: "PROCESSOR", role: "Transform" },
    CatInfo { name: "logic_controller", ko: "제어기", en: "CONTROLLER", role: "Control" },
    CatInfo { name: "memory", ko: "메모리", en: "MEMORY", role: "Transform" },
    CatInfo { name: "decision", ko: "판단 분기", en: "DECISION", role: "Control" },
    CatInfo { name: "output", ko: "출력", en: "OUTPUT", role: "Sink" },
    CatInfo { name: "display", ko: "표시부", en: "DISPLAY", role: "Sink" },
    CatInfo { name: "comm", ko: "통신부", en: "COMMS", role: "Transform" },
    CatInfo { name: "power", ko: "전원부", en: "POWER", role: "Source" },
];

/// Node features that go into the hash table.
#[derive(Clone, Copy, Debug)]
pub struct NodeFeat {
    pub kind: u8,
    pub aspect: f32,
    pub size: f32,
    pub deg_in: usize,
    pub deg_out: usize,
    pub glyphs: usize,
    pub hollow: f32,
    pub nx: f32,
    pub ny: f32,
}

pub fn node_feat(n: &Node, gw: usize, gh: usize) -> NodeFeat {
    NodeFeat {
        kind: match n.kind {
            ShapeKind::Rect => 0,
            ShapeKind::Rounded => 1,
            ShapeKind::Circle => 2,
            ShapeKind::Diamond => 3,
            ShapeKind::Tank => 4,
            ShapeKind::Icon => 5,
            ShapeKind::Other => 6,
        },
        aspect: n.aspect(),
        size: (n.w.min(n.h) as f32) / gh.max(1) as f32,
        deg_in: n.degree_in,
        deg_out: n.degree_out,
        glyphs: n.glyphs,
        hollow: n.hollow,
        nx: n.cx() / gw.max(1) as f32,
        ny: n.cy() / gh.max(1) as f32,
    }
}

fn bucket(v: f32, edges: &[f32]) -> usize {
    edges.iter().filter(|&&e| v > e).count()
}

/// Hashed Engram key: one key per (feature-scale bucket), like a table of
/// memorised feature→category evidence.
pub fn features(f: &NodeFeat) -> Vec<u64> {
    let mut out = Vec::with_capacity(NFEAT * 3);
    let mut push = |tag: u8, a: u8, b: u8| {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for byte in [tag, a, b] {
            h ^= byte as u64;
            h = h.wrapping_mul(0x100_0000_01b3);
        }
        out.push(h);
    };
    push(1, f.kind, 0);
    push(2, bucket(f.aspect, &[0.6, 1.0, 1.6, 2.5, 4.0]) as u8, 0);
    push(3, bucket(f.size, &[0.05, 0.09, 0.15, 0.25, 0.4]) as u8, 0);
    push(4, f.deg_in.min(5) as u8, f.deg_out.min(5) as u8);
    push(5, bucket(f.glyphs as f32, &[0.5, 2.5, 5.5, 9.5]) as u8, 0);
    push(6, bucket(f.hollow, &[0.55, 0.75, 0.9]) as u8, 0);
    push(7, (f.nx * 2.99) as u8, (f.ny * 2.99) as u8);
    push(8, (f.deg_in + f.deg_out).min(7) as u8, 0);
    out
}

pub struct Learn {
    pub path: String,
    pub labels: HashMap<String, String>,
    pub cats: HashMap<String, String>,
    pub edges: HashMap<(String, String), bool>, // true = reverse
    pub lines: usize,
}

impl Learn {
    pub fn load(path: &str) -> Learn {
        let mut l = Learn { path: path.to_string(), labels: HashMap::new(), cats: HashMap::new(), edges: HashMap::new(), lines: 0 };
        if let Ok(text) = std::fs::read_to_string(path) {
            for line in text.lines() {
                let parts: Vec<&str> = line.split('\t').collect();
                if parts.len() < 3 {
                    continue;
                }
                match parts[0] {
                    "label" => {
                        l.labels.insert(parts[1].to_string(), parts[2].to_string());
                    }
                    "cat" => {
                        l.cats.insert(parts[1].to_string(), parts[2].to_string());
                    }
                    "edge" if parts.len() >= 4 => {
                        l.edges.insert((parts[1].to_string(), parts[2].to_string()), parts[3] == "reverse");
                    }
                    _ => {}
                }
                l.lines += 1;
            }
        }
        l
    }

    pub fn append(&mut self, line: &str) -> bool {
        let ok = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
            .and_then(|mut f| {
                use std::io::Write;
                f.write_all(line.as_bytes())?;
                f.write_all(b"\n")
            })
            .is_ok();
        if ok {
            let parts: Vec<&str> = line.split('\t').collect();
            if parts.len() >= 3 {
                match parts[0] {
                    "label" => {
                        self.labels.insert(parts[1].to_string(), parts[2].to_string());
                    }
                    "cat" => {
                        self.cats.insert(parts[1].to_string(), parts[2].to_string());
                    }
                    "edge" if parts.len() >= 4 => {
                        self.edges.insert((parts[1].to_string(), parts[2].to_string()), parts[3] == "reverse");
                    }
                    _ => {}
                }
            }
        }
        ok
    }
}

/// Geometry key stable across re-analysis: 3×3 cell + size bucket.
pub fn node_key(n: &Node, gw: usize, gh: usize) -> String {
    let cx = (n.cx() / gw.max(1) as f32 * 3.0).floor().min(2.0) as i32;
    let cy = (n.cy() / gh.max(1) as f32 * 3.0).floor().min(2.0) as i32;
    let s = bucket((n.w.min(n.h) as f32) / gh.max(1) as f32, &[0.05, 0.09, 0.15, 0.25, 0.4]);
    format!("x{}y{}s{}", cx, cy, s)
}

pub struct Brain {
    pub engram: HashMap<u64, [f32; NCAT]>,
    pub learn: Learn,
}

#[derive(Clone, Debug)]
pub struct NodeInfer {
    pub node: usize,
    pub category: usize,
    pub label: String,
    pub role: &'static str,
    pub stage: usize,
    pub conf: f32,
    pub top: Vec<(usize, f32)>,
    pub expert: usize,
}

#[derive(Clone, Debug)]
pub struct Inference {
    pub nodes: Vec<NodeInfer>,
    pub expert: usize,
    pub expert_conf: f32,
    pub expert_mix: [f32; N_EXPERTS],
    pub stage_order: Vec<usize>,
    pub notes: Vec<String>,
    pub avg_conf: f32,
}

impl Brain {
    pub fn new(learn_path: &str) -> Brain {
        Brain { engram: HashMap::new(), learn: Learn::load(learn_path) }
    }

    /// Human correction from the UI: kind = "label" | "cat" | "edge".
    pub fn teach(&mut self, kind: &str, key: &str, value: &str) -> bool {
        let line = match kind {
            "label" => format!("label\t{}\t{}", key, value.replace('\t', " ")),
            "cat" => format!("cat\t{}\t{}", key, value),
            _ => format!("{}\t{}", kind, value), // edge: value carries "a\tb\treverse"
        };
        self.learn.append(&line)
    }

    pub fn infer(&self, g: &Graph) -> Inference {
        let nn = g.nodes.len();
        let mut feats: Vec<NodeFeat> = Vec::with_capacity(nn);
        let mut keys: Vec<String> = Vec::with_capacity(nn);
        for n in &g.nodes {
            feats.push(node_feat(n, g.w, g.h));
            keys.push(node_key(n, g.w, g.h));
        }
        // expert gating: a human domain hint wins, otherwise read the shapes
        let mix = match g.hint {
            Some(e) => {
                let mut m = [0.02f32; N_EXPERTS];
                m[e] = 0.96;
                m
            }
            None => self.gate(g, &feats),
        };
        let expert = (0..N_EXPERTS).max_by(|&a, &b| mix[a].partial_cmp(&mix[b]).unwrap()).unwrap_or(0);

        let mut scores: Vec<[f32; NCAT]> = vec![[0.0; NCAT]; nn];
        for i in 0..nn {
            scores[i] = self.prior_scores(&feats[i], expert, &mix);
            for h in features(&feats[i]) {
                if let Some(row) = self.engram.get(&h) {
                    for c in 0..NCAT {
                        scores[i][c] += row[c];
                    }
                }
            }
            if let Some(cat_name) = self.learn.cats.get(&keys[i]) {
                if let Some(c) = (0..NCAT).find(|&c| CATS[c].name == cat_name) {
                    scores[i][c] += 8.0;
                }
            }
        }

        // ── sparse attention: read only the strongest 3 neighbours ────
        let mut adj: Vec<Vec<(usize, f32)>> = vec![Vec::new(); nn];
        for e in &g.edges {
            let d = dist_nodes(&g.nodes[e.a], &g.nodes[e.b]);
            let w = 1.0 / (1.0 + d / 200.0);
            adj[e.a].push((e.b, w));
            adj[e.b].push((e.a, w));
        }
        for _round in 0..2 {
            let prev = scores.clone();
            for i in 0..nn {
                let mut scored: Vec<(usize, f32)> = adj[i].clone();
                scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
                scored.truncate(3);
                if scored.is_empty() {
                    continue;
                }
                let mut ctx = [0f32; NCAT];
                let mut z = 0.0f32;
                for &(j, w) in &scored {
                    // attention weight from feature similarity + distance
                    let sim = 1.0 / (1.0 + (feats[i].aspect - feats[j].aspect).abs() * 0.5)
                        + if feats[i].kind == feats[j].kind { 0.8 } else { 0.0 };
                    let a = (w * sim).exp();
                    z += a;
                    let top = top_of(&prev[j], 3);
                    for (c, s) in top {
                        ctx[c] += a * s;
                    }
                }
                if z > 0.0 {
                    for c in 0..NCAT {
                        let v = ctx[c] / z;
                        if v > 0.0 {
                            scores[i][c] += v * 0.55;
                        }
                    }
                }
            }
        }

        // ── topology: sources flow to sinks, stages tell roles apart ───
        let stages = stage_ranks(g, nn);
        let max_stage = stages.iter().cloned().max().unwrap_or(0);
        for i in 0..nn {
            let f = feats[i];
            if f.deg_in == 0 && f.deg_out > 0 {
                for c in domain_range(expert) {
                    if CATS[c].role == "Source" {
                        scores[i][c] += 1.8;
                    }
                }
            }
            if f.deg_out == 0 && f.deg_in > 0 {
                for c in domain_range(expert) {
                    if CATS[c].role == "Sink" {
                        scores[i][c] += 1.4;
                    }
                }
            }
            for c in domain_range(expert) {
                match CATS[c].name {
                    "transformer" if stages[i] <= 1 => scores[i][c] += 1.1,
                    "breaker" if stages[i] >= 2 => scores[i][c] += 0.8,
                    "panel" if f.deg_out >= 2 => scores[i][c] += 0.6,
                    _ => {}
                }
            }
            if max_stage >= 2 {
                if stages[i] == 0 {
                    for c in domain_range(expert) {
                        if CATS[c].role == "Source" {
                            scores[i][c] += 0.9;
                        }
                    }
                } else if stages[i] == max_stage {
                    for c in domain_range(expert) {
                        if CATS[c].role == "Sink" {
                            scores[i][c] += 0.8;
                        }
                    }
                } else {
                    for c in domain_range(expert) {
                        if CATS[c].role == "Transform" || CATS[c].role == "Control" {
                            scores[i][c] += 0.45;
                        }
                    }
                }
            }
        }

        // ── graph reasoning: what sits where in the flow ──────────────
        {
            let find = |name: &str| (0..NCAT).find(|&c| CATS[c].name == name).unwrap();
            let busbars: Vec<usize> = (0..nn).filter(|&i| g.nodes[i].aspect() >= 3.4 || g.nodes[i].kind == ShapeKind::Tank && g.nodes[i].h > g.nodes[i].w * 4).collect();
            for e in &g.edges {
                let (ai, bi) = (e.a, e.b);
                if expert == 0 {
                    // the first pass-through right after a source is the transformer
                    if g.nodes[ai].degree_in == 0 && g.nodes[ai].degree_out > 0 && g.nodes[bi].aspect() < 3.0 {
                        scores[bi][find("transformer")] += 2.6;
                    }
                    // a pass-through hung on a bus bar is switchgear, a leaf is a load
                    for &bus in &busbars {
                        let other = if ai == bus { Some(bi) } else if bi == bus { Some(ai) } else { None };
                        if let Some(o) = other {
                            if g.nodes[o].aspect() < 3.4 {
                                if g.nodes[o].degree_out > 0 && g.nodes[o].degree_in > 0 {
                                    scores[o][find("breaker")] += 1.7;
                                } else if g.nodes[o].degree_in > 0 && g.nodes[o].degree_out == 0 {
                                    scores[o][find("load")] += 1.4;
                                }
                            }
                        }
                    }
                    // a long thin bar is the bus itself
                }
                if expert == 1 {
                    let o = (0..2).filter_map(|k| {
                        let idx = if k == 0 { ai } else { bi };
                        if g.nodes[idx].aspect() >= 3.4 { Some(idx) } else { None }
                    }).collect::<Vec<_>>();
                    for &o in &o {
                        if g.nodes[o].degree_in + g.nodes[o].degree_out >= 2 {
                            scores[o][find("piping")] += 1.8;
                        }
                    }
                }
            }
        }

        // ── pick, label, order ────────────────────────────────────────
        let mut infer_nodes: Vec<NodeInfer> = Vec::with_capacity(nn);
        let mut used_labels: HashMap<&'static str, usize> = HashMap::new();
        let mut sum_conf = 0.0f32;
        let mut stage_cats: HashMap<(usize, usize), usize> = HashMap::new();
        for i in 0..nn {
            let doms = domain_range(expert);
            let mut best = doms.start;
            for c in doms.clone() {
                if scores[i][c] > scores[i][best] {
                    best = c;
                }
            }
            *stage_cats.entry((stages[i], best)).or_insert(0) += 1;
            let mut srt: Vec<(usize, f32)> = doms.clone().map(|c| (c, scores[i][c])).collect();
            srt.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
            let top1 = srt[0].1;
            let top2 = srt.get(1).map(|x| x.1).unwrap_or(0.0);
            let conf = (0.45f32 + (top1 - top2) * 0.14 + top1 * 0.035).clamp(0.3, 0.98);
            sum_conf += conf;
            let mut label = CATS[best].ko.to_string();
            if let Some(l) = self.learn.labels.get(&keys[i]) {
                label = l.clone();
            } else {
                let n = used_labels.entry(CATS[best].ko).or_insert(0);
                *n += 1;
                if *n > 1 && feats[i].glyphs > 0 {
                    label = format!("{} {}", label, *n);
                }
            }
            let stage = stages[i];
            infer_nodes.push(NodeInfer {
                node: i,
                category: best,
                label,
                role: CATS[best].role,
                stage,
                conf,
                top: srt.into_iter().take(3).collect(),
                expert,
            });
        }
        let mut order: Vec<usize> = (0..nn).collect();
        order.sort_by_key(|&i| (infer_nodes[i].stage, g.nodes[i].cx() as i32));

        let mut notes: Vec<String> = Vec::new();
        notes.push(format!("전문가: {} (신뢰 {:.0}%)", EXPERT_NAMES[expert], mix[expert] * 100.0));
        notes.push(format!("노드 {}개 · 연결 {}개", nn, g.edges.len()));
        if self.learn.lines > 0 {
            notes.push(format!("사람 교정 {}건 반영", self.learn.lines));
        }
        if g.stats.text_regions > 0 {
            notes.push(format!("글자 영역 {}곳을 라벨로 분리", g.stats.text_regions));
        }

        Inference {
            nodes: infer_nodes,
            expert,
            expert_conf: mix[expert],
            expert_mix: mix,
            stage_order: order,
            notes,
            avg_conf: sum_conf / nn.max(1) as f32,
        }
    }

    fn gate(&self, g: &Graph, feats: &[NodeFeat]) -> [f32; N_EXPERTS] {
        let n = g.nodes.len().max(1) as f32;
        let mut m = [0f32; N_EXPERTS];
        // 전기: 긴 모선, 작은 사각 차단기, 원형 계기, 세로 배치가 많다
        let bus = feats.iter().filter(|f| f.aspect > 3.6 && f.size > 0.02).count() as f32 / n;
        let rects = feats.iter().filter(|f| f.kind == 0 || f.kind == 1).count() as f32 / n;
        let circles = feats.iter().filter(|f| f.kind == 2).count() as f32 / n;
        let diamonds = feats.iter().filter(|f| f.kind == 3).count() as f32 / n;
        let tanks = feats.iter().filter(|f| f.kind == 4).count() as f32 / n;
        let icons = feats.iter().filter(|f| f.kind == 5).count() as f32 / n;
        let mut deg_sum = 0.0;
        for e in &g.edges {
            if let (Some(x), Some(y)) = (g.nodes.get(e.a), g.nodes.get(e.b)) {
                let dx = (x.cx() - y.cx()).abs();
                let dy = (x.cy() - y.cy()).abs();
                deg_sum += if dx > dy * 2.0 { 1.0 } else { -0.15 };
            }
        }
        let horiz = deg_sum / g.edges.len().max(1) as f32;
        let tall = feats.iter().filter(|f| f.aspect < 0.8).count() as f32 / n;
        m[0] = 0.25 + bus * 3.0 + circles * 1.4 + rects * 0.5 + horiz * 0.4 + tall * 0.8;
        m[1] = 0.30 + tanks * 3.4 + diamonds * 1.9 + circles * 1.4 + icons * 1.2;
        m[2] = 0.55 + rects * 1.3 + horiz * 0.8 - bus * 1.2 - circles * 0.8;
        let mx = m.iter().cloned().fold(f32::MIN, f32::max);
        let mut sum = 0.0;
        for v in m.iter_mut() {
            *v = (*v - mx).exp();
            sum += *v;
        }
        for v in m.iter_mut() {
            *v /= sum;
        }
        m
    }

    fn prior_scores(&self, f: &NodeFeat, expert: usize, mix: &[f32; N_EXPERTS]) -> [f32; NCAT] {
        let mut s = [0.0f32; NCAT];
        for (e, &w) in mix.iter().enumerate() {
            if w < 0.01 {
                continue;
            }
            for c in domain_range(e) {
                s[c] += w * prior_one(c - e * CATS_PER_EXPERT, f);
            }
        }
        let _ = expert;
        s
    }
}

fn domain_range(e: usize) -> std::ops::Range<usize> {
    e * CATS_PER_EXPERT..(e + 1) * CATS_PER_EXPERT
}

fn top_of(s: &[f32; NCAT], k: usize) -> Vec<(usize, f32)> {
    let mut v: Vec<(usize, f32)> = s.iter().cloned().enumerate().map(|(i, x)| (i, x)).collect();
    v.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
    v.truncate(k);
    v
}

fn dist_nodes(a: &Node, b: &Node) -> f32 {
    ((a.cx() - b.cx()).powi(2) + (a.cy() - b.cy()).powi(2)).sqrt()
}

/// Domain hand-priors: what a shape/degree pattern usually means.
fn prior_one(cat: usize, f: &NodeFeat) -> f32 {
    let rect = f.kind == 0;
    let round = f.kind == 1;
    let circle = f.kind == 2;
    let diamond = f.kind == 3;
    let tank = f.kind == 4;
    let icon = f.kind == 5;
    let long_thin = f.aspect > 3.4;
    let small = f.size < 0.06;
    let mid = f.size >= 0.06 && f.size < 0.14;
    let large = f.size >= 0.14;
    let src = f.deg_in == 0 && f.deg_out > 0;
    let sink = f.deg_out == 0 && f.deg_in > 0;
    let pass = f.deg_in >= 1 && f.deg_out >= 1;
    let has_text = f.glyphs >= 2;
    let mut s = 0.0f32;
    match cat {
        // ── electrical ──
        0 => s += if src { 1.5 } else { 0.0 } + if large && (rect || round) { 1.0 } else { 0.0 },
        1 => s += if circle && mid { 1.4 } else { 0.0 } + if pass && (rect || round) && mid { 0.9 } else { 0.0 },
        2 => s += if (rect || round) && mid && pass { 1.1 } else { 0.0 } + if small && rect { 0.4 } else { 0.0 },
        3 => s += if long_thin { 2.0 } else { 0.0 },
        4 => s += if circle && small { 1.6 } else { 0.0 } + if sink && circle { 0.3 } else { 0.0 },
        5 => s += if circle && mid && sink { 1.4 } else { 0.0 } + if icon && mid { 0.6 } else { 0.0 },
        6 => s += if rect && large && f.deg_out >= 2 { 1.9 } else { 0.0 },
        7 => s += if circle && large && src { 1.6 } else { 0.0 },
        8 => s += if sink { 1.3 } else { 0.0 } + if small && sink { 0.4 } else { 0.0 },
        9 => s += if diamond || (small && circle) { 0.9 } else { 0.0 },
        // ── piping ──
        10 => s += if tank { 2.2 } else { 0.0 } + if circle && (mid || large) { 1.1 } else { 0.0 },
        11 => s += if circle && small { 0.8 } else { 0.0 } + if icon && pass { 1.3 } else { 0.0 },
        12 => s += if diamond { 2.6 } else { 0.0 } + if icon && small { 1.0 } else { 0.0 },
        13 => s += if (round || rect) && f.aspect > 1.3 { 1.2 } else { 0.0 } + if circle && large { 0.7 } else { 0.0 },
        14 => s += if circle && large { 1.4 } else { 0.0 } + if tank && f.aspect < 0.8 { 0.9 } else { 0.0 },
        15 => s += if circle && small { 1.6 } else { 0.0 } + if sink { 0.7 } else { 0.0 },
        16 => s += if (rect || round) && has_text && f.deg_in + f.deg_out >= 2 { 1.3 } else { 0.0 },
        17 => s += if diamond { 1.4 } else { 0.0 } + if icon && f.aspect < 1.2 { 0.6 } else { 0.0 },
        18 => s += if icon && f.aspect < 1.4 && mid { 1.2 } else { 0.0 },
        19 => s += if long_thin { 1.6 } else { 0.0 },
        // ── logic ──
        20 => s += if src && has_text && (rect || round) { 2.0 } else { 0.0 },
        21 => s += if src && (circle || icon) { 1.6 } else { 0.0 },
        22 => s += if (rect || round) && large && f.deg_in + f.deg_out >= 2 { 2.0 } else { 0.0 },
        23 => s += if (rect || round) && mid && has_text { 1.2 } else { 0.0 },
        24 => s += if (rect || icon) && f.aspect > 1.6 { 0.9 } else { 0.0 },
        25 => s += if diamond { 2.2 } else { 0.0 },
        26 => s += if sink && (rect || round) { 1.8 } else { 0.0 },
        27 => s += if sink && (round || icon) && f.aspect > 1.2 { 1.3 } else { 0.0 },
        28 => s += if icon && small { 1.2 } else { 0.0 },
        29 => s += if small && (rect || circle) && src { 0.9 } else { 0.0 },
        _ => {}
    }
    // small shared signals
    if abs_diff(f.aspect, 1.0) < 0.25 && has_text {
        s += 0.15;
    }
    s
}

fn abs_diff(a: f32, b: f32) -> f32 {
    (a - b).abs()
}

/// Longest-path stage rank (cycles cut by visiting order).
fn stage_ranks(g: &Graph, nn: usize) -> Vec<usize> {
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); nn];
    let mut indeg = vec![0usize; nn];
    let mut seen: HashMap<(usize, usize), ()> = HashMap::new();
    for e in &g.edges {
        if e.a == e.b || seen.contains_key(&(e.a, e.b)) {
            continue;
        }
        seen.insert((e.a, e.b), ());
        adj[e.a].push(e.b);
        indeg[e.b] += 1;
    }
    // break cycles: if Kahn stalls, force-progress by lowest indegree
    let mut rank = vec![0usize; nn];
    let mut indeg2 = indeg.clone();
    let mut queue: Vec<usize> = (0..nn).filter(|&i| indeg2[i] == 0).collect();
    let mut done = 0usize;
    let mut guard = 0usize;
    while done < nn && guard < nn * 4 {
        guard += 1;
        if queue.is_empty() {
            let mut best = usize::MAX;
            let mut bestd = usize::MAX;
            for i in 0..nn {
                if indeg2[i] < bestd && indeg2[i] > 0 {
                    bestd = indeg2[i];
                    best = i;
                }
            }
            if best == usize::MAX {
                break;
            }
            indeg2[best] = 0;
            queue.push(best);
        }
        let i = queue.remove(0);
        done += 1;
        for &j in &adj[i] {
            if indeg2[j] == 0 {
                continue;
            }
            rank[j] = rank[j].max(rank[i] + 1);
            indeg2[j] -= 1;
            if indeg2[j] == 0 {
                queue.push(j);
            }
        }
    }
    for r in rank.iter_mut() {
        *r = (*r).min(6);
    }
    rank
}

/// Re-apply a direction reversal chosen by the user.
pub fn apply_edge_learning(g: &mut Graph, learn: &Learn) {
    if learn.edges.is_empty() {
        return;
    }
    for e in g.edges.iter_mut() {
        let ka = node_key(&g.nodes[e.a], g.w, g.h);
        let kb = node_key(&g.nodes[e.b], g.w, g.h);
        if let Some(&rev) = learn.edges.get(&(ka.clone(), kb.clone())) {
            if rev {
                std::mem::swap(&mut e.a, &mut e.b);
            }
        } else if let Some(&rev) = learn.edges.get(&(kb, ka)) {
            if rev {
                e.dir_known = true;
            }
        }
    }
    let nodes = &mut g.nodes;
    for n in nodes.iter_mut() {
        n.degree_in = 0;
        n.degree_out = 0;
    }
    for e in &g.edges {
        nodes[e.a].degree_out += 1;
        nodes[e.b].degree_in += 1;
    }
}

/// Edge list in a stable textual form (for reports and UI editing).
pub fn edge_summary(g: &Graph, inf: &Inference) -> Vec<String> {
    let mut out = Vec::new();
    for e in &g.edges {
        let a = &g.nodes[e.a];
        let b = &g.nodes[e.b];
        let na = inf.nodes.get(e.a).map(|n| n.label.clone()).unwrap_or_default();
        let nb = inf.nodes.get(e.b).map(|n| n.label.clone()).unwrap_or_default();
        out.push(format!(
            "{} ({}) → {} ({}){}",
            na,
            a.kind.as_str(),
            nb,
            b.kind.as_str(),
            if e.arrow { " [화살표]" } else { "" }
        ));
    }
    out
}

/// Used by tests: average confidence of an inference.
pub fn mean_conf(inf: &Inference) -> f32 {
    inf.avg_conf
}

pub fn edge_count_by_dir(g: &Graph) -> (usize, usize) {
    let arrow = g.edges.iter().filter(|e| e.arrow).count();
    (arrow, g.edges.len() - arrow)
}

pub fn _unused(_: &Edge) {}
