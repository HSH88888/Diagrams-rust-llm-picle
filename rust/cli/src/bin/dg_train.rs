//! dg_train — Transformer 판단 뇌의 오프라인 학습기 (PC, 순수 Rust std).
//!
//! 합성 계통도 위상(전기 수배전 · 배관/HVAC · 회처리 P&ID · 로직 블록)을 수만 개
//! 만들어, 그래프 추출기가 실제로 내놓는 특징(모양·비율·크기·차수·글자수·색·위치)과
//! 같은 형태로 학습한다. 학습된 가중치는 `rust/engine/assets/brain.bin` 에 저장되고
//! 엔진에 include_bytes! 로 박힌다.
//!
//!   cargo run -p diagram-brain-cli --release --bin dg_train -- [steps]
//!
//! 사람이 라벨을 붙이지 않아도, 부품의 모양·연결 구조·매체 색이 곧 정답인
//! 합성 도면에서 Transformer 가 "이 모양은 펌프, 이 색은 냉각수"를 배운다.

use diagrams_engine::brain::{cat_index, encode_features, NodeFeat, CATS};
use diagrams_engine::color::{hue_bucket, MEDIUMS, NMED};
use diagrams_engine::nn::{self, Model, Rng, Sample, EDGE_GEOM, NCAT, NMED as NNMED};
use std::io::Write;

const UNKNOWN: usize = NMED - 1;

/* ── 부품별 특징 분포 (실제 추출기가 내놓는 모양) ────────────────────── */

struct Spec {
    kinds: &'static [u8],
    aspect: (f32, f32),
    size: (f32, f32),
    glyphs: (f32, f32),
    deg: (usize, usize),
    hue: &'static [u8],
}

fn spec(name: &str) -> Spec {
    // kind: 0 Rect 1 Rounded 2 Circle 3 Diamond 4 Tank 5 Icon
    match name {
        // ── 전기 ──
        "source" => Spec { kinds: &[0, 1], aspect: (1.2, 2.6), size: (0.09, 0.20), glyphs: (1.0, 3.0), deg: (0, 1), hue: &[1, 2, 7] },
        "transformer" => Spec { kinds: &[2, 1, 0], aspect: (0.8, 1.5), size: (0.06, 0.12), glyphs: (1.0, 3.0), deg: (1, 3), hue: &[5, 7] },
        "breaker" => Spec { kinds: &[0, 1], aspect: (0.8, 2.2), size: (0.04, 0.10), glyphs: (1.0, 3.0), deg: (1, 3), hue: &[0, 7] },
        "busbar" => Spec { kinds: &[0, 4], aspect: (4.0, 9.0), size: (0.01, 0.04), glyphs: (0.0, 2.0), deg: (2, 8), hue: &[7, 1] },
        "meter" => Spec { kinds: &[2], aspect: (0.8, 1.2), size: (0.02, 0.045), glyphs: (1.0, 2.0), deg: (0, 1), hue: &[7, 0] },
        "motor" => Spec { kinds: &[2, 5], aspect: (0.7, 1.4), size: (0.05, 0.11), glyphs: (1.0, 3.0), deg: (1, 2), hue: &[7, 6] },
        "panel" => Spec { kinds: &[0], aspect: (1.2, 3.0), size: (0.10, 0.22), glyphs: (1.0, 4.0), deg: (2, 6), hue: &[7, 4] },
        "generator" => Spec { kinds: &[2, 5], aspect: (0.8, 1.4), size: (0.10, 0.20), glyphs: (1.0, 3.0), deg: (0, 1), hue: &[3, 7] },
        "load" => Spec { kinds: &[0, 2, 1], aspect: (0.8, 2.4), size: (0.03, 0.09), glyphs: (0.0, 2.0), deg: (1, 1), hue: &[7, 1] },
        "protect" => Spec { kinds: &[3, 2], aspect: (0.8, 1.6), size: (0.02, 0.05), glyphs: (0.0, 2.0), deg: (1, 2), hue: &[0, 7] },
        // ── 배관·HVAC ──
        "tank" => Spec { kinds: &[4, 1, 0], aspect: (1.1, 2.8), size: (0.10, 0.24), glyphs: (1.0, 4.0), deg: (1, 3), hue: &[5, 7, 4] },
        "pump" => Spec { kinds: &[2, 5], aspect: (0.8, 1.3), size: (0.032, 0.085), glyphs: (0.0, 2.0), deg: (2, 2), hue: &[5, 7, 3] },
        "valve" => Spec { kinds: &[3, 5], aspect: (0.8, 1.5), size: (0.025, 0.06), glyphs: (0.0, 2.0), deg: (2, 2), hue: &[7, 1] },
        "hx" => Spec { kinds: &[1, 0], aspect: (1.4, 2.6), size: (0.09, 0.20), glyphs: (1.0, 3.0), deg: (2, 3), hue: &[5, 7, 3] },
        "vessel" => Spec { kinds: &[4], aspect: (0.6, 1.05), size: (0.09, 0.20), glyphs: (1.0, 3.0), deg: (2, 3), hue: &[5, 7] },
        "instrument" => Spec { kinds: &[2], aspect: (0.8, 1.2), size: (0.018, 0.04), glyphs: (1.0, 3.0), deg: (0, 1), hue: &[7, 5] },
        "pid_controller" => Spec { kinds: &[1, 0], aspect: (0.9, 1.8), size: (0.035, 0.08), glyphs: (1.0, 3.0), deg: (2, 3), hue: &[7, 0] },
        "filter" => Spec { kinds: &[0, 1], aspect: (1.8, 3.2), size: (0.05, 0.13), glyphs: (1.0, 3.0), deg: (2, 2), hue: &[7, 4] },
        "compressor" => Spec { kinds: &[5, 1], aspect: (1.0, 1.9), size: (0.05, 0.12), glyphs: (0.0, 3.0), deg: (2, 2), hue: &[7, 1] },
        "piping" => Spec { kinds: &[0], aspect: (3.8, 9.0), size: (0.01, 0.035), glyphs: (0.0, 1.5), deg: (0, 2), hue: &[7, 5] },
        "cooling_tower" => Spec { kinds: &[4, 1], aspect: (0.75, 1.4), size: (0.09, 0.20), glyphs: (1.0, 3.0), deg: (0, 2), hue: &[5, 7] },
        "chiller" => Spec { kinds: &[0, 1], aspect: (1.5, 3.2), size: (0.12, 0.26), glyphs: (1.0, 4.0), deg: (2, 4), hue: &[5, 7, 4] },
        "boiler" => Spec { kinds: &[4, 1], aspect: (1.0, 1.8), size: (0.09, 0.20), glyphs: (1.0, 3.0), deg: (2, 3), hue: &[0, 1, 7] },
        "ahu" => Spec { kinds: &[0, 1], aspect: (1.8, 4.0), size: (0.16, 0.30), glyphs: (2.0, 6.0), deg: (3, 6), hue: &[5, 7, 4] },
        "header" => Spec { kinds: &[0], aspect: (3.2, 7.5), size: (0.015, 0.05), glyphs: (0.0, 1.5), deg: (3, 8), hue: &[5, 7] },
        "fan" => Spec { kinds: &[2, 5], aspect: (0.8, 1.3), size: (0.035, 0.08), glyphs: (0.0, 1.0), deg: (1, 2), hue: &[7, 4] },
        "coil" => Spec { kinds: &[0, 1], aspect: (1.8, 3.0), size: (0.05, 0.14), glyphs: (0.0, 2.0), deg: (2, 2), hue: &[4, 5, 7] },
        "room" => Spec { kinds: &[0], aspect: (1.1, 2.2), size: (0.16, 0.32), glyphs: (1.0, 4.0), deg: (1, 2), hue: &[7, 3] },
        "duct" => Spec { kinds: &[0], aspect: (3.5, 8.0), size: (0.02, 0.05), glyphs: (0.0, 2.0), deg: (2, 2), hue: &[4, 5, 7] },
        "hopper" => Spec { kinds: &[4], aspect: (0.75, 1.25), size: (0.05, 0.13), glyphs: (1.0, 2.0), deg: (1, 2), hue: &[1, 7] },
        "silo" => Spec { kinds: &[4], aspect: (0.55, 0.95), size: (0.13, 0.28), glyphs: (1.0, 2.0), deg: (1, 2), hue: &[1, 7] },
        "blower" => Spec { kinds: &[2, 5], aspect: (0.8, 1.3), size: (0.04, 0.09), glyphs: (0.0, 2.0), deg: (2, 2), hue: &[7, 1] },
        "pond" => Spec { kinds: &[4], aspect: (1.8, 4.0), size: (0.10, 0.22), glyphs: (1.0, 2.0), deg: (1, 3), hue: &[5, 1] },
        "damper" => Spec { kinds: &[3], aspect: (1.4, 2.4), size: (0.025, 0.055), glyphs: (0.0, 1.0), deg: (2, 2), hue: &[7, 4] },
        // ── 로직 ──
        "input" => Spec { kinds: &[0, 1], aspect: (1.2, 2.4), size: (0.07, 0.15), glyphs: (2.0, 4.0), deg: (0, 1), hue: &[3, 5, 7] },
        "sensor" => Spec { kinds: &[2, 5], aspect: (0.8, 1.4), size: (0.04, 0.09), glyphs: (0.0, 2.0), deg: (0, 1), hue: &[4, 7] },
        "processor" => Spec { kinds: &[0, 1], aspect: (1.0, 2.2), size: (0.10, 0.22), glyphs: (1.0, 3.0), deg: (1, 3), hue: &[5, 7] },
        "logic_controller" => Spec { kinds: &[0, 1], aspect: (0.9, 2.0), size: (0.05, 0.12), glyphs: (1.0, 3.0), deg: (1, 3), hue: &[1, 7] },
        "memory" => Spec { kinds: &[0, 5], aspect: (1.6, 3.0), size: (0.05, 0.12), glyphs: (0.0, 2.0), deg: (2, 2), hue: &[7, 6] },
        "decision" => Spec { kinds: &[3], aspect: (1.1, 1.6), size: (0.05, 0.10), glyphs: (1.0, 2.0), deg: (1, 2), hue: &[7, 1] },
        "output" => Spec { kinds: &[0, 1], aspect: (1.1, 2.2), size: (0.05, 0.12), glyphs: (1.0, 3.0), deg: (1, 1), hue: &[7, 3] },
        "display" => Spec { kinds: &[1, 5], aspect: (1.3, 2.6), size: (0.05, 0.11), glyphs: (1.0, 3.0), deg: (1, 1), hue: &[7, 5] },
        "comm" => Spec { kinds: &[5, 0], aspect: (0.9, 1.6), size: (0.03, 0.08), glyphs: (0.0, 2.0), deg: (1, 1), hue: &[4, 7] },
        "power" => Spec { kinds: &[0, 2], aspect: (0.8, 1.6), size: (0.03, 0.07), glyphs: (0.0, 2.0), deg: (0, 1), hue: &[0, 7] },
        _ => Spec { kinds: &[0], aspect: (1.0, 2.0), size: (0.05, 0.12), glyphs: (0.0, 2.0), deg: (1, 2), hue: &[7] },
    }
}

/// 전형적인 계통 구성 (부품 이름 목록) — 도면마다 이 안에서 뽑는다.
const RECIPES: &[&[&str]] = &[
    // 냉동기 냉수/냉각수 계통
    &["cooling_tower", "chiller", "pump", "pump", "header", "ahu", "coil", "fan", "room", "valve", "tank", "duct", "filter", "instrument"],
    // 회처리 설비
    &["hopper", "hopper", "silo", "tank", "pump", "pump", "blower", "blower", "pond", "valve", "instrument", "piping", "compressor", "filter"],
    // 보일러실 + 증기/응축수
    &["boiler", "hx", "pump", "tank", "valve", "header", "instrument", "fan", "duct", "room", "vessel"],
    // 일반 P&ID
    &["tank", "pump", "hx", "valve", "vessel", "instrument", "pid_controller", "filter", "compressor", "piping", "header"],
    // 전기 수배전
    &["source", "transformer", "breaker", "busbar", "panel", "motor", "load", "meter", "protect", "generator"],
    // 로직 블록도
    &["input", "sensor", "processor", "logic_controller", "memory", "decision", "output", "display", "comm", "power"],
];

fn cat_of(name: &str) -> usize {
    cat_index(name).unwrap()
}

fn domain_of(cat: usize) -> usize {
    CATS[cat].expert
}

fn role_rank(cat: usize) -> usize {
    match CATS[cat].role {
        "Source" => 0,
        "Actuator" => 1,
        "Transform" => 2,
        "Control" => 3,
        _ => 4,
    }
}

/// 두 부품 사이 배관의 매체 (구조 지식).
fn medium_for(a: usize, b: usize, rng: &mut Rng) -> usize {
    let na = CATS[a].name;
    let nb = CATS[b].name;
    let pair = |x: &str, y: &str| (na == x && nb == y) || (na == y && nb == x);
    if pair("cooling_tower", "pump") || pair("cooling_tower", "chiller") || pair("cooling_tower", "header") {
        return 0;
    }
    if pair("chiller", "pump") || pair("chiller", "header") || pair("chiller", "ahu") || pair("chiller", "coil") {
        return if rng.chance(0.65) { 1 } else { 0 };
    }
    if pair("ahu", "room") || pair("duct", "room") || pair("fan", "room") || pair("ahu", "duct") || pair("duct", "fan") {
        return if rng.chance(0.5) { 4 } else { 5 };
    }
    if pair("coil", "ahu") || pair("coil", "header") {
        return 1;
    }
    if pair("boiler", "hx") || pair("boiler", "header") || pair("boiler", "valve") {
        return 2;
    }
    if pair("hx", "tank") || pair("hx", "pump") {
        return if rng.chance(0.6) { 3 } else { 1 };
    }
    if na.starts_with("hopper") || nb.starts_with("hopper") || pair("silo", "pump") || pair("silo", "blower") || pair("hopper", "pump") || pair("hopper", "blower") || pair("hopper", "valve") {
        return 8;
    }
    if pair("silo", "tank") || pair("silo", "blower") {
        return if rng.chance(0.5) { 8 } else { 10 };
    }
    if pair("pond", "pump") || pair("tank", "pond") {
        return 9;
    }
    if pair("blower", "compressor") || pair("compressor", "tank") {
        return 10;
    }
    if domain_of(a) == 0 || domain_of(b) == 0 {
        return 7;
    }
    if domain_of(a) == 2 || domain_of(b) == 2 {
        return 7;
    }
    if pair("tank", "pump") || pair("tank", "valve") || pair("pump", "valve") || pair("pump", "hx") || pair("valve", "hx") {
        return 9;
    }
    if rng.chance(0.2) {
        UNKNOWN
    } else {
        9
    }
}

struct Synth {
    feats: Vec<[f32; nn::FIN]>,
    nx: Vec<f32>,
    ny: Vec<f32>,
    adj: Vec<(usize, usize)>,
    edges: Vec<(usize, usize, [f32; EDGE_GEOM])>,
    labels: Vec<usize>,
    dirs: Vec<usize>,   // 0/1 : 흐름이 a→b 인가
    meds: Vec<usize>,
    domain: usize,
}

fn kind_feat(kind: u8) -> f32 {
    kind as f32
}

fn synth(rng: &mut Rng) -> Synth {
    let recipe = RECIPES[rng.pick(RECIPES.len())];
    let mut names: Vec<&str> = Vec::new();
    // 구성에서 4~12개를 뽑고, 일부는 중복(펌프 2대 등)
    let take = 4 + rng.pick(9);
    for k in 0..take {
        names.push(recipe[(k + rng.pick(recipe.len())) % recipe.len()]);
    }
    // 최소한 Source 와 Sink 하나씩
    if !names.iter().any(|n| CATS[cat_of(n)].role == "Source") {
        names[0] = recipe.iter().find(|n| CATS[cat_of(n)].role == "Source").copied().unwrap_or("tank");
    }
    if !names.iter().any(|n| CATS[cat_of(n)].role == "Sink") {
        names.push(recipe.iter().find(|n| CATS[cat_of(n)].role == "Sink").copied().unwrap_or("instrument"));
    }
    let cats: Vec<usize> = names.iter().map(|n| cat_of(n)).collect();
    let n = cats.len();
    let domain = domain_of(cats[0]);
    // 흐름 순서: 역할 순위 → 단계
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by_key(|&i| (role_rank(cats[i]), rng.pick(3)));
    let mut stage = vec![0usize; n];
    for (rank, &i) in order.iter().enumerate() {
        stage[i] = (rank * 4 / n.max(1)).min(6);
    }
    // 연결: 뒤 단계로 1~2개
    let mut edge_pairs: Vec<(usize, usize)> = Vec::new();
    for k in 0..n {
        let i = order[k];
        let outs = 1 + rng.pick(2);
        for _ in 0..outs {
            if k + 1 >= n {
                break;
            }
            let j = order[(k + 1 + rng.pick(n - k - 1)) % n];
            if i != j && !edge_pairs.iter().any(|&(a, b)| a == i && b == j) {
                edge_pairs.push((i, j));
            }
        }
    }
    if edge_pairs.is_empty() && n > 1 {
        edge_pairs.push((order[0], order[1]));
    }
    let mut deg_in = vec![0usize; n];
    let mut deg_out = vec![0usize; n];
    for &(a, b) in &edge_pairs {
        deg_out[a] += 1;
        deg_in[b] += 1;
    }

    // 특징 만들기
    let mut feats: Vec<[f32; nn::FIN]> = Vec::with_capacity(n);
    let mut nx = vec![0f32; n];
    let mut ny = vec![0f32; n];
    let mut labels = vec![0usize; n];
    let maxstage = stage.iter().cloned().max().unwrap_or(1).max(1);
    for i in 0..n {
        let c = cats[i];
        let sp = spec(CATS[c].name);
        let kind = if rng.chance(0.88) { sp.kinds[rng.pick(sp.kinds.len())] } else { rng.pick(6) as u8 };
        let aspect = rng.range(sp.aspect.0, sp.aspect.1) * (1.0 + rng.normal() * 0.06);
        let size = rng.range(sp.size.0, sp.size.1) * (1.0 + rng.normal() * 0.08);
        let glyphs = rng.range(sp.glyphs.0, sp.glyphs.1 + 0.99) as usize;
        let deg_in_i = if rng.chance(0.9) { deg_in[i] } else { rng.pick(3) };
        let deg_out_i = if rng.chance(0.9) { deg_out[i] } else { rng.pick(3) };
        let hue = if rng.chance(0.75) { sp.hue[rng.pick(sp.hue.len())] } else { rng.pick(8) as u8 };
        let sat = if hue == 7 { rng.range(0.0, 0.12) } else { rng.range(0.18, 0.75) };
        let hollow = rng.range(0.2, 0.95);
        let ink = rng.range(0.02, 0.45);
        let fill = rng.range(0.05, 0.9);
        let f = NodeFeat {
            kind,
            aspect: aspect.max(0.2),
            size: size.max(0.008),
            deg_in: deg_in_i,
            deg_out: deg_out_i,
            glyphs,
            hollow,
            nx: 0.0,
            ny: 0.0,
            hue,
            sat,
            ink,
            fill,
            area: (size * size * aspect).max(0.0004),
        };
        let mut enc = encode_features(&f);
        // 위치는 여기서 채운다(같은 함수 규칙: 마지막 두 칸)
        let x = (0.10 + 0.80 * (stage[i] as f32 / maxstage as f32) + rng.normal() * 0.05).clamp(0.03, 0.97);
        let y = (0.12 + 0.76 * rng.unit() + rng.normal() * 0.03).clamp(0.03, 0.97);
        nx[i] = x;
        ny[i] = y;
        enc[nn::FIN - 2] = x;
        enc[nn::FIN - 1] = y;
        let _ = kind_feat(kind);
        feats.push(enc);
        labels[i] = c;
    }

    // 연결 특징
    let mut adj: Vec<(usize, usize)> = Vec::new();
    let mut edges: Vec<(usize, usize, [f32; EDGE_GEOM])> = Vec::new();
    let mut dirs: Vec<usize> = Vec::new();
    let mut meds: Vec<usize> = Vec::new();
    for &(a, b) in &edge_pairs {
        let med = medium_for(cats[a], cats[b], rng);
        let arrow = rng.chance(0.55);
        // 저장 순서는 임의, 정답은 stage 가 낮은 쪽 → 높은 쪽
        let (sa, sb) = (stage[a], stage[b]);
        let flow_ab = if sa == sb { nx[a] < nx[b] } else { sa < sb };
        let (pa, pb) = if rng.chance(0.5) { (a, b) } else { (b, a) };
        let mut geom = [0.0f32; EDGE_GEOM];
        geom[0] = nx[pb] - nx[pa];
        geom[1] = ny[pb] - ny[pa];
        geom[2] = (geom[0] * geom[0] + geom[1] * geom[1]).sqrt();
        geom[3] = if arrow { 1.0 } else { 0.0 };
        let eh = if rng.chance(0.25) {
            7
        } else {
            hue_bucket(MEDIUMS[med].color)
        };
        geom[4 + eh as usize] = 1.0;
        edges.push((pa, pb, geom));
        meds.push(med);
        let flow_to_b = if (pa, pb) == (a, b) { flow_ab } else { !flow_ab };
        dirs.push(if flow_to_b { 1 } else { 0 });
        adj.push((a, b));
    }
    Synth { feats, nx, ny, adj, edges, labels, dirs, meds, domain }
}

/* ── Adam ─────────────────────────────────────────────────────────────── */

struct Adam {
    m: Vec<Vec<f32>>,
    v: Vec<Vec<f32>>,
    t: i32,
}

impl Adam {
    fn new(m: &Model) -> Adam {
        Adam {
            m: m.params().iter().map(|p| vec![0.0; p.len()]).collect(),
            v: m.params().iter().map(|p| vec![0.0; p.len()]).collect(),
            t: 0,
        }
    }

    fn step(&mut self, m: &mut Model, g: &Model, lr: f32) {
        self.t += 1;
        let b1 = 0.9f32;
        let b2 = 0.999f32;
        let bc1 = 1.0 - b1.powi(self.t);
        let bc2 = 1.0 - b2.powi(self.t);
        let params = m.params_mut();
        let grads = g.params();
        for (pi, p) in params.into_iter().enumerate() {
            for i in 0..p.len() {
                let gr = grads[pi][i];
                self.m[pi][i] = b1 * self.m[pi][i] + (1.0 - b1) * gr;
                self.v[pi][i] = b2 * self.v[pi][i] + (1.0 - b2) * gr * gr;
                let mh = self.m[pi][i] / bc1;
                let vh = self.v[pi][i] / bc2;
                p[i] -= lr * mh / (vh.sqrt() + 1e-8);
            }
        }
    }
}

/* ── 학습 ─────────────────────────────────────────────────────────────── */

fn loss_and_grads(
    model: &Model,
    s: &Synth,
    prior1: Option<&Vec<[f32; NCAT]>>,
    weight: f32,
    class_w: &[f32; NCAT],
    grads: &mut Model,
) -> f32 {
    let range = diagrams_engine::brain::expert_range(s.domain);
    let sample = Sample { feat: &s.feats, nx: &s.nx, ny: &s.ny, adj: &s.adj, edges: &s.edges };
    let c = model.forward(&sample, prior1);
    let n = s.feats.len();
    let ne = s.edges.len();
    let mut loss = 0.0f32;
    let mut dnode = vec![[0.0f32; NCAT]; n];
    for i in 0..n {
        let mut v = c.node_logits[i];
        // 영역 밖은 제외하고 softmax
        let mx = range.clone().map(|k| v[k]).fold(f32::MIN, f32::max);
        let mut sum = 0.0f32;
        for k in range.clone() {
            sum += (v[k] - mx).exp();
        }
        for k in range.clone() {
            let p = (v[k] - mx).exp() / sum.max(1e-9);
            let y = if k == s.labels[i] { 1.0 } else { 0.0 };
            let cw = class_w[k];
            loss -= (p.max(1e-6)).ln() * y * cw;
            v[k] = (p - y) * cw;
        }
        for k in 0..NCAT {
            if !range.contains(&k) {
                v[k] = 0.0;
            }
        }
        dnode[i] = v;
        loss *= 1.0;
    }
    let mut ddir = vec![0.0f32; ne];
    let mut dmed = vec![[0.0f32; NNMED]; ne];
    for k in 0..ne {
        let p = nn::sigmoid(c.edge_logits[k][0]);
        let y = s.dirs[k] as f32;
        loss += 0.5 * (-(y * p.max(1e-6).ln() + (1.0 - y) * (1.0 - p).max(1e-6).ln()));
        ddir[k] = 0.5 * (p - y);
        let mut v = [0.0f32; NNMED];
        let mut mx = f32::MIN;
        for m in 0..NNMED {
            v[m] = c.edge_logits[k][1 + m];
            mx = mx.max(v[m]);
        }
        let mut sum = 0.0;
        for m in 0..NNMED {
            v[m] = (v[m] - mx).exp();
            sum += v[m];
        }
        for m in 0..NNMED {
            v[m] /= sum.max(1e-9);
        }
        let y = if s.meds[k] < NNMED { s.meds[k] } else { NNMED - 1 };
        loss += 0.5 * -(v[y].max(1e-6)).ln();
        for m in 0..NNMED {
            dmed[k][m] = 0.5 * (v[m] - if m == y { 1.0 } else { 0.0 });
        }
    }
    // 배치/시퀀스 길이로 정규화
    let scale = weight / (n as f32).max(1.0);
    for i in 0..n {
        for k in 0..NCAT {
            dnode[i][k] *= scale;
        }
    }
    let es = weight / (ne.max(1) as f32);
    for k in 0..ne {
        ddir[k] *= es;
        for m in 0..NNMED {
            dmed[k][m] *= es;
        }
    }
    model.backward(&sample, &c, &dnode, &ddir, &dmed, grads);
    loss * weight
}

fn accuracy(model: &Model, set: &[Synth]) -> (f32, f32, f32) {
    let mut node_hit = 0;
    let mut node_tot = 0;
    let mut dir_hit = 0;
    let mut dir_tot = 0;
    let mut med_hit = 0;
    let mut med_tot = 0;
    for s in set {
        let range = diagrams_engine::brain::expert_range(s.domain);
        let sample = Sample { feat: &s.feats, nx: &s.nx, ny: &s.ny, adj: &s.adj, edges: &s.edges };
        let c1 = model.forward(&sample, None);
        let p1 = model.node_probs(&c1);
        let prior = Model::neighbor_prior(&sample, &p1);
        let c = model.forward(&sample, Some(&prior));
        for i in 0..s.feats.len() {
            let mut best = range.start;
            for k in range.clone() {
                if c.node_logits[i][k] > c.node_logits[i][best] {
                    best = k;
                }
            }
            if best == s.labels[i] {
                node_hit += 1;
            }
            node_tot += 1;
        }
        for k in 0..s.edges.len() {
            let p = nn::sigmoid(c.edge_logits[k][0]);
            if (p > 0.5) == (s.dirs[k] == 1) {
                dir_hit += 1;
            }
            dir_tot += 1;
            let mut best = 0usize;
            for m in 0..NNMED {
                if c.edge_logits[k][1 + m] > c.edge_logits[k][1 + best] {
                    best = m;
                }
            }
            if best == s.meds[k] {
                med_hit += 1;
            }
            med_tot += 1;
        }
    }
    (
        node_hit as f32 / node_tot.max(1) as f32,
        dir_hit as f32 / dir_tot.max(1) as f32,
        med_hit as f32 / med_tot.max(1) as f32,
    )
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let steps: usize = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(2400);
    let out = args.get(2).cloned().unwrap_or_else(|| "rust/engine/assets/brain.bin".to_string());
    let seed: u64 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(20261213);

    let mut rng = Rng::new(seed);
    println!("== dg_train · Transformer 판단 뇌 학습 ({} steps)", steps);
    let mut train: Vec<Synth> = Vec::new();
    for _ in 0..900 {
        train.push(synth(&mut rng));
    }
    let mut valid: Vec<Synth> = Vec::new();
    for _ in 0..260 {
        valid.push(synth(&mut rng));
    }
    // 부품별 빈도 균형 (펌프·탱크로 쏠리지 않게)
    let mut freq = [0f32; NCAT];
    for s in &train {
        for &c in &s.labels {
            freq[c] += 1.0;
        }
    }
    let mean_freq = freq.iter().filter(|&&f| f > 0.0).sum::<f32>() / freq.iter().filter(|&&f| f > 0.0).count().max(1) as f32;
    let mut class_w = [0f32; NCAT];
    for c in 0..NCAT {
        class_w[c] = if freq[c] > 0.0 { (mean_freq / freq[c]).sqrt().clamp(0.45, 2.2) } else { 1.0 };
    }
    let mut model = Model::random(seed);
    println!("파라미터 {}개 · 학습 {} · 검증 {}", model.param_count(), train.len(), valid.len());
    let mut adam = Adam::new(&model);
    let mut grad = Model::zeros();
    let batch = 12usize;
    let t0 = std::time::Instant::now();
    let mut step = 0usize;
    let mut best = 0f32;
    while step < steps {
        // 그래디언트 초기화
        for p in grad.params_mut() {
            for v in p.iter_mut() {
                *v = 0.0;
            }
        }
        let mut tot = 0.0f32;
        for b in 0..batch {
            let s = &train[(step * batch + b) % train.len()];
            let sample = Sample { feat: &s.feats, nx: &s.nx, ny: &s.ny, adj: &s.adj, edges: &s.edges };
            let c1 = model.forward(&sample, None);
            let p1 = model.node_probs(&c1);
            let prior = Model::neighbor_prior(&sample, &p1);
            tot += loss_and_grads(&model, s, Some(&prior), 1.0, &class_w, &mut grad);
            tot += loss_and_grads(&model, s, None, 0.4, &class_w, &mut grad);
        }
        let lr = 0.0035 * (1.0 - step as f32 / steps as f32).max(0.08) + 0.0008;
        adam.step(&mut model, &grad, lr / batch as f32);
        step += 1;
        if step % 200 == 0 || step == steps {
            let (nr, dr, mr) = accuracy(&model, &valid);
            println!("  step {:5}  loss {:.3}  검증: 부품 {:.3} · 방향 {:.3} · 매체 {:.3}", step, tot / batch as f32, nr, dr, mr);
            let _ = &mut best;
            best = best.max(nr);
        }
    }
    println!("학습 시간 {:.1}s", t0.elapsed().as_secs_f32());
    let (nr, dr, mr) = accuracy(&model, &valid);
    println!("최종 검증: 부품 종류 {:.1}% · 방향 {:.1}% · 매체 {:.1}%", nr * 100.0, dr * 100.0, mr * 100.0);
    let bytes = model.save();
    if let Some(dir) = std::path::Path::new(&out).parent() {
        std::fs::create_dir_all(dir).ok();
    }
    let mut f = std::fs::File::create(&out).expect("가중치 파일을 쓸 수 없습니다");
    f.write_all(&bytes).expect("가중치 쓰기 실패");
    println!("저장: {} ({} bytes, {} floats)", out, bytes.len(), model.param_count());
}
