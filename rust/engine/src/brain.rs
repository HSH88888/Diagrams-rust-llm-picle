//! Rust LLM Diagram Brain — 순수 Rust 계통도 판단 뇌 (v1.1.0).
//!
//! v1.0 은 해시 특징 표(Engram)와 손으로 쓴 사전이 판단의 전부였다. v1.1 은
//! `nn.rs` 의 **진짜 Transformer Encoder**(멀티헤드 self-attention · LayerNorm ·
//! GELU FFN · 잔차)가 부품 종류와 연결의 흐름 방향·매체를 판단한다. 가중치는
//! PC 학습기(`dg_train`)가 합성 + 실제 계통도 위상으로 학습해 `assets/brain.bin`
//! 에 넣고, 폰에서는 추론만 한다.
//!
//! 사람이 고친 이름·종류·방향은 그대로 Engram 표와 학습 파일에 남아
//! 다음 추론의 순위에 즉시 더해진다(휴먼 인 더 루프 자기학습).

use crate::color::MEDIUMS;
use crate::graph::{Edge, Graph, Node, ShapeKind};
use crate::nn::{self, Model, Sample, NCAT};
use std::collections::HashMap;
use std::ops::Range;

pub use crate::color::NMED;
pub use crate::nn::NCAT as N_CAT;

pub const N_EXPERTS: usize = 3;

pub const EXPERT_NAMES: [&str; N_EXPERTS] = ["전기·수배전", "배관·설비 P&ID", "제품·로직 블록"];
pub const EXPERT_SHORT: [&str; N_EXPERTS] = ["electrical", "piping", "logic"];

pub struct CatInfo {
    pub name: &'static str,
    pub ko: &'static str,
    pub en: &'static str,
    pub role: &'static str,
    pub expert: usize,
}

const E0: usize = 0; // 전기
const E1: usize = 1; // 배관·설비/HVAC
const E2: usize = 2; // 로직

macro_rules! cat {
    ($name:expr, $ko:expr, $en:expr, $role:expr, $ex:expr) => {
        CatInfo { name: $name, ko: $ko, en: $en, role: $role, expert: $ex }
    };
}

/// 44종 — 전기 10 · 배관/설비·HVAC 24 · 로직 10. (nn::NCAT 와 같아야 한다)
pub const CATS: [CatInfo; NCAT] = [
    // ── 전기·수배전 (0..10) ──
    cat!("source", "수전 인입", "UTILITY IN", "Source", E0),
    cat!("transformer", "변압기", "TRANSFORMER", "Transform", E0),
    cat!("breaker", "차단기", "BREAKER", "Control", E0),
    cat!("busbar", "모선", "BUSBAR", "Transform", E0),
    cat!("meter", "계량기", "METER", "Sink", E0),
    cat!("motor", "전동기", "MOTOR", "Actuator", E0),
    cat!("panel", "배전반", "PANEL", "Transform", E0),
    cat!("generator", "발전기", "GENERATOR", "Source", E0),
    cat!("load", "부하", "LOAD", "Sink", E0),
    cat!("protect", "보호계전기", "RELAY", "Control", E0),
    // ── 배관·설비·HVAC (10..34) ──
    cat!("tank", "저장 탱크", "TANK", "Source", E1),
    cat!("pump", "펌프", "PUMP", "Actuator", E1),
    cat!("valve", "밸브", "VALVE", "Control", E1),
    cat!("hx", "열교환기", "HEAT EXCH", "Transform", E1),
    cat!("vessel", "압력 용기", "VESSEL", "Transform", E1),
    cat!("instrument", "계기", "INSTRUMENT", "Sink", E1),
    cat!("pid_controller", "제어기", "CONTROLLER", "Control", E1),
    cat!("filter", "여과기", "FILTER", "Transform", E1),
    cat!("compressor", "압축기", "COMPRESSOR", "Actuator", E1),
    cat!("piping", "배관", "PIPE RACK", "Transform", E1),
    cat!("cooling_tower", "냉각탑", "COOLING TOWER", "Source", E1),
    cat!("chiller", "냉동기", "CHILLER", "Transform", E1),
    cat!("boiler", "보일러", "BOILER", "Source", E1),
    cat!("ahu", "공조기", "AHU", "Transform", E1),
    cat!("header", "헤더", "HEADER", "Transform", E1),
    cat!("fan", "팬", "FAN", "Actuator", E1),
    cat!("coil", "코일", "COIL", "Transform", E1),
    cat!("room", "실내", "ROOM", "Sink", E1),
    cat!("duct", "덕트", "DUCT", "Transform", E1),
    cat!("hopper", "호퍼", "HOPPER", "Source", E1),
    cat!("silo", "사일로", "SILO", "Transform", E1),
    cat!("blower", "송풍기", "BLOWER", "Actuator", E1),
    cat!("pond", "저수조", "POND", "Source", E1),
    cat!("damper", "댐퍼", "DAMPER", "Control", E1),
    // ── 제품·로직 (34..44) ──
    cat!("input", "입력", "INPUT", "Source", E2),
    cat!("sensor", "센서", "SENSOR", "Source", E2),
    cat!("processor", "처리부", "PROCESSOR", "Transform", E2),
    cat!("logic_controller", "제어기", "CONTROLLER", "Control", E2),
    cat!("memory", "메모리", "MEMORY", "Transform", E2),
    cat!("decision", "판단 분기", "DECISION", "Control", E2),
    cat!("output", "출력", "OUTPUT", "Sink", E2),
    cat!("display", "표시부", "DISPLAY", "Sink", E2),
    cat!("comm", "통신부", "COMMS", "Transform", E2),
    cat!("power", "전원부", "POWER", "Source", E2),
];

pub fn expert_range(e: usize) -> Range<usize> {
    match e {
        0 => 0..10,
        1 => 10..34,
        _ => 34..NCAT,
    }
}

pub fn cat_index(name: &str) -> Option<usize> {
    CATS.iter().position(|c| c.name == name)
}

/// 부품 종류 이름(한글) → 인덱스 (사람 교정 UI 가 보낸 값).
pub fn cat_by_ko(ko: &str) -> Option<usize> {
    CATS.iter().position(|c| c.ko == ko)
}

/* ── 특징 ─────────────────────────────────────────────────────────────── */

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
    pub hue: u8,
    pub sat: f32,
    pub ink: f32,
    pub fill: f32,
    pub area: f32,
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
        hue: n.hue,
        sat: n.sat,
        ink: n.ink_ratio,
        fill: n.fill,
        area: (n.w * n.h) as f32 / (gw * gh).max(1) as f32,
    }
}

fn bucket(v: f32, edges: &[f32]) -> usize {
    edges.iter().filter(|&&e| v > e).count()
}

/// nn::FIN(58) 길이 입력 벡터. 학습기와 추론기가 같은 함수를 쓴다.
pub fn encode_features(f: &NodeFeat) -> [f32; nn::FIN] {
    let mut x = [0.0f32; nn::FIN];
    let mut k = 0usize;
    let mut one = |k: &mut usize, idx: usize, n: usize| {
        if idx < n {
            x[*k + idx] = 1.0;
        }
        *k += n;
    };
    one(&mut k, f.kind as usize, 7);
    one(&mut k, bucket(f.aspect, &[0.6, 0.9, 1.3, 2.2, 3.6]), 5);
    one(&mut k, bucket(f.size, &[0.04, 0.08, 0.14, 0.24, 0.36]), 5);
    one(&mut k, f.deg_in.min(5), 6);
    one(&mut k, f.deg_out.min(5), 6);
    one(&mut k, bucket(f.glyphs as f32, &[0.5, 2.5, 5.5]), 4);
    one(&mut k, bucket(f.hollow, &[0.55, 0.8]), 3);
    one(&mut k, f.hue.min(7) as usize, 8);
    one(&mut k, bucket(f.sat, &[0.12, 0.35]), 3);
    one(&mut k, bucket(f.ink, &[0.1, 0.3]), 3);
    one(&mut k, bucket(f.fill, &[0.15, 0.45]), 3);
    one(&mut k, bucket(f.area, &[0.01, 0.05]), 3);
    x[k] = f.nx;
    x[k + 1] = f.ny;
    x
}

/// Engram 특징 해시 (사람 교정이 붙는 자리; v1.1 에서도 유지).
pub fn features(f: &NodeFeat) -> Vec<u64> {
    let mut out = Vec::with_capacity(8);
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
    push(8, (f.deg_in + f.deg_out).min(7) as u8, f.hue);
    out
}

/// 같은 자리·같은 크기의 노드를 다시 찾기 위한 키.
pub fn node_key(n: &Node, gw: usize, gh: usize) -> String {
    let cx = (n.cx() / gw.max(1) as f32 * 3.0).floor().min(2.0) as i32;
    let cy = (n.cy() / gh.max(1) as f32 * 3.0).floor().min(2.0) as i32;
    let s = bucket((n.w.min(n.h) as f32) / gh.max(1) as f32, &[0.05, 0.09, 0.15, 0.25, 0.4]);
    format!("x{}y{}s{}", cx, cy, s)
}

/* ── 사람 교정 학습 ───────────────────────────────────────────────────── */

pub struct Learn {
    pub path: String,
    pub labels: HashMap<String, String>,
    pub cats: HashMap<String, String>,
    pub edges: HashMap<(String, String), bool>,
    pub mediums: HashMap<(String, String), String>,
    pub lines: usize,
}

impl Learn {
    pub fn load(path: &str) -> Learn {
        let mut l = Learn {
            path: path.to_string(),
            labels: HashMap::new(),
            cats: HashMap::new(),
            edges: HashMap::new(),
            mediums: HashMap::new(),
            lines: 0,
        };
        if let Ok(text) = std::fs::read_to_string(path) {
            for line in text.lines() {
                if l.apply(line) {
                    l.lines += 1;
                }
            }
        }
        l
    }

    fn apply(&mut self, line: &str) -> bool {
        let parts: Vec<&str> = line.split('\t').collect();
        if parts.len() < 3 {
            return false;
        }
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
            "medium" if parts.len() >= 5 => {
                self.mediums.insert((parts[2].to_string(), parts[3].to_string()), parts[4].to_string());
            }
            _ => return false,
        }
        true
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
        if ok && self.apply(line) {
            self.lines += 1;
        }
        ok
    }
}

/* ── 추론 ─────────────────────────────────────────────────────────────── */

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
    /// v2.0.0 — 비전(Qwen3.5-4B)이 확인한 부품인가 (0 아니오 · 1 예)
    pub vis: u8,
}

#[derive(Clone, Debug)]
pub struct EdgeInfer {
    pub medium: usize,
    pub medium_conf: f32,
    pub dir_conf: f32,
    pub dir_known: bool,
    pub loop_id: usize,
}

#[derive(Clone, Debug)]
pub struct Inference {
    pub nodes: Vec<NodeInfer>,
    pub edges: Vec<EdgeInfer>,
    pub expert: usize,
    pub expert_conf: f32,
    pub expert_mix: [f32; N_EXPERTS],
    pub stage_order: Vec<usize>,
    pub notes: Vec<String>,
    pub avg_conf: f32,
    pub model_loaded: bool,
    pub model_params: usize,
}

pub struct Brain {
    pub engram: HashMap<u64, [f32; NCAT]>,
    pub learn: Learn,
    model: Option<Model>,
}

/// 학습된 Transformer 가중치 (dg_train 이 만든다).
static BRAIN_BIN: &[u8] = include_bytes!("../assets/brain.bin");

impl Brain {
    pub fn new(learn_path: &str) -> Brain {
        let model = Model::load(BRAIN_BIN);
        Brain { engram: HashMap::new(), learn: Learn::load(learn_path), model }
    }

    pub fn teach(&mut self, kind: &str, key: &str, value: &str) -> bool {
        let line = match kind {
            "label" => format!("label\t{}\t{}", key, value.replace('\t', " ")),
            "cat" => format!("cat\t{}\t{}", key, value),
            _ => format!("{}\t{}", kind, value),
        };
        self.learn.append(&line)
    }

    pub fn infer(&self, g: &Graph) -> Inference {
        let nnodes = g.nodes.len();
        let mut feats: Vec<NodeFeat> = Vec::with_capacity(nnodes);
        let mut keys: Vec<String> = Vec::with_capacity(nnodes);
        for n in &g.nodes {
            feats.push(node_feat(n, g.w, g.h));
            keys.push(node_key(n, g.w, g.h));
        }
        let mix = match g.hint {
            Some(e) => {
                let mut m = [0.02f32; N_EXPERTS];
                m[e] = 0.96;
                m
            }
            None => self.gate(g, &feats),
        };
        let expert = (0..N_EXPERTS).max_by(|&a, &b| mix[a].partial_cmp(&mix[b]).unwrap()).unwrap_or(1);

        // ── Transformer 입력 구성 ──
        let encoded: Vec<[f32; nn::FIN]> = feats.iter().map(encode_features).collect();
        let nx: Vec<f32> = feats.iter().map(|f| f.nx).collect();
        let ny: Vec<f32> = feats.iter().map(|f| f.ny).collect();
        let mut adj: Vec<(usize, usize)> = Vec::new();
        for e in &g.edges {
            if e.a != e.b {
                adj.push((e.a, e.b));
            }
        }
        let mut edge_geom: Vec<(usize, usize, [f32; nn::EDGE_GEOM])> = Vec::new();
        for e in &g.edges {
            let a = &g.nodes[e.a];
            let b = &g.nodes[e.b];
            let mut geom = [0.0f32; nn::EDGE_GEOM];
            geom[0] = (b.cx() - a.cx()) / g.w.max(1) as f32;
            geom[1] = (b.cy() - a.cy()) / g.h.max(1) as f32;
            let diag = ((g.w * g.w + g.h * g.h) as f32).sqrt().max(1.0);
            geom[2] = (((b.cx() - a.cx()).powi(2) + (b.cy() - a.cy()).powi(2)).sqrt()) / diag;
            geom[3] = if e.arrow { 1.0 } else { 0.0 };
            geom[4 + crate::color::hue_bucket(e.color) as usize] = 1.0;
            edge_geom.push((e.a, e.b, geom));
        }
        let sample = Sample { feat: &encoded, nx: &nx, ny: &ny, adj: &adj, edges: &edge_geom };

        let mut logits: Vec<[f32; NCAT]> = vec![[0.0; NCAT]; nnodes];
        let mut edge_dir = vec![0.5f32; g.edges.len()];
        let mut edge_med: Vec<[f32; NMED]> = vec![[0.0; NMED]; g.edges.len()];
        let mut model_loaded = false;
        let mut model_params = 0usize;
        if let Some(m) = &self.model {
            model_loaded = true;
            model_params = m.param_count();
            let c1 = m.forward(&sample, None);
            let p1 = m.node_probs(&c1);
            let prior = Model::neighbor_prior(&sample, &p1);
            let c2 = m.forward(&sample, Some(&prior));
            let p2 = m.node_probs(&c2);
            for i in 0..nnodes {
                for cat in 0..NCAT {
                    // 확률 → 로짓 (문맥 패스 우선, 1차 패스도 조금)
                    let p = 0.72 * p2[i][cat] + 0.28 * p1[i][cat];
                    logits[i][cat] = (p.max(1e-5)).ln();
                }
            }
            for (k, lg) in c2.edge_logits.iter().enumerate() {
                edge_dir[k] = nn::sigmoid(lg[0]);
                for m2 in 0..NMED {
                    edge_med[k][m2] = lg[1 + m2];
                }
            }
        }

        // ── 모양 사전 + Engram + 사람 교정 ──
        let stages = stage_ranks(g, nnodes);
        let max_stage = stages.iter().cloned().max().unwrap_or(0);
        let doms = expert_range(expert);
        let mut scores: Vec<[f32; NCAT]> = logits;
        for i in 0..nnodes {
            let f = feats[i];
            for cat in doms.clone() {
                scores[i][cat] = scores[i][cat] * 1.35 + 1.0 * prior_score(cat, &f) + 4.2 * rule_bonus(cat, &f);
            }
            // 영역 밖 종류는 후보에서 뺀다(전기 도면에 '보일러'가 나오지 않게)
            for cat in 0..NCAT {
                if !doms.contains(&cat) {
                    scores[i][cat] -= 12.0;
                }
            }
            for h in features(&f) {
                if let Some(row) = self.engram.get(&h) {
                    for cat in doms.clone() {
                        scores[i][cat] += row[cat];
                    }
                }
            }
            if let Some(cat_name) = self.learn.cats.get(&keys[i]) {
                if let Some(c) = cat_index(cat_name).or_else(|| cat_by_ko(cat_name)) {
                    scores[i][c] += 8.0;
                }
            }
            // 위상(단계) 기반 보정
            let src = f.deg_in == 0 && f.deg_out > 0;
            let sink = f.deg_out == 0 && f.deg_in > 0;
            for cat in doms.clone() {
                let role = CATS[cat].role;
                if src && role == "Source" {
                    scores[i][cat] += 0.7;
                }
                if sink && role == "Sink" {
                    scores[i][cat] += 0.6;
                }
                if max_stage >= 2 && stages[i] == 0 && (role == "Source" || role == "Actuator") {
                    scores[i][cat] += 0.4;
                }
                if max_stage >= 2 && stages[i] == max_stage && role == "Sink" {
                    scores[i][cat] += 0.4;
                }
            }
        }

        // ── 영역별 그래프 추론 (전기: 소스→변압기→차단기→모선→부하) ──
        if expert == 0 {
            let find = |name: &str| cat_index(name).unwrap();
            let busbars: Vec<usize> = (0..nnodes)
                .filter(|&i| feats[i].aspect >= 3.4 && feats[i].size > 0.015)
                .collect();
            for &bus in &busbars {
                scores[bus][find("busbar")] += 4.0;
            }
            let srcs: Vec<usize> = (0..nnodes).filter(|&i| feats[i].deg_in == 0 && feats[i].deg_out > 0).collect();
            for &src in &srcs {
                scores[src][find("source")] += 3.0;
            }
            // 소스 바로 뒤 통과 노드는 변압기
            for e in &g.edges {
                let (a, b) = (e.a, e.b);
                for &src in &srcs {
                    let other = if a == src { Some(b) } else if b == src { Some(a) } else { None };
                    if let Some(o) = other {
                        if feats[o].aspect < 3.0 {
                            scores[o][find("transformer")] += 2.4;
                        }
                    }
                }
                // 모선에 매달린 통과 노드는 차단기, 끝 노드는 부하
                for &bus in &busbars {
                    let other = if a == bus { Some(b) } else if b == bus { Some(a) } else { None };
                    if let Some(o) = other {
                        if feats[o].aspect < 3.4 {
                            if feats[o].deg_in > 0 && feats[o].deg_out > 0 {
                                scores[o][find("breaker")] += 2.2;
                            } else if feats[o].deg_in > 0 && feats[o].deg_out == 0 {
                                scores[o][find("load")] += 1.8;
                            } else if feats[o].deg_out > 0 && feats[o].deg_in == 0 {
                                scores[o][find("panel")] += 2.0;
                            }
                        }
                    }
                }
            }
            // 소스가 여럿인 발전기/수전 구분: 첫 단계 큰 원·사각은 수전 인입
        }
        if expert == 2 {
            let find = |name: &str| cat_index(name).unwrap();
            for i in 0..nnodes {
                if feats[i].deg_in == 0 && feats[i].deg_out > 0 {
                    scores[i][find("input")] += 2.2;
                }
                if feats[i].deg_out == 0 && feats[i].deg_in > 0 {
                    scores[i][find("output")] += 1.8;
                }
                if feats[i].kind == 3 {
                    scores[i][find("decision")] += 2.6;
                }
            }
        }

        // ── 고르기: 종류·이름·무대 ──
        let mut infer_nodes: Vec<NodeInfer> = Vec::with_capacity(nnodes);
        let mut used: HashMap<&'static str, usize> = HashMap::new();
        let mut sum_conf = 0.0f32;
        for i in 0..nnodes {
            let mut best = doms.start;
            for cat in doms.clone() {
                if scores[i][cat] > scores[i][best] {
                    best = cat;
                }
            }
            let mut srt: Vec<(usize, f32)> = doms.clone().map(|c| (c, scores[i][c])).collect();
            srt.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
            let probs = softmax_range(&scores[i], &doms);
            let top1 = probs[0].1;
            let top2 = probs.get(1).map(|x| x.1).unwrap_or(0.0);
            let conf = (0.42 + (top1 - top2) * 1.1 + top1 * 0.32).clamp(0.3, 0.98);
            sum_conf += conf;
            let mut label = CATS[best].ko.to_string();
            if let Some(l) = self.learn.labels.get(&keys[i]) {
                label = l.clone();
            } else {
                let n = used.entry(CATS[best].ko).or_insert(0);
                *n += 1;
                if *n > 1 {
                    label = format!("{} {}", label, *n);
                }
            }
            infer_nodes.push(NodeInfer {
                node: i,
                category: best,
                label,
                role: CATS[best].role,
                stage: stages[i],
                conf,
                top: srt.into_iter().take(3).map(|(c, s)| {
                    let p = softmax_range(&scores[i], &doms);
                    let pp = p.iter().find(|(cc, _)| *cc == c).map(|x| x.1).unwrap_or(0.0);
                    (c, pp)
                }).collect(),
                expert,
                vis: 0,
            });
        }
        let mut order: Vec<usize> = (0..nnodes).collect();
        order.sort_by_key(|&i| (infer_nodes[i].stage, g.nodes[i].cx() as i32));

        // ── 연결: 방향·매체 ──
        let color_diagram = g.nodes.iter().filter(|n| n.sat > 0.18).count() * 3 >= g.nodes.len().max(1)
            || g.edges.iter().filter(|e| crate::color::chroma(e.color) > 0.12).count() * 3 >= g.edges.len().max(1);
        let sat_thr = if color_diagram { 0.05 } else { 0.25 };
        let has_cooling = infer_nodes.iter().any(|n| CATS[n.category].name == "cooling_tower");
        // 갈색 선이 많은 도면은 회(ash) 계통 — 부품 이름이 틀려도 색이 알려 준다
        let brown_edges = g.edges.iter().filter(|e| crate::color::hue_bucket(e.color) == 1 && crate::color::chroma(e.color) > 0.06).count();
        let red_edges = g.edges.iter().filter(|e| crate::color::hue_bucket(e.color) == 0 && crate::color::chroma(e.color) > 0.10).count();
        let has_ash = infer_nodes.iter().any(|n| matches!(CATS[n.category].name, "hopper" | "silo" | "blower" | "pond"))
            || (brown_edges >= 3 && brown_edges > red_edges * 2);
        let mut infer_edges: Vec<EdgeInfer> = Vec::with_capacity(g.edges.len());
        for (k, e) in g.edges.iter().enumerate() {
            // 색이 뚜렷한 도면은 선 색이 매체를 정한다(사용자가 색으로 계통을 읽는다).
            // 흑백 도면만 Transformer 의 매체 판단을 쓴다.
            let sat = crate::color::chroma(e.color);
            let hue = crate::color::hue_bucket(e.color);
            let mut forced: Option<usize> = None;
            if sat > sat_thr && hue != 7 {
                forced = Some(match hue {
                    0 => 2,
                    1 => {
                        if has_ash {
                            8
                        } else {
                            3
                        }
                    }
                    2 => 9,
                    3 => 4,
                    4 => 1,
                    5 => {
                        if has_cooling {
                            0
                        } else {
                            9
                        }
                    }
                    6 => 5,
                    _ => 10,
                });
            } else if sat > sat_thr && hue == 7 && sat > 0.05 {
                forced = Some(10);
            }
            let mut med_scores = {
                let mut pv = edge_med[k];
                let mx = pv.iter().cloned().fold(f32::MIN, f32::max);
                let mut sum = 0.0f32;
                for v in pv.iter_mut() {
                    *v = (*v - mx).exp();
                    sum += *v;
                }
                let mut out = [0.0f32; NMED];
                for m in 0..NMED {
                    out[m] = (pv[m] / sum.max(1e-9)).max(1e-6).ln();
                }
                out
            };
            if let Some(t) = forced {
                med_scores[t] += 9.0;
            } else if expert == 1 {
                // 흑백 도면: 양 끝 부품이 매체를 알려 준다 (구조 사전)
                if let Some(m) = structural_medium(&CATS[infer_nodes[e.a].category].name, &CATS[infer_nodes[e.b].category].name) {
                    med_scores[m] += 2.6;
                }
            }
            let mut mi = 0usize;
            for m in 0..NMED {
                if med_scores[m] > med_scores[mi] {
                    mi = m;
                }
            }
            let mut ss = med_scores;
            nn_softmax(&mut ss);
            let midway = NMED;
            let class_scores: Vec<(usize, f32)> = (0..midway).map(|m| (m, ss[m])).collect();
            let mut sorted = class_scores.clone();
            sorted.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
            let mtop1 = sorted[0].1;
            let mtop2 = sorted.get(1).map(|x| x.1).unwrap_or(0.0);
            let _ = mi;
            let mi = sorted[0].0;
            // 전기·로직 도면의 선은 전력·제어 (색이 있어도 매체는 하나)
            let mi = if expert != 1 { 7 } else { mi };
            let p = edge_dir[k];
            let dir_conf = if e.dir_known { 1.0 } else { (p - 0.5).abs() * 2.0 };
            infer_edges.push(EdgeInfer {
                medium: mi,
                medium_conf: (mtop1 - mtop2).clamp(0.0, 1.0) * 0.6 + mtop1 * 0.4,
                dir_conf,
                dir_known: e.dir_known,
                loop_id: 0,
            });
        }

        let mut notes: Vec<String> = Vec::new();
        notes.push(format!("전문가: {} (신뢰 {:.0}%)", EXPERT_NAMES[expert], mix[expert] * 100.0));
        notes.push(format!("노드 {}개 · 연결 {}개", nnodes, g.edges.len()));
        if model_loaded {
            notes.push(format!("Transformer 추론 · 파라미터 {}개", model_params));
        } else {
            notes.push("Transformer 가중치를 읽지 못해 사전 판단으로 대체".to_string());
        }
        if self.learn.lines > 0 {
            notes.push(format!("사람 교정 {}건 반영", self.learn.lines));
        }
        if g.stats.text_regions > 0 {
            notes.push(format!("글자 영역 {}곳을 라벨로 분리", g.stats.text_regions));
        }

        Inference {
            nodes: infer_nodes,
            edges: infer_edges,
            expert,
            expert_conf: mix[expert],
            expert_mix: mix,
            stage_order: order,
            notes,
            avg_conf: sum_conf / nnodes.max(1) as f32,
            model_loaded,
            model_params,
        }
    }

    fn gate(&self, g: &Graph, feats: &[NodeFeat]) -> [f32; N_EXPERTS] {
        let n = g.nodes.len().max(1) as f32;
        let mut m = [0f32; N_EXPERTS];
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
                deg_sum += if dx > dy * 2.0 { 1.0 } else { -0.1 };
            }
        }
        let horiz = deg_sum / g.edges.len().max(1) as f32;
        let tall = feats.iter().filter(|f| f.aspect < 0.8).count() as f32 / n;
        let labels = feats.iter().filter(|f| f.glyphs >= 2).count() as f32 / n;
        m[0] = 0.20 + bus * 3.2 + circles * 1.1 + horiz * 0.5 + tall * 0.7 - labels * 0.4;
        m[1] = 0.34 + tanks * 2.6 + diamonds * 1.7 + circles * 1.3 + icons * 1.1 + tall * 0.5;
        m[2] = 0.30 + rects * 1.5 + horiz * 0.9 - bus * 1.4 - circles * 0.9 + labels * 0.5;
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
}

fn softmax_range(s: &[f32; NCAT], doms: &Range<usize>) -> Vec<(usize, f32)> {
    let mx = doms.clone().map(|c| s[c]).fold(f32::MIN, f32::max);
    let mut sum = 0.0;
    let mut out: Vec<(usize, f32)> = Vec::new();
    for c in doms.clone() {
        let e = (s[c] - mx).exp();
        sum += e;
        out.push((c, e));
    }
    for v in out.iter_mut() {
        v.1 /= sum.max(1e-9);
    }
    out.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
    out
}

fn nn_softmax(v: &mut [f32; NMED]) {
    let mx = v.iter().cloned().fold(f32::MIN, f32::max);
    let mut s = 0.0;
    for x in v.iter_mut() {
        *x = (*x - mx).exp();
        s += *x;
    }
    for x in v.iter_mut() {
        *x /= s.max(1e-9);
    }
}

/// 모양·차수 기반의 작은 사전 (Transformer 를 돕는 정도).
fn prior_score(cat: usize, f: &NodeFeat) -> f32 {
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
    match CATS[cat].name {
        // 전기
        "source" => {
            if src {
                1.3
            } else {
                0.0
            }
        }
        "transformer" => {
            if (circle || round || rect) && mid && pass {
                0.9
            } else {
                0.0
            }
        }
        "breaker" => {
            if (rect || round) && mid && pass {
                1.0
            } else {
                0.0
            }
        }
        "busbar" => {
            if long_thin {
                2.0
            } else {
                0.0
            }
        }
        "meter" => {
            if circle && small {
                1.2
            } else {
                0.0
            }
        }
        "motor" => {
            if circle && mid {
                1.1
            } else {
                0.0
            }
        }
        "panel" => {
            if rect && large && f.deg_out >= 2 {
                1.5
            } else {
                0.0
            }
        }
        "generator" => {
            if circle && large && src {
                1.3
            } else {
                0.0
            }
        }
        "load" => {
            if sink {
                1.1
            } else {
                0.0
            }
        }
        "protect" => {
            if diamond || (small && circle) {
                0.8
            } else {
                0.0
            }
        }
        // 배관·설비
        "tank" => {
            if tank {
                1.6
            } else if (round || rect) && large && f.aspect > 1.2 {
                0.6
            } else {
                0.0
            }
        }
        "pump" => {
            if circle && (small || mid) && f.deg_in + f.deg_out >= 1 {
                1.4
            } else if icon && pass && f.aspect < 1.4 {
                0.5
            } else {
                0.0
            }
        }
        "valve" => {
            if diamond {
                2.2
            } else if icon && small {
                0.9
            } else {
                0.0
            }
        }
        "hx" => {
            if (round || rect) && f.aspect > 1.3 && (mid || large) {
                1.0
            } else {
                0.0
            }
        }
        "vessel" => {
            if tank && f.aspect >= 0.55 && f.aspect <= 1.4 {
                0.8
            } else {
                0.0
            }
        }
        "instrument" => {
            if circle && small && f.deg_in + f.deg_out <= 1 {
                1.6
            } else if circle && small && sink {
                0.8
            } else {
                0.0
            }
        }
        "pid_controller" => {
            if (rect || round) && has_text && pass {
                1.0
            } else {
                0.0
            }
        }
        "filter" => {
            if (rect || round) && f.aspect > 1.6 && f.aspect < 3.4 {
                0.8
            } else {
                0.0
            }
        }
        "compressor" => {
            if icon && mid {
                0.9
            } else {
                0.0
            }
        }
        "piping" => {
            if long_thin {
                1.2
            } else {
                0.0
            }
        }
        "cooling_tower" => {
            if tank && f.aspect < 1.4 && (mid || large) {
                1.0 + if f.ny < 0.45 { 0.8 } else { 0.0 }
            } else {
                0.0
            }
        }
        "chiller" => {
            if (rect || round) && f.aspect > 1.15 && (large || f.area > 0.03) && pass {
                1.0 + if f.ny > 0.5 { 0.6 } else { 0.0 }
            } else {
                0.0
            }
        }
        "boiler" => {
            if (tank || round) && f.aspect > 0.8 && (mid || large) && src {
                1.1
            } else {
                0.0
            }
        }
        "ahu" => {
            if (rect || round) && f.area > 0.025 && f.aspect > 1.4 && f.aspect < 4.5 && f.deg_in + f.deg_out >= 3 {
                1.8
            } else if (rect || round) && f.area > 0.05 && f.aspect > 1.4 {
                1.0
            } else {
                0.0
            }
        }
        "header" => {
            if long_thin && f.deg_in + f.deg_out >= 3 {
                1.8
            } else if long_thin && f.aspect > 2.2 {
                0.8
            } else {
                0.0
            }
        }
        "fan" => {
            if circle && f.size < 0.075 && f.deg_in + f.deg_out >= 1 && f.glyphs == 0 {
                1.3
            } else if icon && small {
                0.4
            } else {
                0.0
            }
        }
        "coil" => {
            if (rect || round) && f.aspect > 1.4 && f.aspect < 3.0 {
                0.6
            } else {
                0.0
            }
        }
        "room" => {
            if rect && f.area > 0.03 && f.aspect > 1.0 && f.aspect < 2.6 && sink {
                1.8
            } else if rect && f.area > 0.06 && f.aspect > 1.0 && f.aspect < 2.6 {
                1.0
            } else {
                0.0
            }
        }
        "duct" => {
            if (rect || round) && long_thin {
                0.9
            } else {
                0.0
            }
        }
        "hopper" => {
            if tank && f.aspect >= 0.6 && f.aspect <= 1.4 && src {
                1.3
            } else {
                0.0
            }
        }
        "silo" => {
            if tank && large && f.aspect < 1.0 {
                1.2
            } else {
                0.0
            }
        }
        "blower" => {
            if circle && (small || mid) && pass {
                1.2
            } else {
                0.0
            }
        }
        "pond" => {
            if tank && f.aspect > 1.6 {
                1.3
            } else {
                0.0
            }
        }
        "damper" => {
            if diamond && f.aspect > 1.5 {
                1.4
            } else {
                0.0
            }
        }
        // 로직
        "input" => {
            if src && has_text && (rect || round) {
                1.6
            } else {
                0.0
            }
        }
        "sensor" => {
            if src && (circle || icon) {
                1.3
            } else {
                0.0
            }
        }
        "processor" => {
            if (rect || round) && large && f.deg_in + f.deg_out >= 2 {
                1.6
            } else {
                0.0
            }
        }
        "logic_controller" => {
            if (rect || round) && mid && has_text {
                1.0
            } else {
                0.0
            }
        }
        "memory" => {
            if (rect || icon) && f.aspect > 1.6 {
                0.7
            } else {
                0.0
            }
        }
        "decision" => {
            if diamond {
                2.0
            } else {
                0.0
            }
        }
        "output" => {
            if sink && (rect || round) {
                1.5
            } else {
                0.0
            }
        }
        "display" => {
            if sink && (round || icon) && f.aspect > 1.2 {
                1.1
            } else {
                0.0
            }
        }
        "comm" => {
            if icon && small {
                1.0
            } else {
                0.0
            }
        }
        "power" => {
            if small && (rect || circle) && src {
                0.8
            } else {
                0.0
            }
        }
        _ => 0.0,
    }
}

/// 배관 양 끝 부품 종류 → 매체 (도면 관례). 색이 없는 도면에서 쓴다.
fn structural_medium(a: &str, b: &str) -> Option<usize> {
    let pair = |x: &str, y: &str| (a == x && b == y) || (a == y && b == x);
    let any = |x: &str| a == x || b == x;
    if any("cooling_tower") {
        return Some(0); // 냉각수
    }
    if pair("boiler", "hx") || pair("boiler", "header") || pair("boiler", "valve") || pair("boiler", "tank") {
        return Some(2); // 증기
    }
    if pair("hx", "tank") || pair("hx", "pump") {
        return Some(3); // 응축수
    }
    if any("chiller") {
        return Some(if any("ahu") || any("coil") { 1 } else { 0 });
    }
    if any("coil") || any("ahu") || any("duct") || any("fan") || any("damper") {
        return Some(if any("room") { 5 } else { 4 });
    }
    if any("room") {
        return Some(5); // 환기
    }
    if any("hopper") || any("silo") || any("blower") {
        return Some(8); // 회
    }
    if any("header") || any("pump") || any("tank") {
        return Some(9); // 용수
    }
    None
}

/// 구조 규칙 — 모양·차수·위치가 분명한 경우의 강한 보정.
/// (Transformer 가 애매해도 '작은 원 + 연결 1개 = 계기', '길고 얇은 상자 + 많은 연결 = 헤더'처럼
///  도면 관례가 분명한 것은 규칙이 마무리한다.)
fn rule_bonus(cat: usize, f: &NodeFeat) -> f32 {
    let rect = f.kind == 0;
    let round = f.kind == 1;
    let circle = f.kind == 2;
    let diamond = f.kind == 3;
    let tank = f.kind == 4;
    let icon = f.kind == 5;
    let deg = f.deg_in + f.deg_out;
    let long_thin = f.aspect > 3.2;
    match CATS[cat].name {
        "instrument" if circle && f.size < 0.055 && deg <= 1 => 1.2,
        "pump" if (circle || icon) && f.size < 0.085 && f.aspect < 1.5 && f.aspect > 0.6 && deg >= 1 => 1.2,
        "pump" if f.aspect < 0.62 || f.aspect > 1.7 => -2.4,
        "fan" if f.aspect < 0.6 => -1.2,
        "instrument" if !circle => -1.6,
        "fan" if circle && f.size < 0.075 && deg >= 1 && f.glyphs == 0 => 0.9,
        "valve" if diamond && f.size < 0.07 && deg >= 2 => 1.2,
        "damper" if diamond && f.aspect > 1.3 && deg >= 2 => 0.8,
        "header" if rect && long_thin && deg >= 3 => 1.4,
        "duct" if rect && long_thin && deg == 2 => 0.6,
        "ahu" if f.area > 0.018 && f.aspect > 1.05 && f.aspect < 4.8 && deg >= 3 => 1.6,
        "room" if (rect || round) && f.area > 0.015 && f.aspect > 1.0 && f.aspect < 2.8 && deg <= 2 => 1.3,
        "cooling_tower" if (tank || rect || round) && f.aspect > 0.75 && f.aspect < 1.5 && f.ny < 0.5 && deg <= 2 => 1.6,
        "chiller" if (rect || round) && f.area > 0.008 && f.aspect > 1.1 && f.ny > 0.42 && deg >= 2 => 1.4,
        "boiler" if (tank || round) && f.ny > 0.55 && f.aspect > 1.0 && deg >= 2 => 0.8,
        "hopper" if tank && f.ny < 0.45 && f.aspect >= 0.7 && f.aspect <= 1.35 => 0.9,
        "silo" if tank && f.area > 0.012 && f.aspect < 1.0 => 1.0,
        "pond" if tank && f.aspect > 1.6 && f.ny > 0.6 => 1.0,
        "filter" if (rect || round) && f.aspect > 1.6 && f.aspect < 3.2 && f.area < 0.02 => 0.6,
        "hx" if (rect || round) && f.area > 0.02 && f.area < 0.12 && deg >= 2 && f.aspect < 3.2 => 0.5,
        "tank" if tank && f.aspect > 1.1 && deg >= 1 => 0.5,
        "busbar" if long_thin && f.size < 0.05 => 1.2,
        "meter" if circle && f.size < 0.04 && deg <= 1 => 0.6,
        _ => 0.0,
    }
}

/// 사람이 뒤집은 방향을 다시 적용한다 (+ 매체 교정).
pub fn apply_edge_learning(g: &mut Graph, learn: &Learn) {
    if !learn.edges.is_empty() {
        for e in g.edges.iter_mut() {
            let ka = node_key(&g.nodes[e.a], g.w, g.h);
            let kb = node_key(&g.nodes[e.b], g.w, g.h);
            if let Some(&rev) = learn.edges.get(&(ka.clone(), kb.clone())) {
                if rev {
                    std::mem::swap(&mut e.a, &mut e.b);
                    e.pts.reverse();
                    e.dir_known = true;
                }
            } else if let Some(&rev) = learn.edges.get(&(kb, ka)) {
                if rev {
                    e.dir_known = true;
                }
            }
        }
    }
    let nodes = &mut g.nodes;
    for n in nodes.iter_mut() {
        n.degree_in = 0;
        n.degree_out = 0;
    }
    for e in g.edges.iter() {
        nodes[e.a].degree_out += 1;
        nodes[e.b].degree_in += 1;
    }
}

/// 화면·리포트용 연결 설명.
pub fn edge_summary(g: &Graph, inf: &Inference) -> Vec<String> {
    let mut out = Vec::new();
    for (k, e) in g.edges.iter().enumerate() {
        let na = inf.nodes.get(e.a).map(|n| n.label.clone()).unwrap_or_default();
        let nb = inf.nodes.get(e.b).map(|n| n.label.clone()).unwrap_or_default();
        let med = inf.edges.get(k).map(|x| MEDIUMS[x.medium].ko).unwrap_or("미상");
        out.push(format!("{} → {} · {}{}", na, nb, med, if e.arrow { " [화살표]" } else { "" }));
    }
    out
}

pub fn mean_conf(inf: &Inference) -> f32 {
    inf.avg_conf
}

pub fn edge_count_by_dir(g: &Graph) -> (usize, usize) {
    let arrow = g.edges.iter().filter(|e| e.arrow).count();
    (arrow, g.edges.len() - arrow)
}

pub fn _unused(_: &Edge) {}

/// 가장 긴 경로 무대(단계) 순위 — 사이클은 방문 순서로 끊는다.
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
