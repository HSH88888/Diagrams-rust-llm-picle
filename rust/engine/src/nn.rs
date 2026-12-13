//! 순수 Rust 신경망 — Transformer Encoder (외부 크레이트 0개).
//!
//! 구조: 토큰 임베딩(기하·위상 특징) + 2D 공간 위치 인코딩
//!      → [Multi-Head Self-Attention → Residual+LayerNorm → FFN(GELU) → Residual+LayerNorm] × L
//!      → 분류 머리(부품 종류) / 연결 머리(흐름 방향·매체)
//!
//! 주의(이웃) 는 인접 행렬 편향(adjacency bias)으로 attention 에 들어가고,
//! 두 번째 패스는 1차 분류의 이웃 평균을 입력에 더해 문맥을 다듬는다.
//! 학습은 `dg_train`(PC)이 이 모듈의 forward/backward 를 그대로 써서 수행하고,
//! 결과 가중치는 `assets/brain.bin`(리틀엔디언 f32)으로 저장되어
//! `include_bytes!` 로 엔진에 박힌다 — 폰에서는 추론만 한다.

use std::f32::consts::PI;

/* ── 설정 ─────────────────────────────────────────────────────────────── */

/// 노드 입력 특징 길이 (brain::encode_features 가 채운다).
pub const FIN: usize = 58;
pub const D_MODEL: usize = 32;
pub const N_HEADS: usize = 2;
pub const HEAD_DIM: usize = D_MODEL / N_HEADS;
pub const FF: usize = 64;
pub const N_LAYERS: usize = 2;
pub const NCAT: usize = 44;
pub const NMED: usize = 12;
/// dx, dy, len, arrow, hue one-hot 8
pub const EDGE_GEOM: usize = 12;
pub const EDGE_IN: usize = 3 * D_MODEL + EDGE_GEOM;
pub const EDGE_H: usize = 32;
pub const EDGE_OUT: usize = 1 + NMED;

const POS_FREQ: usize = D_MODEL / 4; // 8 → sin/cos × x/y = 32

/* ── 기본 연산 ────────────────────────────────────────────────────────── */

#[inline]
pub fn gelu(x: f32) -> f32 {
    let c = 0.797_884_6_f32;
    0.5 * x * (1.0 + (c * (x + 0.044_715 * x * x * x)).tanh())
}

#[inline]
fn gelu_grad(x: f32) -> f32 {
    let c = 0.797_884_6_f32;
    let u = c * (x + 0.044_715 * x * x * x);
    let t = u.tanh();
    0.5 * (1.0 + t) + 0.5 * x * (1.0 - t * t) * c * (1.0 + 3.0 * 0.044_715 * x * x)
}

#[inline]
pub fn sigmoid(x: f32) -> f32 {
    if x >= 0.0 {
        1.0 / (1.0 + (-x).exp())
    } else {
        let e = x.exp();
        e / (1.0 + e)
    }
}

fn softmax(v: &mut [f32]) {
    let mx = v.iter().cloned().fold(f32::MIN, f32::max);
    let mut s = 0.0;
    for x in v.iter_mut() {
        *x = (*x - mx).exp();
        s += *x;
    }
    if s > 0.0 {
        for x in v.iter_mut() {
            *x /= s;
        }
    }
}

pub fn logsumexp(v: &[f32]) -> f32 {
    let mx = v.iter().cloned().fold(f32::MIN, f32::max);
    let mut s = 0.0;
    for &x in v {
        s += (x - mx).exp();
    }
    mx + s.ln()
}

/// y = W x + b, W 는 [rows × cols] 행 우선.
pub fn matvec(w: &[f32], rows: usize, cols: usize, x: &[f32], b: &[f32], y: &mut [f32]) {
    for r in 0..rows {
        let row = &w[r * cols..r * cols + cols];
        let mut s = b[r];
        for c in 0..cols {
            s += row[c] * x[c];
        }
        y[r] = s;
    }
}

/* ── 위치 인코딩 ──────────────────────────────────────────────────────── */

pub fn pos_enc(nx: f32, ny: f32, out: &mut [f32; D_MODEL]) {
    for k in 0..POS_FREQ {
        let f = 2.0 * PI * (1.6f32).powi(k as i32);
        out[k * 2] = (nx * f).sin();
        out[k * 2 + 1] = (nx * f).cos();
        out[POS_FREQ * 2 + k * 2] = (ny * f).sin();
        out[POS_FREQ * 2 + k * 2 + 1] = (ny * f).cos();
    }
    for v in out.iter_mut() {
        *v *= 0.35;
    }
}

/* ── 가중치 ───────────────────────────────────────────────────────────── */

#[derive(Clone)]
pub struct Layer {
    pub ln1g: Vec<f32>,
    pub ln1b: Vec<f32>,
    pub wq: Vec<f32>,
    pub bq: Vec<f32>,
    pub wk: Vec<f32>,
    pub bk: Vec<f32>,
    pub wv: Vec<f32>,
    pub bv: Vec<f32>,
    pub wo: Vec<f32>,
    pub bo: Vec<f32>,
    pub ln2g: Vec<f32>,
    pub ln2b: Vec<f32>,
    pub w1: Vec<f32>,
    pub b1: Vec<f32>,
    pub w2: Vec<f32>,
    pub b2: Vec<f32>,
}

impl Layer {
    fn zeros() -> Layer {
        Layer {
            ln1g: vec![1.0; D_MODEL],
            ln1b: vec![0.0; D_MODEL],
            wq: vec![0.0; D_MODEL * D_MODEL],
            bq: vec![0.0; D_MODEL],
            wk: vec![0.0; D_MODEL * D_MODEL],
            bk: vec![0.0; D_MODEL],
            wv: vec![0.0; D_MODEL * D_MODEL],
            bv: vec![0.0; D_MODEL],
            wo: vec![0.0; D_MODEL * D_MODEL],
            bo: vec![0.0; D_MODEL],
            ln2g: vec![1.0; D_MODEL],
            ln2b: vec![0.0; D_MODEL],
            w1: vec![0.0; FF * D_MODEL],
            b1: vec![0.0; FF],
            w2: vec![0.0; D_MODEL * FF],
            b2: vec![0.0; D_MODEL],
        }
    }
}

#[derive(Clone)]
pub struct Model {
    pub wemb: Vec<f32>,
    pub bemb: Vec<f32>,
    pub wnb: Vec<f32>,
    pub bnb: Vec<f32>,
    pub layers: Vec<Layer>,
    pub wc: Vec<f32>,
    pub bc: Vec<f32>,
    pub we1: Vec<f32>,
    pub be1: Vec<f32>,
    pub we2: Vec<f32>,
    pub be2: Vec<f32>,
}

const MAGIC: u32 = 0x3142_4744; // "DGB1"
const WEIGHT_VERSION: u32 = 2;

impl Model {
    pub fn zeros() -> Model {
        Model {
            wemb: vec![0.0; D_MODEL * FIN],
            bemb: vec![0.0; D_MODEL],
            wnb: vec![0.0; D_MODEL * NCAT],
            bnb: vec![0.0; D_MODEL],
            layers: (0..N_LAYERS).map(|_| Layer::zeros()).collect(),
            wc: vec![0.0; NCAT * D_MODEL],
            bc: vec![0.0; NCAT],
            we1: vec![0.0; EDGE_H * EDGE_IN],
            be1: vec![0.0; EDGE_H],
            we2: vec![0.0; EDGE_OUT * EDGE_H],
            be2: vec![0.0; EDGE_OUT],
        }
    }

    pub fn random(seed: u64) -> Model {
        let mut m = Model::zeros();
        let mut rng = Rng::new(seed);
        for p in m.params_mut() {
            let scale = (2.0 / p.len().max(1) as f32).sqrt();
            for v in p.iter_mut() {
                *v = rng.normal() * scale;
            }
        }
        m
    }

    pub fn params(&self) -> Vec<&Vec<f32>> {
        let mut v: Vec<&Vec<f32>> = vec![&self.wemb, &self.bemb, &self.wnb, &self.bnb];
        for l in &self.layers {
            v.extend([
                &l.ln1g, &l.ln1b, &l.wq, &l.bq, &l.wk, &l.bk, &l.wv, &l.bv, &l.wo, &l.bo, &l.ln2g, &l.ln2b, &l.w1, &l.b1, &l.w2,
                &l.b2,
            ]);
        }
        v.extend([&self.wc, &self.bc, &self.we1, &self.be1, &self.we2, &self.be2]);
        v
    }

    pub fn params_mut(&mut self) -> Vec<&mut Vec<f32>> {
        let mut v: Vec<&mut Vec<f32>> = vec![&mut self.wemb, &mut self.bemb, &mut self.wnb, &mut self.bnb];
        for l in self.layers.iter_mut() {
            v.extend([
                &mut l.ln1g, &mut l.ln1b, &mut l.wq, &mut l.bq, &mut l.wk, &mut l.bk, &mut l.wv, &mut l.bv, &mut l.wo,
                &mut l.bo, &mut l.ln2g, &mut l.ln2b, &mut l.w1, &mut l.b1, &mut l.w2, &mut l.b2,
            ]);
        }
        v.extend([
            &mut self.wc,
            &mut self.bc,
            &mut self.we1,
            &mut self.be1,
            &mut self.we2,
            &mut self.be2,
        ]);
        v
    }

    pub fn param_count(&self) -> usize {
        self.params().iter().map(|p| p.len()).sum()
    }

    pub fn save(&self) -> Vec<u8> {
        let mut out: Vec<u8> = Vec::new();
        for u in [
            MAGIC,
            WEIGHT_VERSION,
            FIN as u32,
            D_MODEL as u32,
            N_HEADS as u32,
            FF as u32,
            N_LAYERS as u32,
            NCAT as u32,
            NMED as u32,
            EDGE_GEOM as u32,
        ] {
            out.extend_from_slice(&u.to_le_bytes());
        }
        let count = self.param_count() as u32;
        out.extend_from_slice(&count.to_le_bytes());
        for p in self.params() {
            for &v in p.iter() {
                out.extend_from_slice(&v.to_le_bytes());
            }
        }
        out
    }

    pub fn load(bytes: &[u8]) -> Option<Model> {
        if bytes.len() < 44 {
            return None;
        }
        let u = |i: usize| -> u32 {
            let mut b = [0u8; 4];
            b.copy_from_slice(&bytes[i * 4..i * 4 + 4]);
            u32::from_le_bytes(b)
        };
        if u(0) != MAGIC
            || u(1) != WEIGHT_VERSION
            || u(2) as usize != FIN
            || u(3) as usize != D_MODEL
            || u(4) as usize != N_HEADS
            || u(5) as usize != FF
            || u(6) as usize != N_LAYERS
            || u(7) as usize != NCAT
            || u(8) as usize != NMED
            || u(9) as usize != EDGE_GEOM
        {
            return None;
        }
        let count = u(10) as usize;
        let start = 11 * 4;
        if bytes.len() < start + count * 4 {
            return None;
        }
        let mut floats: Vec<f32> = Vec::with_capacity(count);
        for i in 0..count {
            let o = start + i * 4;
            let mut b = [0u8; 4];
            b.copy_from_slice(&bytes[o..o + 4]);
            floats.push(f32::from_le_bytes(b));
        }
        let mut m = Model::zeros();
        if count != m.param_count() {
            return None;
        }
        let all = m.params_mut();
        let mut cur = 0usize;
        for p in all {
            let n = p.len();
            p.copy_from_slice(&floats[cur..cur + n]);
            cur += n;
        }
        Some(m)
    }
}

/* ── 학습용 난수 ──────────────────────────────────────────────────────── */

pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed | 1)
    }
    pub fn next_u32(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        (x >> 11) as u32
    }
    pub fn unit(&mut self) -> f32 {
        (self.next_u32() as f32) / (u32::MAX as f32)
    }
    pub fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.unit()
    }
    pub fn normal(&mut self) -> f32 {
        let u1 = self.unit().max(1e-7);
        let u2 = self.unit();
        (-2.0 * u1.ln()).sqrt() * (2.0 * PI * u2).cos()
    }
    pub fn pick(&mut self, n: usize) -> usize {
        (self.next_u32() as usize) % n.max(1)
    }
    pub fn chance(&mut self, p: f32) -> bool {
        self.unit() < p
    }
}

/* ── 순전파 ───────────────────────────────────────────────────────────── */

pub struct Sample<'a> {
    pub feat: &'a [[f32; FIN]],
    pub nx: &'a [f32],
    pub ny: &'a [f32],
    /// 인접(양방향) 목록 — attention 편향
    pub adj: &'a [(usize, usize)],
    /// 연결마다 (a, b, geom[12])
    pub edges: &'a [(usize, usize, [f32; EDGE_GEOM])],
}

pub struct LayerCache {
    h_in: Vec<[f32; D_MODEL]>,
    a: Vec<[f32; D_MODEL]>,
    mean1: Vec<f32>,
    std1: Vec<f32>,
    q: Vec<[f32; D_MODEL]>,
    k: Vec<[f32; D_MODEL]>,
    v: Vec<[f32; D_MODEL]>,
    /// attention 확률 [i][j][head]
    attn: Vec<f32>,
    o: Vec<[f32; D_MODEL]>,
    h1: Vec<[f32; D_MODEL]>,
    b: Vec<[f32; D_MODEL]>,
    mean2: Vec<f32>,
    std2: Vec<f32>,
    fpre: Vec<[f32; FF]>,
    ff: Vec<[f32; FF]>,
    h2: Vec<[f32; D_MODEL]>,
}

pub struct Cache {
    n: usize,
    nb_probs: Option<Vec<[f32; NCAT]>>,
    h0: Vec<[f32; D_MODEL]>,
    layers: Vec<LayerCache>,
    pub node_logits: Vec<[f32; NCAT]>,
    pub edge_logits: Vec<[f32; EDGE_OUT]>,
    edge_in: Vec<[f32; EDGE_IN]>,
    edge_fpre: Vec<[f32; EDGE_H]>,
    edge_rows: Vec<[f32; EDGE_H]>,
}

fn layer_norm(x: &[f32; D_MODEL], g: &[f32], b: &[f32], out: &mut [f32; D_MODEL], mean: &mut f32, std: &mut f32) {
    let n = D_MODEL as f32;
    let m = x.iter().sum::<f32>() / n;
    let var = x.iter().map(|v| (v - m) * (v - m)).sum::<f32>() / n;
    let s = (var + 1e-5).sqrt();
    *mean = m;
    *std = s;
    for i in 0..D_MODEL {
        out[i] = g[i] * (x[i] - m) / s + b[i];
    }
}

impl Model {
    fn embed(&self, s: &Sample, nb_probs: Option<&Vec<[f32; NCAT]>>) -> Vec<[f32; D_MODEL]> {
        let n = s.feat.len();
        let mut h0 = vec![[0.0f32; D_MODEL]; n];
        for i in 0..n {
            let mut e = [0.0f32; D_MODEL];
            matvec(&self.wemb, D_MODEL, FIN, &s.feat[i], &self.bemb, &mut e);
            let mut pe = [0.0f32; D_MODEL];
            pos_enc(s.nx[i], s.ny[i], &mut pe);
            for d in 0..D_MODEL {
                e[d] += pe[d];
            }
            if let Some(p) = nb_probs {
                let mut extra = [0.0f32; D_MODEL];
                matvec(&self.wnb, D_MODEL, NCAT, &p[i], &self.bnb, &mut extra);
                for d in 0..D_MODEL {
                    e[d] += extra[d] * 0.5;
                }
            }
            h0[i] = e;
        }
        h0
    }

    pub fn forward(&self, s: &Sample, nb_probs: Option<&Vec<[f32; NCAT]>>) -> Cache {
        let n = s.feat.len();
        let h0 = self.embed(s, nb_probs);
        let mut bias = vec![0f32; n * n];
        for &(a, b) in s.adj {
            if a < n && b < n && a != b {
                bias[a * n + b] += 1.6;
                bias[b * n + a] += 1.6;
            }
        }
        let scale = 1.0 / (HEAD_DIM as f32).sqrt();
        let mut layers: Vec<LayerCache> = Vec::new();
        let mut h = h0.clone();
        for l in &self.layers {
            let mut lc = LayerCache {
                h_in: h.clone(),
                a: vec![[0.0; D_MODEL]; n],
                mean1: vec![0.0; n],
                std1: vec![0.0; n],
                q: vec![[0.0; D_MODEL]; n],
                k: vec![[0.0; D_MODEL]; n],
                v: vec![[0.0; D_MODEL]; n],
                attn: vec![0.0; n * n * N_HEADS],
                o: vec![[0.0; D_MODEL]; n],
                h1: vec![[0.0; D_MODEL]; n],
                b: vec![[0.0; D_MODEL]; n],
                mean2: vec![0.0; n],
                std2: vec![0.0; n],
                fpre: vec![[0.0; FF]; n],
                ff: vec![[0.0; FF]; n],
                h2: vec![[0.0; D_MODEL]; n],
            };
            for i in 0..n {
                let (mut m, mut sd) = (0.0, 0.0);
                layer_norm(&h[i], &l.ln1g, &l.ln1b, &mut lc.a[i], &mut m, &mut sd);
                lc.mean1[i] = m;
                lc.std1[i] = sd;
                matvec(&l.wq, D_MODEL, D_MODEL, &lc.a[i], &l.bq, &mut lc.q[i]);
                matvec(&l.wk, D_MODEL, D_MODEL, &lc.a[i], &l.bk, &mut lc.k[i]);
                matvec(&l.wv, D_MODEL, D_MODEL, &lc.a[i], &l.bv, &mut lc.v[i]);
            }
            for i in 0..n {
                for hh in 0..N_HEADS {
                    let off = hh * HEAD_DIM;
                    let mut sc = vec![0f32; n];
                    for j in 0..n {
                        let mut sum = 0.0;
                        for d in 0..HEAD_DIM {
                            sum += lc.q[i][off + d] * lc.k[j][off + d];
                        }
                        sc[j] = sum * scale + bias[i * n + j];
                    }
                    softmax(&mut sc);
                    for j in 0..n {
                        lc.attn[(i * n + j) * N_HEADS + hh] = sc[j];
                        let w = sc[j];
                        for d in 0..HEAD_DIM {
                            lc.o[i][off + d] += w * lc.v[j][off + d];
                        }
                    }
                }
            }
            for i in 0..n {
                let mut y = [0.0f32; D_MODEL];
                matvec(&l.wo, D_MODEL, D_MODEL, &lc.o[i], &l.bo, &mut y);
                for d in 0..D_MODEL {
                    lc.h1[i][d] = h[i][d] + y[d];
                }
                let (mut m2, mut s2) = (0.0, 0.0);
                layer_norm(&lc.h1[i], &l.ln2g, &l.ln2b, &mut lc.b[i], &mut m2, &mut s2);
                lc.mean2[i] = m2;
                lc.std2[i] = s2;
                matvec(&l.w1, FF, D_MODEL, &lc.b[i], &l.b1, &mut lc.fpre[i]);
                for k in 0..FF {
                    lc.ff[i][k] = gelu(lc.fpre[i][k]);
                }
                let mut z = [0.0f32; D_MODEL];
                matvec(&l.w2, D_MODEL, FF, &lc.ff[i], &l.b2, &mut z);
                for d in 0..D_MODEL {
                    lc.h2[i][d] = lc.h1[i][d] + z[d];
                }
            }
            h = lc.h2.clone();
            layers.push(lc);
        }
        let mut node_logits = vec![[0.0f32; NCAT]; n];
        for i in 0..n {
            matvec(&self.wc, NCAT, D_MODEL, &h[i], &self.bc, &mut node_logits[i]);
        }
        let ne = s.edges.len();
        let mut edge_in = vec![[0.0f32; EDGE_IN]; ne];
        let mut edge_fpre = vec![[0.0f32; EDGE_H]; ne];
        let mut edge_rows = vec![[0.0f32; EDGE_H]; ne];
        let mut edge_logits = vec![[0.0f32; EDGE_OUT]; ne];
        for (k, &(a, b, g)) in s.edges.iter().enumerate() {
            let ia = a.min(n - 1);
            let ib = b.min(n - 1);
            let mut x = [0.0f32; EDGE_IN];
            x[..D_MODEL].copy_from_slice(&h[ia]);
            x[D_MODEL..2 * D_MODEL].copy_from_slice(&h[ib]);
            for d in 0..D_MODEL {
                x[2 * D_MODEL + d] = h[ia][d] * h[ib][d];
            }
            x[3 * D_MODEL..].copy_from_slice(&g);
            edge_in[k] = x;
            matvec(&self.we1, EDGE_H, EDGE_IN, &x, &self.be1, &mut edge_fpre[k]);
            for d in 0..EDGE_H {
                edge_rows[k][d] = gelu(edge_fpre[k][d]);
            }
            matvec(&self.we2, EDGE_OUT, EDGE_H, &edge_rows[k], &self.be2, &mut edge_logits[k]);
        }
        Cache { n, nb_probs: nb_probs.cloned(), h0, layers, node_logits, edge_logits, edge_in, edge_fpre, edge_rows }
    }

    pub fn node_probs(&self, c: &Cache) -> Vec<[f32; NCAT]> {
        let mut out = vec![[0.0f32; NCAT]; c.n];
        for i in 0..c.n {
            let mut v = c.node_logits[i];
            softmax(&mut v);
            out[i] = v;
        }
        out
    }

    /// 1차 분류 확률의 이웃 평균 (두 번째 패스 입력).
    pub fn neighbor_prior(s: &Sample, probs: &[[f32; NCAT]]) -> Vec<[f32; NCAT]> {
        let n = s.feat.len();
        let mut sum = vec![[0.0f32; NCAT]; n];
        let mut cnt = vec![0f32; n];
        for &(a, b) in s.adj {
            if a < n && b < n {
                for c in 0..NCAT {
                    sum[a][c] += probs[b][c];
                    sum[b][c] += probs[a][c];
                }
                cnt[a] += 1.0;
                cnt[b] += 1.0;
            }
        }
        let mut out = vec![[0.0f32; NCAT]; n];
        for i in 0..n {
            if cnt[i] > 0.0 {
                for c in 0..NCAT {
                    out[i][c] = sum[i][c] / cnt[i];
                }
            }
        }
        out
    }

    /* ── 역전파 ─────────────────────────────────────────────────────── */

    /// dnode: dL/d(노드 로짓), ddir: dL/d(방향 로짓), dmed: dL/d(매체 로짓)
    pub fn backward(&self, s: &Sample, c: &Cache, dnode: &[[f32; NCAT]], ddir: &[f32], dmed: &[[f32; NMED]], g: &mut Model) {
        let n = c.n;
        let ne = s.edges.len();
        let last = c.layers.len().saturating_sub(1);
        let h_final = |i: usize| -> [f32; D_MODEL] {
            if c.layers.is_empty() {
                c.h0[i]
            } else {
                c.layers[last].h2[i]
            }
        };
        let mut dh = vec![[0.0f32; D_MODEL]; n];
        // ── 분류 머리 ──
        for i in 0..n {
            let hi = h_final(i);
            for cat in 0..NCAT {
                let d = dnode[i][cat];
                if d == 0.0 {
                    continue;
                }
                g.bc[cat] += d;
                for d2 in 0..D_MODEL {
                    g.wc[cat * D_MODEL + d2] += d * hi[d2];
                    dh[i][d2] += d * self.wc[cat * D_MODEL + d2];
                }
            }
        }
        // ── 연결 머리 ──
        let mut d_edge_h = vec![[0.0f32; D_MODEL]; n];
        for k in 0..ne {
            let (a, b, _) = s.edges[k];
            let ia = a.min(n - 1);
            let ib = b.min(n - 1);
            let mut dlog = [0.0f32; EDGE_OUT];
            dlog[0] = ddir.get(k).copied().unwrap_or(0.0);
            for m in 0..NMED {
                dlog[1 + m] = dmed.get(k).map(|v| v[m]).unwrap_or(0.0);
            }
            let mut drows = [0.0f32; EDGE_H];
            for o in 0..EDGE_OUT {
                let d = dlog[o];
                if d == 0.0 {
                    continue;
                }
                g.be2[o] += d;
                for r in 0..EDGE_H {
                    g.we2[o * EDGE_H + r] += d * c.edge_rows[k][r];
                    drows[r] += d * self.we2[o * EDGE_H + r];
                }
            }
            let mut dpre = [0.0f32; EDGE_H];
            for r in 0..EDGE_H {
                dpre[r] = drows[r] * gelu_grad(c.edge_fpre[k][r]);
                g.be1[r] += dpre[r];
            }
            let mut dx = [0.0f32; EDGE_IN];
            for r in 0..EDGE_H {
                if dpre[r] == 0.0 {
                    continue;
                }
                let row = &self.we1[r * EDGE_IN..r * EDGE_IN + EDGE_IN];
                for ci in 0..EDGE_IN {
                    g.we1[r * EDGE_IN + ci] += dpre[r] * c.edge_in[k][ci];
                    dx[ci] += dpre[r] * row[ci];
                }
            }
            let ha = h_final(ia);
            let hb = h_final(ib);
            for d in 0..D_MODEL {
                d_edge_h[ia][d] += dx[d] + dx[2 * D_MODEL + d] * hb[d];
                d_edge_h[ib][d] += dx[D_MODEL + d] + dx[2 * D_MODEL + d] * ha[d];
            }
        }
        for i in 0..n {
            for d in 0..D_MODEL {
                dh[i][d] += d_edge_h[i][d];
            }
        }
        // ── 층 역순 ──
        for li in (0..c.layers.len()).rev() {
            let lc = &c.layers[li];
            let lw = &self.layers[li];
            let gw = &mut g.layers[li];
            let scale = 1.0 / (HEAD_DIM as f32).sqrt();
            let mut dh1_all = vec![[0.0f32; D_MODEL]; n];
            let mut dO_all = vec![[0.0f32; D_MODEL]; n];
            // 1단: FFN + LN2 + 잔차
            for i in 0..n {
                let mut dff = [0.0f32; FF];
                let mut db = [0.0f32; D_MODEL];
                for d in 0..D_MODEL {
                    let dz = dh[i][d];
                    gw.b2[d] += dz;
                    for f in 0..FF {
                        gw.w2[d * FF + f] += dz * lc.ff[i][f];
                        dff[f] += dz * lw.w2[d * FF + f];
                    }
                }
                for f in 0..FF {
                    let dp = dff[f] * gelu_grad(lc.fpre[i][f]);
                    gw.b1[f] += dp;
                    for d in 0..D_MODEL {
                        gw.w1[f * D_MODEL + d] += dp * lc.b[i][d];
                        db[d] += dp * lw.w1[f * D_MODEL + d];
                    }
                }
                let mean_db = db.iter().sum::<f32>() / D_MODEL as f32;
                let mut xhat = [0.0f32; D_MODEL];
                for d in 0..D_MODEL {
                    xhat[d] = (lc.h1[i][d] - lc.mean2[i]) / lc.std2[i];
                }
                let mean_dx = db.iter().zip(xhat.iter()).map(|(a, b)| a * b).sum::<f32>() / D_MODEL as f32;
                for d in 0..D_MODEL {
                    gw.ln2g[d] += db[d] * xhat[d];
                    gw.ln2b[d] += db[d];
                    dh1_all[i][d] = dh[i][d] + lw.ln2g[d] / lc.std2[i] * (db[d] - mean_db - xhat[d] * mean_dx);
                }
                // h1 → y (attention 출력)
                for d in 0..D_MODEL {
                    let dy = dh1_all[i][d];
                    gw.bo[d] += dy;
                    for cc in 0..D_MODEL {
                        gw.wo[d * D_MODEL + cc] += dy * lc.o[i][cc];
                        dO_all[i][cc] += dy * lw.wo[d * D_MODEL + cc];
                    }
                }
            }
            // 2단: dV (모든 행의 기여 합)
            let mut dV = vec![[0.0f32; D_MODEL]; n];
            for i in 0..n {
                for hh in 0..N_HEADS {
                    let off = hh * HEAD_DIM;
                    for j in 0..n {
                        let p = lc.attn[(i * n + j) * N_HEADS + hh];
                        if p == 0.0 {
                            continue;
                        }
                        for d in 0..HEAD_DIM {
                            dV[j][off + d] += p * dO_all[i][off + d];
                        }
                    }
                }
            }
            // 3단: dQ, dK, softmax 야코비안, LN1
            let mut dA_all = vec![[0.0f32; D_MODEL]; n];
            for i in 0..n {
                let mut dQ = [0.0f32; D_MODEL];
                let mut dK = [0.0f32; D_MODEL];
                for hh in 0..N_HEADS {
                    let off = hh * HEAD_DIM;
                    let mut dS = vec![0.0f32; n];
                    for j in 0..n {
                        let mut dp = 0.0;
                        for d in 0..HEAD_DIM {
                            dp += dO_all[i][off + d] * lc.v[j][off + d];
                        }
                        dS[j] = dp;
                    }
                    let mut dot = 0.0;
                    for j in 0..n {
                        dot += dS[j] * lc.attn[(i * n + j) * N_HEADS + hh];
                    }
                    for j in 0..n {
                        let p = lc.attn[(i * n + j) * N_HEADS + hh];
                        dS[j] = p * (dS[j] - dot);
                    }
                    for j in 0..n {
                        let ds = dS[j];
                        if ds == 0.0 {
                            continue;
                        }
                        for d in 0..HEAD_DIM {
                            dQ[off + d] += ds * lc.k[j][off + d] * scale;
                            dK[off + d] += ds * lc.q[i][off + d] * scale;
                        }
                    }
                }
                for d in 0..D_MODEL {
                    gw.bq[d] += dQ[d];
                    gw.bk[d] += dK[d];
                    for cc in 0..D_MODEL {
                        gw.wq[d * D_MODEL + cc] += dQ[d] * lc.a[i][cc];
                        gw.wk[d * D_MODEL + cc] += dK[d] * lc.a[i][cc];
                        dA_all[i][cc] += dQ[d] * lw.wq[d * D_MODEL + cc] + dK[d] * lw.wk[d * D_MODEL + cc];
                    }
                }
            }
            // dV → bv, wv, 그리고 A[j] 로
            for j in 0..n {
                for d in 0..D_MODEL {
                    let dv = dV[j][d];
                    if dv == 0.0 {
                        continue;
                    }
                    gw.bv[d] += dv;
                    for cc in 0..D_MODEL {
                        gw.wv[d * D_MODEL + cc] += dv * lc.a[j][cc];
                        dA_all[j][cc] += dv * lw.wv[d * D_MODEL + cc];
                    }
                }
            }
            // LN1 + 잔차
            let mut dh_in = vec![[0.0f32; D_MODEL]; n];
            for i in 0..n {
                let dA = dA_all[i];
                let mean_da = dA.iter().sum::<f32>() / D_MODEL as f32;
                let mut xhat1 = [0.0f32; D_MODEL];
                for d in 0..D_MODEL {
                    xhat1[d] = (lc.h_in[i][d] - lc.mean1[i]) / lc.std1[i];
                }
                let mean_dx1 = dA.iter().zip(xhat1.iter()).map(|(a, b)| a * b).sum::<f32>() / D_MODEL as f32;
                for d in 0..D_MODEL {
                    gw.ln1g[d] += dA[d] * xhat1[d];
                    gw.ln1b[d] += dA[d];
                    dh_in[i][d] = dh1_all[i][d] + lw.ln1g[d] / lc.std1[i] * (dA[d] - mean_da - xhat1[d] * mean_dx1);
                }
            }
            dh = dh_in;
        }
        // ── 임베딩 + 이웃 문맥 ──
        for i in 0..n {
            for d in 0..D_MODEL {
                let dv = dh[i][d];
                if dv == 0.0 {
                    continue;
                }
                g.bemb[d] += dv;
                for f in 0..FIN {
                    g.wemb[d * FIN + f] += dv * s.feat[i][f];
                }
                if let Some(p) = &c.nb_probs {
                    g.bnb[d] += dv * 0.5;
                    for cat in 0..NCAT {
                        g.wnb[d * NCAT + cat] += dv * 0.5 * p[i][cat];
                    }
                }
            }
        }
    }
}

/// 모델 사본의 모든 값을 0 으로 (기울기 버퍼로 쓸 때).
pub fn zero_params(m: &mut Model) {
    for p in m.params_mut() {
        for v in p.iter_mut() {
            *v = 0.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> (Vec<[f32; FIN]>, Vec<f32>, Vec<f32>, Vec<(usize, usize)>, Vec<(usize, usize, [f32; EDGE_GEOM])>) {
        let mut rng = Rng::new(11);
        let n = 4;
        let mut feat = Vec::new();
        for _ in 0..n {
            let mut f = [0.0f32; FIN];
            for k in 0..FIN {
                f[k] = if k % 6 == 0 { 1.0 } else { 0.0 };
            }
            f[12] = rng.unit();
            feat.push(f);
        }
        let nx: Vec<f32> = (0..n).map(|i| i as f32 / n as f32).collect();
        let ny: Vec<f32> = (0..n).map(|i| 1.0 - i as f32 / n as f32).collect();
        let adj = vec![(0, 1), (1, 2), (2, 3)];
        let mut edges = Vec::new();
        for (k, &(a, b)) in adj.iter().enumerate() {
            let mut g = [0.0f32; EDGE_GEOM];
            g[0] = 0.2;
            g[1] = -0.1 * k as f32;
            g[2] = 0.25;
            g[3] = 1.0;
            g[4 + k] = 1.0;
            edges.push((a, b, g));
        }
        (feat, nx, ny, adj, edges)
    }

    #[test]
    fn gradient_matches_numeric() {
        let (feat, nx, ny, adj, edges) = fixture();
        let sample = Sample { feat: &feat, nx: &nx, ny: &ny, adj: &adj, edges: &edges };
        let n = feat.len();
        let ne = edges.len();
        let mut rng = Rng::new(5);
        let mut wnode = vec![[0.0f32; NCAT]; n];
        let mut wdir = vec![0.0f32; ne];
        let mut wmed = vec![[0.0f32; NMED]; ne];
        for i in 0..n {
            for c in 0..NCAT {
                wnode[i][c] = rng.normal();
            }
        }
        for k in 0..ne {
            wdir[k] = rng.normal();
            for m in 0..NMED {
                wmed[k][m] = rng.normal();
            }
        }
        let loss = |m: &Model| -> f32 {
            let c = m.forward(&sample, None);
            let mut l = 0.0f32;
            for i in 0..n {
                for k in 0..NCAT {
                    l += c.node_logits[i][k] * wnode[i][k];
                }
            }
            for k in 0..ne {
                l += c.edge_logits[k][0] * wdir[k];
                for m in 0..NMED {
                    l += c.edge_logits[k][1 + m] * wmed[k][m];
                }
            }
            l
        };
        let mut model = Model::random(3);
        // 작은 가중치로 수치 안정
        for p in model.params_mut() {
            for v in p.iter_mut() {
                *v *= 0.6;
            }
        }
        let c = model.forward(&sample, None);
        let mut g = Model::zeros();
        zero_params(&mut g);
        model.backward(&sample, &c, &wnode, &wdir, &wmed, &mut g);

        let eps = 1e-2f32;
        let mut checked = 0;
        let mut worst = 0.0f32;
        // 각 파라미터 묶음에서 몇 개씩 검사
        let idxs: Vec<(usize, usize)> = vec![
            (0, 3), (0, 20), (1, 1), (2, 5), (4, 7), (5, 2), (9, 11), (12, 0), (20, 30), (30, 4), (40, 9), (50, 2), (60, 1),
        ];
        for &(pi, ii) in &idxs {
            if pi >= model.params().len() || ii >= model.params()[pi].len() {
                continue;
            }
            let mut plus = model.clone();
            let mut minus = model.clone();
            {
                let mut pp = plus.params_mut();
                if ii >= pp[pi].len() {
                    continue;
                }
                pp[pi][ii] += eps;
            }
            {
                let mut mm = minus.params_mut();
                if ii >= mm[pi].len() {
                    continue;
                }
                mm[pi][ii] -= eps;
            }
            let num = (loss(&plus) - loss(&minus)) / (2.0 * eps);
            let ana = g.params()[pi][ii];
            let diff = (num - ana).abs() / num.abs().max(ana.abs()).max(1e-3);
            worst = worst.max(diff);
            checked += 1;
            assert!(
                diff < 0.08,
                "파라미터 묶음 {}[{}]: 해석 {:.5} vs 수치 {:.5}",
                pi,
                ii,
                ana,
                num
            );
        }
        assert!(checked >= 8);
        println!("gradient check: {} entries, worst rel err {:.4}", checked, worst);
    }

    #[test]
    fn save_load_roundtrip() {
        let m = Model::random(9);
        let bytes = m.save();
        let m2 = Model::load(&bytes).expect("load");
        let a = m.params();
        let b = m2.params();
        assert_eq!(a.len(), b.len());
        for (x, y) in a.iter().zip(b.iter()) {
            assert_eq!(x.len(), y.len());
            assert!((x[0] - y[0]).abs() < 1e-6);
        }
        assert!(Model::load(&[1, 2, 3]).is_none());
    }
}
