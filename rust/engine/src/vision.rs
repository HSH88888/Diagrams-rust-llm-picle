//! v2.0.2 — 2단계 하이브리드 판독.
//!
//! 1단계(`lines.rs`)는 종이의 모든 획을 95~99% 따라가 선을 남긴다. 2단계는
//! 비전 모델(Qwen3.5-4B)이 사진에서 읽은 **진짜 부품 이름과 흐름 방향**을
//! 그 선 위에 앉힌다. 이 모듈은 그 사이의 계약이다:
//!
//!   * `PROMPT` — 모델에게 보내는 판독 지시문(구조화 JSON만 내놓게 한다)
//!   * `parse` — 모델 답(설명·```json 담요 섞임)에서 판독 결과를 꺼낸다
//!   * `apply` — 판독 결과를 1단계 그래프에 앉힌다(이름·종류·흐름·과검출 억제)
//!
//! 모델이 없거나 답이 깨져도 1단계 결과는 그대로 남는다( `active == false` ).

use crate::brain::{self, Inference};
use crate::graph::Graph;
use crate::json::{self, Value};

/// 부품 이름표 하나 — 모델이 읽은 그대로.
#[derive(Clone, Debug)]
pub struct Component {
    pub label: String,
    /// 모델이 준 종류(자유 문자열: "transformer", "펌프", "CB" …)
    pub kind: String,
    /// 사진 픽셀 좌표 [x, y, w, h]
    pub bbox: [f32; 4],
    pub conf: f32,
}

/// 흐름 하나 — "어디서 어디로".
#[derive(Clone, Debug)]
pub struct Flow {
    pub from: String,
    pub to: String,
    pub medium: String,
    pub conf: f32,
}

#[derive(Clone, Debug, Default)]
pub struct Reply {
    pub title: String,
    /// v2.0.2 — 이 회로/계통도가 무엇인지와 전체 흐름을 한국어 2~3문장으로 쓴 해석
    pub summary: String,
    pub components: Vec<Component>,
    pub flows: Vec<Flow>,
    /// 답에서 읽지 못한 줄 수(진단용)
    pub dropped: usize,
}

/// 도면에 실제로 앉힌 결과 — 화면·리포트가 그대로 쓴다.
#[derive(Clone, Debug, Default)]
pub struct Applied {
    /// 1단계 상자에 이름을 앉힌 수
    pub matched: usize,
    /// 1단계에 없던 부품(이름표로만 표시)
    pub extra: usize,
    /// 흐름을 선에 앉힌 수
    pub flows: usize,
    /// 흐름은 읽혔지만 잇는 선·끝점을 못 찾은 수
    pub flows_lost: usize,
    /// 이름이 1단계 추정과 달랐던 수(모델이 이김)
    pub relabeled: usize,
    /// 사진 밖 좌표라 버린 부품 수
    pub out_of_bounds: usize,
    pub title: String,
    /// v2.0.2 — 모델이 쓴 한국어 회로 해석(없으면 빈 문자열)
    pub summary: String,
    pub labels: Vec<Label>,
    pub links: Vec<Link>,
}

#[derive(Clone, Debug)]
pub struct Label {
    pub text: String,
    pub cat: String,
    /// 사진 픽셀 좌표
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// 1단계 상자와 맞았는가 (false 면 이름표만 찍는다)
    pub matched: bool,
    pub conf: f32,
}

/// 비전이 읽은 흐름 하나 — 선 위에 앉혔거나(끝점 좌표) 못 앉혔거나.
#[derive(Clone, Debug)]
pub struct Link {
    pub from: String,
    pub to: String,
    pub medium: String,
    /// 사진 픽셀 좌표 (시작 → 끝)
    pub ax: f32,
    pub ay: f32,
    pub bx: f32,
    pub by: f32,
    /// 앉힌 따라간 선 번호 (없으면 -1)
    pub line: i32,
    /// 그 선이 뒤집혔는가 (선의 a→b 가 흐름과 반대)
    pub reversed: bool,
    pub conf: f32,
}

/// 모델에게 보내는 지시문. 사진 크기를 알려 주어 bbox 를 픽셀로 받는다.
pub fn prompt(w: usize, h: usize) -> String {
    format!(
        "너는 산업 설비 계통도(전기 수배전·배관 P&ID·공조·블록도) 판독기다.\n\
         사진 크기는 {w} x {h} 픽셀이다. 사진에 실제로 인쇄된 것만 읽고, 없는 부품은 만들지 마라.\n\
         다음 JSON 하나만 출력하라. 설명문·인사·코드블록 표시(```)는 쓰지 마라.\n\
         {{\"title\":\"도면 제목(모르면 \\\"\\\")\",\n\
          \"summary\":\"이 회로/계통도가 무엇인지와 전체 흐름을 한국어 2~3문장으로 쉽게 설명\",\n\
          \"components\":[{{\"label\":\"인쇄된 이름 그대로(DS, PF, CB, CT, PT, L1, L2, L3, T1, M1, 변압기, 전등, 펌프, 밸브, 실린더 …)\",\n\
                          \"kind\":\"transformer|breaker|fuse|meter|busbar|panel|source|load|motor|tank|pump|valve|hx|boiler|chiller|cooling_tower|ahu|fan|duct|damper|instrument|controller|silo|hopper|blower|sensor|processor|decision|output|display|other 중 하나\",\n\
                          \"bbox\":[x,y,w,h],\"conf\":0.0}}],\n\
          \"flows\":[{{\"from\":\"시작 부품 label\",\"to\":\"도착 부품 label\",\"medium\":\"power|control|water|cooling|steam|air|signal|logic|other\",\"conf\":0.0}}]}}\n\
         규칙:\n\
         1) bbox 는 사진 픽셀 기준 [왼쪽, 위, 너비, 높이] 이고, 부품 기호(상자·원)를 감싸야 한다. 글자만 감싸지 마라.\n\
         2) label 은 사진에 인쇄된 글자를 그대로 쓴다(대소문자 유지). 읽을 수 없으면 그 부품은 넣지 마라.\n\
         3) flows 는 화살표·밸브·펌프 토출처럼 **방향이 사진에서 확인되는** 연결만 넣는다. 애매하면 넣지 마라.\n\
         4) 같은 label 이 여러 개면 뒤에 번호를 붙여 구분한다(L1-1, L1-2).\n\
         5) 최대 120개 부품, 200개 흐름까지만. 확신이 없으면 conf 를 0.5 아래로 써라.\n\
         6) summary 는 부품 이름을 죽 나열하지 말고, 이 도면이 무엇을 하는 설비인지와 \
         전력·물·공기·신호가 어디서 들어와 어디로 흐르는지를 **쉬운 한국어 2~3문장**으로 쓴다. \
         읽을 수 없으면 \\\"\\\" 로 둔다."
    )
}

fn key_of(s: &str) -> String {
    s.trim()
        .trim_matches(|c: char| c == '"' || c == '\'' || c == ':' || c == '`')
        .replace(' ', "")
        .to_lowercase()
}

fn norm_medium(s: &str) -> String {
    let k = key_of(s);
    let m = match k.as_str() {
        "power" | "전력" | "전기" | "electric" | "electricity" => "power",
        "control" | "제어" => "control",
        "water" | "냉수" | "급수" | "물" => "water",
        "cooling" | "냉각수" | "냉각" => "cooling",
        "steam" | "증기" => "steam",
        "air" | "공기" | "압축공기" => "air",
        "signal" | "신호" => "signal",
        "logic" | "로직" => "logic",
        _ => "other",
    };
    m.to_string()
}

/// 모델이 준 종류 문자열 → 엔진의 44종 이름(없으면 None).
pub fn kind_to_cat(kind: &str) -> Option<&'static str> {
    let k = key_of(kind);
    let hit = match k.as_str() {
        "transformer" | "tr" | "변압기" | "변성기" => "transformer",
        "breaker" | "cb" | "vcb" | "acb" | "mccb" | "차단기" => "breaker",
        "fuse" | "pf" | "전력퓨즈" | "퓨즈" => "protect",
        "relay" | "ocr" | "계전기" | "보호계전기" => "protect",
        "meter" | "계량기" | "계량" => "meter",
        "busbar" | "bus" | "모선" | "l1" | "l2" | "l3" => "busbar",
        "panel" | "mcc" | "배전반" | "분전반" => "panel",
        "source" | "utility" | "수전" | "인입" | "전원" => "source",
        "load" | "부하" | "전등" | "조명" | "히터" => "load",
        "motor" | "전동기" | "모터" | "실린더" | "cylinder" | "액추에이터" => "motor",
        "generator" | "발전기" => "generator",
        "tank" | "탱크" | "저장탱크" => "tank",
        "pump" | "펌프" => "pump",
        "valve" | "밸브" | "fcv" | "tcv" | "pcv" | "gate" | "ball" => "valve",
        "hx" | "heat_exchanger" | "열교환기" => "hx",
        "vessel" | "압력용기" | "드럼" => "vessel",
        "instrument" | "계기" | "ft" | "tt" | "pt" | "lt" | "fi" | "ti" => "instrument",
        "controller" | "제어기" | "plc" | "dcs" => "pid_controller",
        "filter" | "여과기" | "스트레이너" => "filter",
        "compressor" | "압축기" => "compressor",
        "cooling_tower" | "냉각탑" | "ct" => "cooling_tower",
        "chiller" | "냉동기" => "chiller",
        "boiler" | "보일러" => "boiler",
        "ahu" | "공조기" => "ahu",
        "header" | "헤더" | "manifold" => "header",
        "fan" | "팬" => "fan",
        "coil" | "코일" => "coil",
        "room" | "실내" | "존" => "room",
        "duct" | "덕트" => "duct",
        "hopper" | "호퍼" => "hopper",
        "silo" | "사일로" => "silo",
        "blower" | "송풍기" => "blower",
        "pond" | "저수조" | "수조" => "pond",
        "damper" | "댐퍼" => "damper",
        "input" | "입력" => "input",
        "sensor" | "센서" => "sensor",
        "processor" | "처리부" | "cpu" | "mcu" => "processor",
        "logic_controller" | "logic" => "logic_controller",
        "memory" | "메모리" => "memory",
        "decision" | "판단" | "분기" => "decision",
        "output" | "출력" => "output",
        "display" | "표시부" | "hmi" => "display",
        "comm" | "통신부" | "comms" | "communication" => "comm",
        "power_supply" | "전원부" => "power",
        _ => return None,
    };
    Some(hit)
}

fn bbox_of(v: &Value) -> Option<[f32; 4]> {
    if let Some(a) = v.as_arr() {
        if a.len() >= 4 {
            let x = a[0].as_f32()?;
            let y = a[1].as_f32()?;
            let w = a[2].as_f32()?;
            let h = a[3].as_f32()?;
            return Some([x, y, w, h]);
        }
    }
    if v.as_obj().is_some() {
        let x = v.get("x")?.as_f32()?;
        let y = v.get("y")?.as_f32()?;
        let w = v.get("w").or_else(|| v.get("width"))?.as_f32()?;
        let h = v.get("h").or_else(|| v.get("height"))?.as_f32()?;
        return Some([x, y, w, h]);
    }
    None
}

fn name_of(v: &Value) -> Option<String> {
    for k in ["label", "name", "tag", "부품", "이름"] {
        if let Some(s) = v.get(k).and_then(|x| x.as_str()) {
            let t = s.trim();
            if !t.is_empty() {
                return Some(t.to_string());
            }
        }
    }
    None
}

/// 모델 답 → 판독 결과. 못 읽으면 None.
pub fn parse(reply: &str) -> Option<Reply> {
    let cut = json::extract_object(reply)?;
    let v = json::parse(cut)?;
    let mut out = Reply::default();
    for k in ["title", "제목", "drawing"] {
        if let Some(t) = v.get(k).and_then(|x| x.as_str()) {
            out.title = t.trim().to_string();
            break;
        }
    }
    // v2.0.2 — 회로 해석. 모델이 다른 이름으로 내놓아도 받아 준다
    for k in ["summary", "explanation", "해석", "설명"] {
        if let Some(s) = v.get(k).and_then(|x| x.as_str()) {
            let t = s.trim();
            if !t.is_empty() {
                out.summary = t.to_string();
                break;
            }
        }
    }
    let comps = ["components", "parts", "부품"]
        .iter()
        .find_map(|k| v.get(k))
        .map(|x| x.list())
        .unwrap_or_default();
    for c in comps {
        let Some(label) = name_of(c) else {
            out.dropped += 1;
            continue;
        };
        let kind = ["kind", "type", "종류"]
            .iter()
            .find_map(|k| c.get(k).and_then(|x| x.as_str()))
            .unwrap_or("")
            .to_string();
        let bbox = ["bbox", "box", "rect", "bounds"]
            .iter()
            .find_map(|k| c.get(k).and_then(bbox_of))
            .unwrap_or([0.0, 0.0, 0.0, 0.0]);
        let conf = c
            .get("conf")
            .or_else(|| c.get("confidence"))
            .and_then(|x| x.as_f32())
            .unwrap_or(0.6);
        out.components.push(Component { label, kind, bbox, conf });
    }
    let flows = ["flows", "connections", "연결", "links"]
        .iter()
        .find_map(|k| v.get(k))
        .map(|x| x.list())
        .unwrap_or_default();
    for f in flows {
        let from = ["from", "source", "출발", "a"]
            .iter()
            .find_map(|k| f.get(k).and_then(|x| x.as_str()))
            .unwrap_or("")
            .trim()
            .to_string();
        let to = ["to", "target", "sink", "도착", "b"]
            .iter()
            .find_map(|k| f.get(k).and_then(|x| x.as_str()))
            .unwrap_or("")
            .trim()
            .to_string();
        if from.is_empty() || to.is_empty() || key_of(&from) == key_of(&to) {
            out.dropped += 1;
            continue;
        }
        let medium = ["medium", "매체", "kind"]
            .iter()
            .find_map(|k| f.get(k).and_then(|x| x.as_str()))
            .map(norm_medium)
            .unwrap_or_else(|| "other".to_string());
        let conf = f
            .get("conf")
            .or_else(|| f.get("confidence"))
            .and_then(|x| x.as_f32())
            .unwrap_or(0.6);
        out.flows.push(Flow { from, to, medium, conf });
    }
    // 해석만 있어도 쓸모가 있다(부품 없이 "이 도면은 무엇" 인지 알려 준다)
    if out.components.is_empty() && out.flows.is_empty() && out.summary.is_empty() {
        return None;
    }
    Some(out)
}

/// 판독 결과를 1단계 그래프에 앉힌다.
///
/// * 상자와 겹치는 부품은 **이름·종류를 덮어쓴다**(모델이 이긴다) → `vis = 1`
/// * 상자가 없던 부품은 이름표만 남긴다(그리기는 화면 몫)
/// * 흐름은 그 두 부품을 잇는 따라간 선을 찾아 방향을 정한다
/// * 사진 밖 좌표는 버린다
pub fn apply(g: &mut Graph, inf: &mut Inference, trace: &crate::lines::LineTrace, reply: &Reply) -> Applied {
    let mut out = Applied {
        title: reply.title.clone(),
        summary: reply.summary.clone(),
        ..Default::default()
    };
    let s = g.scale.max(1) as f32;
    let (gw, gh) = (g.w as f32, g.h as f32);
    let iw = gw / s;
    let ih = gh / s;

    // ── 1. 부품 → 상자 맞추기 ──
    // comp_node[k] = 그래프 노드 번호(맞은 경우)
    let mut comp_node: Vec<Option<usize>> = vec![None; reply.components.len()];
    let mut taken = vec![false; g.nodes.len()];
    for (k, c) in reply.components.iter().enumerate() {
        let mut b = c.bbox;
        // 정규화(0..1) 좌표로 준 경우를 받아 준다
        if b.iter().all(|v| *v >= 0.0 && *v <= 1.5) && (b[2] <= 1.0 || b[3] <= 1.0) {
            b = [b[0] * iw, b[1] * ih, b[2] * iw, b[3] * ih];
        }
        if b[2] <= 0.0 || b[3] <= 0.0 {
            b[2] = (iw * 0.03).max(4.0);
            b[3] = (ih * 0.03).max(4.0);
        }
        if b[0] < -8.0 || b[1] < -8.0 || b[0] + b[2] > iw + 8.0 || b[1] + b[3] > ih + 8.0 {
            out.out_of_bounds += 1;
            out.labels.push(Label {
                text: c.label.clone(),
                cat: kind_to_cat(&c.kind).unwrap_or("").to_string(),
                x: b[0],
                y: b[1],
                w: b[2],
                h: b[3],
                matched: false,
                conf: c.conf,
            });
            continue;
        }
        let cx = (b[0] + b[2] * 0.5) * s;
        let cy = (b[1] + b[3] * 0.5) * s;
        // 중심을 품는 가장 작은 상자 → 그것이 그 부품이다
        let mut best: Option<(usize, f32)> = None;
        for (i, n) in g.nodes.iter().enumerate() {
            if taken[i] {
                continue;
            }
            let pad = 0.35 * (n.w.max(n.h) as f32);
            if n.contains(cx, cy, pad) {
                let area = n.w as f32 * n.h as f32;
                if best.map(|(_, a)| area < a).unwrap_or(true) {
                    best = Some((i, area));
                }
            }
        }
        // 품는 상자가 없으면 IoU 로 한 번 더
        if best.is_none() {
            let mut best_iou = 0.0f32;
            for (i, n) in g.nodes.iter().enumerate() {
                if taken[i] {
                    continue;
                }
                let (nx1, ny1) = (n.x as f32, n.y as f32);
                let (nx2, ny2) = (nx1 + n.w as f32, ny1 + n.h as f32);
                let (bx1, by1) = (b[0] * s, b[1] * s);
                let (bx2, by2) = (bx1 + b[2] * s, by1 + b[3] * s);
                let ix = (nx2.min(bx2) - nx1.max(bx1)).max(0.0);
                let iy = (ny2.min(by2) - ny1.max(by1)).max(0.0);
                let inter = ix * iy;
                if inter <= 0.0 {
                    continue;
                }
                let uni = (nx2 - nx1) * (ny2 - ny1) + (bx2 - bx1) * (by2 - by1) - inter;
                let iou = if uni > 0.0 { inter / uni } else { 0.0 };
                if iou > best_iou && iou >= 0.06 {
                    best_iou = iou;
                    best = Some((i, 1.0 / iou));
                }
            }
        }
        match best {
            Some((i, _)) => {
                taken[i] = true;
                comp_node[k] = Some(i);
                let ni = inf.nodes.iter().position(|n| n.node == i);
                if let Some(nj) = ni {
                    let old_label = inf.nodes[nj].label.clone();
                    let old_cat = inf.nodes[nj].category;
                    if !c.label.is_empty() {
                        if key_of(&old_label) != key_of(&c.label) {
                            out.relabeled += 1;
                        }
                        inf.nodes[nj].label = c.label.clone();
                        g.nodes[i].label = c.label.clone();
                    }
                    if let Some(cat) = kind_to_cat(&c.kind).and_then(brain::cat_index) {
                        if cat != old_cat {
                            inf.nodes[nj].category = cat;
                            inf.nodes[nj].role = brain::CATS[cat].role;
                        }
                        // 종류가 확실하면 확신도를 올린다
                        inf.nodes[nj].conf = inf.nodes[nj].conf.max(c.conf.clamp(0.0, 1.0));
                    }
                    inf.nodes[nj].vis = 1;
                    out.matched += 1;
                }
                out.labels.push(Label {
                    text: c.label.clone(),
                    cat: kind_to_cat(&c.kind).unwrap_or("").to_string(),
                    x: b[0],
                    y: b[1],
                    w: b[2],
                    h: b[3],
                    matched: true,
                    conf: c.conf,
                });
            }
            None => {
                out.extra += 1;
                out.labels.push(Label {
                    text: c.label.clone(),
                    cat: kind_to_cat(&c.kind).unwrap_or("").to_string(),
                    x: b[0],
                    y: b[1],
                    w: b[2],
                    h: b[3],
                    matched: false,
                    conf: c.conf,
                });
            }
        }
    }

    // ── 2. 흐름 → 선 방향 ──
    // label → 사진 픽셀 좌표 (부품 중심)
    let center = |k: usize| -> (f32, f32) {
        let b = reply.components[k].bbox;
        (b[0] + b[2] * 0.5, b[1] + b[3] * 0.5)
    };
    let find_comp = |name: &str| -> Option<usize> {
        let key = key_of(name);
        reply
            .components
            .iter()
            .position(|c| key_of(&c.label) == key)
            .or_else(|| reply.components.iter().position(|c| key_of(&c.label).contains(&key) && key.len() >= 2))
    };
    for f in &reply.flows {
        let (Some(ci), Some(cj)) = (find_comp(&f.from), find_comp(&f.to)) else {
            out.flows_lost += 1;
            continue;
        };
        let (ax, ay) = center(ci);
        let (bx, by) = center(cj);
        // 이 두 부품을 잇는 따라간 선을 찾는다
        let (base_a, base_b) = (comp_node[ci].map(|i| g.nodes[i].base), comp_node[cj].map(|i| g.nodes[i].base));
        let mut line: i32 = -1;
        let mut reversed = false;
        if let (Some(ba), Some(bb)) = (base_a, base_b) {
            for (k, l) in trace.lines.iter().enumerate() {
                if l.a == ba as i32 && l.b == bb as i32 {
                    line = k as i32;
                    reversed = false;
                    break;
                }
                if l.a == bb as i32 && l.b == ba as i32 {
                    line = k as i32;
                    reversed = true;
                }
            }
        }
        // 1단계 그래프가 그 두 부품을 이어 놓았다면, 그 연결선과 가장 겹치는 따라간 선을 고른다
        if line < 0 {
            if let (Some(ia), Some(ib)) = (comp_node[ci], comp_node[cj]) {
                if let Some(eg) = g
                    .edges
                    .iter()
                    .find(|e| (e.a == ia && e.b == ib) || (e.a == ib && e.b == ia))
                {
                    let mut best = f32::MAX;
                    for (k, l) in trace.lines.iter().enumerate() {
                        if l.pts.len() < 2 {
                            continue;
                        }
                        let mid = l.pts[l.pts.len() / 2];
                        let mut dmin = f32::MAX;
                        for p in &eg.pts {
                            let d = ((p.0 - mid.0).powi(2) + (p.1 - mid.1).powi(2)).sqrt();
                            if d < dmin {
                                dmin = d;
                            }
                        }
                        if dmin < best {
                            best = dmin;
                            line = k as i32;
                            reversed = eg.a != ia;
                        }
                    }
                    // 그래프 연결선 주변 12% 안에 있는 선만 인정
                    if line >= 0 && best > g.w.min(g.h) as f32 * 0.12 {
                        line = -1;
                    }
                }
            }
        }

        if line < 0 {
            // 두 부품 **곁을 지나가는** 선을 찾는다 (선 전체가 두 중심에 가까워야 한다)
            let reach = (gw.min(gh)) * 0.16;
            let mut best = f32::MAX;
            for (k, l) in trace.lines.iter().enumerate() {
                if l.pts.len() < 2 {
                    continue;
                }
                // 이미 다른 두 부품을 잇는 선은 가져오지 않는다(엉뚱한 화살표 방지)
                if l.a >= 0 && l.b >= 0 {
                    continue;
                }
                let mut near_a = f32::MAX;
                let mut near_b = f32::MAX;
                for p in &l.pts {
                    let da = ((p.0 - ax * s).powi(2) + (p.1 - ay * s).powi(2)).sqrt();
                    let db = ((p.0 - bx * s).powi(2) + (p.1 - by * s).powi(2)).sqrt();
                    if da < near_a {
                        near_a = da;
                    }
                    if db < near_b {
                        near_b = db;
                    }
                }
                if near_a > reach || near_b > reach {
                    continue;
                }
                let score = near_a + near_b;
                if score < best {
                    best = score;
                    line = k as i32;
                    // 시작점이 from 쪽에 가까우면 정방향
                    let p0 = l.pts[0];
                    let d_start_from = ((p0.0 - ax * s).powi(2) + (p0.1 - ay * s).powi(2)).sqrt();
                    let d_start_to = ((p0.0 - bx * s).powi(2) + (p0.1 - by * s).powi(2)).sqrt();
                    reversed = d_start_to < d_start_from;
                }
            }
        }
        if line >= 0 {
            out.flows += 1;
        } else {
            out.flows_lost += 1;
        }
        out.links.push(Link {
            from: f.from.clone(),
            to: f.to.clone(),
            medium: f.medium.clone(),
            ax,
            ay,
            bx,
            by,
            line,
            reversed,
            conf: f.conf,
        });
    }
    out
}

/// 화면 요약 한 줄.
pub fn headline(a: &Applied, model: &str) -> String {
    if a.matched == 0 && a.extra == 0 {
        return format!("{model}: 읽은 부품 없음");
    }
    format!(
        "{model} 판독 · 부품 {} ({} 맞춤 · {} 새 이름표) · 흐름 {} ({} 선에 앉힘)",
        a.matched + a.extra,
        a.matched,
        a.extra,
        a.flows + a.flows_lost,
        a.flows
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reply() -> Reply {
        parse(
            r#"```json
            {"title":"수배전 계통도",
             "components":[
               {"label":"DS","kind":"source","bbox":[100,50,120,60],"conf":0.92},
               {"label":"T1","kind":"transformer","bbox":[400,50,140,70],"conf":0.9},
               {"label":"CB1","kind":"breaker","bbox":[400,300,120,60],"conf":0.88},
               {"label":"L1","kind":"busbar","bbox":[700,300,300,40],"conf":0.8}],
             "flows":[{"from":"DS","to":"T1","medium":"전력","conf":0.9},
                      {"from":"T1","to":"CB1","medium":"power","conf":0.8}]}
            ```"#,
        )
        .unwrap()
    }

    #[test]
    fn reads_the_reply() {
        let r = reply();
        assert_eq!(r.title, "수배전 계통도");
        assert_eq!(r.components.len(), 4);
        assert_eq!(r.flows.len(), 2);
        assert_eq!(r.flows[0].medium, "power");
    }

    #[test]
    fn kinds_map_to_the_engine_vocabulary() {
        assert_eq!(kind_to_cat("CB"), Some("breaker"));
        assert_eq!(kind_to_cat("변압기"), Some("transformer"));
        assert_eq!(kind_to_cat("펌프"), Some("pump"));
        assert_eq!(kind_to_cat("???"), None);
    }

    #[test]
    fn garbage_is_rejected() {
        assert!(parse("죄송합니다, 도면을 읽을 수 없습니다.").is_none());
        assert!(parse("{\"components\":[],\"flows\":[]}").is_none());
    }

    #[test]
    fn reads_the_korean_summary() {
        let r = parse(
            r#"{"title":"수배전 계통도","summary":"한전 22.9kV 를 받아 변압기로 낮춰 각 반에 보내는 수배전 계통도입니다. 전력은 DS 에서 T1 을 거쳐 CB1 을 지나 L1 모선으로 흐릅니다.",
                "components":[{"label":"DS","kind":"source","bbox":[10,10,100,60]}]}"#,
        )
        .unwrap();
        assert!(r.summary.starts_with("한전 22.9kV"));
        assert!(r.summary.ends_with("흐릅니다."));
    }

    #[test]
    fn summary_falls_back_to_explanation() {
        let r = parse(
            r#"{"explanation":"냉수 펌프가 냉각탑으로 물을 보내는 계통입니다.",
                "components":[{"label":"P1","kind":"pump","bbox":[10,10,80,80]}]}"#,
        )
        .unwrap();
        assert_eq!(r.summary, "냉수 펌프가 냉각탑으로 물을 보내는 계통입니다.");
    }

    #[test]
    fn summary_alone_is_still_a_reply() {
        let r = parse(r#"{"summary":"전등 3개를 켜는 간단한 분전반 도면입니다."}"#).unwrap();
        assert_eq!(r.components.len(), 0);
        assert!(r.summary.contains("분전반"));
        // 요약도 없으면 여전히 깨진 답이다
        assert!(parse("{\"components\":[],\"flows\":[]}").is_none());
    }

    #[test]
    fn applied_carries_the_summary() {
        let r = reply();
        let a = Applied { summary: r.summary.clone(), ..Default::default() };
        assert_eq!(a.summary, r.summary);
        // 모델이 요약을 안 줘도 기본값은 빈 문자열이다(화면은 이때 카드를 숨긴다)
        assert!(Applied::default().summary.is_empty());
    }

    #[test]
    fn prompt_asks_for_the_korean_summary() {
        let p = prompt(800, 600);
        assert!(p.contains("\"summary\""));
        assert!(p.contains("2~3문장"));
        assert!(p.contains("800 x 600"));
    }

    #[test]
    fn normalised_boxes_are_accepted() {
        let r = parse(r#"{"components":[{"label":"DS","kind":"source","bbox":[0.1,0.2,0.1,0.05]}]}"#).unwrap();
        assert_eq!(r.components[0].label, "DS");
    }
}
