//! 흐름 계통(루프) 묶기 — 같은 매체로 이어진 연결을 한 계통으로 모은다.
//!
//! 색이 있는 도면은 선 색이 매체를 알려 주고(파랑=냉각수, 갈색=회 …),
//! 흑백 도면은 Transformer 가 양 끝 부품 종류로 매체를 판단한다.
//! 같은 매체로 이어진 연결을 합치고, 설비(열교환기·냉동기·공조기·보일러)에서
//! 매체가 바뀌면 계통도 나뉜다 → 화면에서 계통마다 다른 색으로 흐른다.

use crate::brain::{Inference, CATS};
use crate::color::{shade, MEDIUMS};
use crate::graph::Graph;

pub const UNKNOWN: usize = 11;

#[derive(Clone, Debug)]
pub struct Loop {
    pub id: usize,
    pub medium: usize,
    pub name: String,
    pub color: [u8; 3],
    pub edges: Vec<usize>,
    pub nodes: Vec<usize>,
    /// "냉각탑 → 냉각수 펌프 → 냉동기"
    pub path: String,
}

pub struct Loops {
    pub loops: Vec<Loop>,
    pub node_loop: Vec<usize>,
    pub edge_loop: Vec<usize>,
}

struct Uf {
    p: Vec<usize>,
}

impl Uf {
    fn new(n: usize) -> Uf {
        Uf { p: (0..n).collect() }
    }
    fn find(&mut self, x: usize) -> usize {
        let mut r = x;
        while self.p[r] != r {
            r = self.p[r];
        }
        let mut c = x;
        while self.p[c] != c {
            let n = self.p[c];
            self.p[c] = r;
            c = n;
        }
        r
    }
    fn union(&mut self, a: usize, b: usize) {
        let (ra, rb) = (self.find(a), self.find(b));
        if ra != rb {
            self.p[rb] = ra;
        }
    }
}

pub fn build(g: &Graph, inf: &Inference) -> Loops {
    let ne = g.edges.len();
    let nn = g.nodes.len();
    let mut uf = Uf::new(ne);
    // 같은 부품에 붙고 매체가 같으면(또는 한쪽이 미상) 같은 계통
    for i in 0..ne {
        let mi = inf.edges.get(i).map(|e| e.medium).unwrap_or(UNKNOWN);
        for j in i + 1..ne {
            let mj = inf.edges.get(j).map(|e| e.medium).unwrap_or(UNKNOWN);
            if mi != mj && mi != UNKNOWN && mj != UNKNOWN {
                continue;
            }
            let share = g.edges[i].a == g.edges[j].a
                || g.edges[i].a == g.edges[j].b
                || g.edges[i].b == g.edges[j].a
                || g.edges[i].b == g.edges[j].b;
            if share {
                uf.union(i, j);
            }
        }
    }
    let mut groups: Vec<(usize, Vec<usize>)> = Vec::new();
    for i in 0..ne {
        let r = uf.find(i);
        match groups.iter_mut().find(|(id, _)| *id == r) {
            Some((_, v)) => v.push(i),
            None => groups.push((r, vec![i])),
        }
    }
    groups.sort_by_key(|(_, v)| std::cmp::Reverse(v.len()));

    // 계통마다 매체 다수결 + 이름 + 색
    let chromatic = g.nodes.iter().any(|n| n.sat > 0.22) || g.edges.iter().any(|e| crate::color::is_chromatic(e.color));
    let mut loops: Vec<Loop> = Vec::new();
    let mut edge_loop = vec![0usize; ne];
    for (k, (_, idxs)) in groups.iter().enumerate() {
        let mut votes = [0usize; crate::color::NMED];
        let mut acc = [0f32; 3];
        let mut accn = 0f32;
        for &e in idxs {
            let m = inf.edges.get(e).map(|x| x.medium).unwrap_or(UNKNOWN);
            votes[m] += 1;
            let c = g.edges[e].color;
            acc[0] += c[0] as f32;
            acc[1] += c[1] as f32;
            acc[2] += c[2] as f32;
            accn += 1.0;
        }
        let mut medium = 0usize;
        let mut bn = 0usize;
        for m in 0..crate::color::NMED {
            if votes[m] > bn && m != UNKNOWN {
                bn = votes[m];
                medium = m;
            }
        }
        let mut nodes: Vec<usize> = Vec::new();
        for &e in idxs {
            for n in [g.edges[e].a, g.edges[e].b] {
                if !nodes.contains(&n) {
                    nodes.push(n);
                }
            }
        }
        // 계통 이름: 매체 + 대표 부품
        let mut counts = vec![0usize; CATS.len()];
        for &n in &nodes {
            if let Some(x) = inf.nodes.get(n) {
                counts[x.category] += 1;
            }
        }
        let mut cl: Vec<(usize, usize)> = counts
            .iter()
            .enumerate()
            .map(|(c, &k)| (c, k))
            .filter(|(c, k)| *k > 0 && !matches!(CATS[*c].name, "instrument" | "piping" | "duct"))
            .collect();
        cl.sort_by(|a, b| b.1.cmp(&a.1));
        let parts: Vec<String> = cl.iter().take(3).map(|&(c, _)| CATS[c].ko.to_string()).collect();
        let mut name = format!("{} 계통", MEDIUMS[medium].ko);
        if !parts.is_empty() {
            name = format!("{} · {}", name, parts.join(", "));
        }
        // 색: 컬러 도면이면 실제 선 색, 흑백이면 매체 기본색
        let mut base = if chromatic && accn > 0.0 {
            [(acc[0] / accn) as u8, (acc[1] / accn) as u8, (acc[2] / accn) as u8]
        } else {
            MEDIUMS[medium].color
        };
        // 거의 무채색(흑백 도면)이면 매체 기본색으로 — 흐르는 펄스가 또렷해진다
        if crate::color::chroma(base) < 0.10 {
            base = MEDIUMS[medium].color;
        }
        let k2 = 1.0 - 0.09 * (k % 4) as f32;
        let color = shade(base, k2);
        // 흐름 순서: 단계 높은 순 → 낮은 순 (Source → Sink)
        let mut ordered: Vec<usize> = nodes.clone();
        ordered.sort_by_key(|&n| {
            let st = inf.nodes.get(n).map(|x| x.stage).unwrap_or(0);
            let cx = g.nodes[n].cx() as i32;
            (st, cx)
        });
        let mut seen: Vec<String> = Vec::new();
        for &n in &ordered {
            if let Some(x) = inf.nodes.get(n) {
                if !matches!(CATS[x.category].name, "instrument") {
                    seen.push(x.label.clone());
                }
            }
        }
        seen.dedup();
        let path = seen.join(" → ");
        let loop_id = loops.len();
        for &e in idxs {
            edge_loop[e] = loop_id;
        }
        loops.push(Loop { id: loops.len(), medium, name, color, edges: idxs.clone(), nodes, path });
    }
    // 미상끼리만 모인 자투리는 마지막 계통에 붙인다
    if loops.len() > 1 {
        let small: Vec<usize> = loops
            .iter()
            .filter(|l| l.medium == UNKNOWN || l.edges.len() <= 1)
            .map(|l| l.id)
            .collect();
        if small.len() == loops.len() {
            // 전부 미상: 색만 다르게 두고 통합은 하지 않는다
        }
    }
    let mut node_loop = vec![usize::MAX; nn];
    for l in &loops {
        for &n in &l.nodes {
            node_loop[n] = l.id;
        }
    }
    for v in node_loop.iter_mut() {
        if *v == usize::MAX {
            *v = 0;
        }
    }
    Loops { loops, node_loop, edge_loop }
}

/// 재작도·리포트용 계통별 요약 줄.
pub fn summary(g: &Graph, inf: &Inference, loops: &Loops) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for l in &loops.loops {
        if l.edges.is_empty() {
            continue;
        }
        let mut arrows = 0;
        for &e in &l.edges {
            if g.edges[e].arrow {
                arrows += 1;
            }
        }
        out.push(format!(
            "{} ({}) — 연결 {}개 · 방향 확인 {}개\n   {}",
            l.name,
            MEDIUMS[l.medium].en,
            l.edges.len(),
            arrows,
            if l.path.is_empty() { "경로 미상".to_string() } else { l.path.clone() }
        ));
    }
    let (arrow, total) = (g.edges.iter().filter(|e| e.arrow).count(), g.edges.len());
    out.push(format!("전체 연결 {}개 중 화살표로 방향 확인 {}개 · 계통 {}개", total, arrow, loops.loops.len()));
    out
}
