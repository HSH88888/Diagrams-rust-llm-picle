//! 엔진 시험 — 누끼, 그래프, 뇌(학습 포함), 재작도, PNG 코덱.

use diagrams_engine as eng;
use eng::png::Image;

fn paper(w: usize, h: usize) -> Image {
    let mut img = Image::filled(w, h, [252, 250, 244, 255]);
    // 연한 격자 (실제 노트 사진처럼) — 누끼가 지워야 한다
    for y in 0..h {
        for x in 0..w {
            if x % 24 == 0 || y % 24 == 0 {
                img.set(x, y, [198, 208, 224, 255]);
            }
        }
    }
    img
}

fn rect(img: &mut Image, x: usize, y: usize, w: usize, h: usize, c: [u8; 4]) {
    for yy in y..y + h {
        for xx in x..x + w {
            let edge = xx < x + 2 || xx >= x + w - 2 || yy < y + 2 || yy >= y + h - 2;
            if edge {
                img.set(xx, yy, c);
            }
        }
    }
}

fn line(img: &mut Image, x1: usize, y1: usize, x2: usize, y2: usize, c: [u8; 4]) {
    let steps = (x2 - x1).max(y2 - y1).max(1);
    for i in 0..=steps {
        let x = x1 + (x2 - x1) * i / steps;
        let y = y1 + (y2 - y1) * i / steps;
        for d in 0..2 {
            if x + d < img.w && y + d < img.h {
                img.set(x + d, y + d, c);
            }
            if x < img.w && y + d < img.h {
                img.set(x, y + d, c);
            }
        }
    }
}

fn synthetic_diagram() -> Image {
    let mut img = paper(640, 400);
    let ink = [30, 34, 44, 255];
    rect(&mut img, 60, 150, 140, 70, ink);
    rect(&mut img, 400, 150, 150, 70, ink);
    rect(&mut img, 220, 150, 120, 70, ink);
    line(&mut img, 200, 185, 220, 185, ink);
    line(&mut img, 340, 185, 400, 185, ink);
    // 화살촉
    for i in 0..12 {
        for j in 0..i {
            img.set(392 - j, 185 - 6 + i, ink);
            img.set(392 - j, 185 + 6 - i, ink);
        }
    }
    img
}

#[test]
fn png_round_trip_keeps_pixels() {
    let mut img = Image::new(37, 23);
    for y in 0..23 {
        for x in 0..37 {
            img.set(x, y, [(x * 7) as u8, (y * 11) as u8, ((x + y) * 5) as u8, 255]);
        }
    }
    let enc = eng::png::encode_png(&img);
    assert!(enc.len() > 100);
    let dec = eng::png::decode_png(&enc).expect("decode");
    assert_eq!((dec.w, dec.h), (37, 23));
    for y in 0..23 {
        for x in 0..37 {
            assert_eq!(dec.get(x, y), img.get(x, y), "pixel {},{}", x, y);
        }
    }
}

#[test]
fn cutout_drops_grid_and_keeps_ink() {
    let img = synthetic_diagram();
    let cut = eng::cutout::cutout(&img);
    assert!(cut.stats.ink_ratio > 0.001, "잉크를 찾지 못했습니다: {}", cut.stats.ink_ratio);
    assert!(cut.stats.ink_ratio < 0.2, "배경을 다 잉크로 봤습니다: {}", cut.stats.ink_ratio);
    assert!(cut.stats.grid_cols + cut.stats.grid_rows > 0 || cut.stats.ink_ratio < 0.05, "격자를 지우지 못했습니다");
    // 상자 테두리 위의 점은 잉크여야 한다
    assert!(cut.is_ink(60, 180), "상자 왼쪽 테두리를 놓쳤습니다");
    assert!(!cut.is_ink(320, 60), "빈 종이를 잉크로 봤습니다");
}

#[test]
fn graph_finds_boxes_and_connection() {
    let img = synthetic_diagram();
    let cut = eng::cutout::cutout(&img);
    let g = eng::graph::build(&cut, &img, 1);
    assert!(g.nodes.len() >= 3, "상자를 {}개만 찾았습니다", g.nodes.len());
    assert!(!g.edges.is_empty(), "연결을 찾지 못했습니다");
    let connected = g.edges.iter().any(|e| {
        let (a, b) = (&g.nodes[e.a], &g.nodes[e.b]);
        a.cx() < b.cx()
    });
    assert!(connected);
}

#[test]
fn brain_names_roles_and_orders_flow() {
    let img = synthetic_diagram();
    let a = eng::analyze(&img, "/tmp/dg-test-empty.txt");
    assert!(a.inf.nodes.len() >= 3);
    assert!(!a.inf.stage_order.is_empty());
    assert!(a.inf.avg_conf > 0.2);
    assert!(a.redraw.svg.contains("<text"), "SVG 에 글자가 없습니다");
    assert!(a.redraw.display.starts_with("V|"));
}

#[test]
fn human_labels_are_learned_and_reused() {
    let path = std::env::temp_dir().join(format!("dg-learn-{}.txt", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let img = synthetic_diagram();
    let first = eng::analyze(&img, path.to_str().unwrap());
    let node = &first.graph.nodes[0];
    let key = eng::brain::node_key(node, first.graph.w, first.graph.h);
    let mut learn = eng::brain::Learn::load(path.to_str().unwrap());
    assert!(learn.append(&format!("label\t{}\t테스트 탱크", key)));
    let second = eng::analyze(&img, path.to_str().unwrap());
    let labels: Vec<String> = second.inf.nodes.iter().map(|n| n.label.clone()).collect();
    assert!(labels.iter().any(|l| l == "테스트 탱크"), "학습이 반영되지 않았습니다: {:?}", labels);
    assert!(second.learn_lines >= 1);
    let _ = std::fs::remove_file(&path);
}

#[test]
fn edge_direction_can_be_reversed_by_learning() {
    let path = std::env::temp_dir().join(format!("dg-learn-edge-{}.txt", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let img = synthetic_diagram();
    let a = eng::analyze(&img, path.to_str().unwrap());
    assert!(!a.graph.edges.is_empty());
    let e = &a.graph.edges[0];
    let ka = eng::brain::node_key(&a.graph.nodes[e.a], a.graph.w, a.graph.h);
    let kb = eng::brain::node_key(&a.graph.nodes[e.b], a.graph.w, a.graph.h);
    let mut learn = eng::brain::Learn::load(path.to_str().unwrap());
    assert!(learn.append(&format!("edge\t{}\t{}\treverse", ka, kb)));
    let b = eng::analyze(&img, path.to_str().unwrap());
    let changed = b.graph.edges.iter().any(|x| {
        let xa = eng::brain::node_key(&b.graph.nodes[x.a], b.graph.w, b.graph.h);
        let xb = eng::brain::node_key(&b.graph.nodes[x.b], b.graph.w, b.graph.h);
        xa == kb && xb == ka
    });
    assert!(changed, "뒤집기가 적용되지 않았습니다");
    let _ = std::fs::remove_file(&path);
}

#[test]
fn redraw_is_layered_and_keeps_arrows() {
    let img = synthetic_diagram();
    let a = eng::analyze(&img, "/tmp/dg-test-empty.txt");
    assert!(a.redraw.layout.len() >= 3);
    // 좌→우 단계: 연결된 노드의 x 가 뒤로 갈수록 커진다
    let mut pairs = 0;
    for e in &a.graph.edges {
        let (na, nb) = (a.redraw.layout[e.a].x, a.redraw.layout[e.b].x);
        if a.redraw.layout[e.a].rank < a.redraw.layout[e.b].rank {
            assert!(nb > na);
            pairs += 1;
        }
    }
    assert!(pairs > 0);
    assert!(a.redraw.display.contains("\nT|") || a.redraw.display.contains("T|"), "화살촉이 없습니다");
    assert!(a.redraw.png.len() > 1000);
}

#[test]
fn samples_cover_three_domains() {
    let mut contents = Vec::new();
    for i in 0..eng::sample_count() {
        let d = eng::sample_display(i);
        assert!(d.starts_with("V|"));
        assert!(d.contains("X|"), "글자가 없습니다");
        contents.push(d);
    }
    assert_ne!(contents[0], contents[1]);
    assert_ne!(contents[1], contents[2]);
}

#[test]
fn transformer_weights_are_embedded_and_used() {
    let img = synthetic_diagram();
    let a = eng::analyze(&img, "/tmp/dg-test-empty.txt");
    assert!(a.inf.model_loaded, "학습된 Transformer 가중치를 읽지 못했습니다");
    assert!(a.inf.model_params > 20000, "파라미터 {}개", a.inf.model_params);
}

#[test]
fn small_photo_is_upscaled_and_edges_keep_waypoints() {
    // 420 폭의 작은 사진은 3배로 키워 읽는다 → 좌표는 원래 크기로 돌아온다
    let img = synthetic_diagram();
    let a = eng::analyze(&img, "/tmp/dg-test-empty.txt");
    assert!(a.scale >= 1);
    for e in &a.graph.edges {
        assert!(e.pts.len() >= 2, "폴리라인이 없습니다");
        for p in &e.pts {
            assert!(p.0 >= -2.0 && p.1 >= -2.0);
        }
    }
}

#[test]
fn loops_are_color_grouped() {
    let img = synthetic_diagram();
    let a = eng::analyze(&img, "/tmp/dg-test-empty.txt");
    assert!(!a.loops.loops.is_empty(), "계통 묶음이 없습니다");
    assert!(!a.redraw.flow.is_empty(), "재작도 흐름이 없습니다");
}

#[test]
fn zero_external_crates() {
    let toml = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml")).unwrap();
    let deps = toml.split("[dependencies]").nth(1).unwrap_or("");
    let head = deps.split('[').next().unwrap_or("");
    assert!(head.trim().is_empty(), "외부 크레이트가 추가되었습니다: {head}");
}

/* ── v2.0.0: 2단계(비전 판독 → 따라간 선) ─────────────────────────── */

#[test]
fn vision_labels_land_on_stage_one_boxes() {
    let img = synthetic_diagram();
    let a = eng::analyze(&img, "/tmp/dg-test-empty.txt");
    let s = a.scale.max(1) as f32;
    assert!(a.graph.nodes.len() >= 3, "상자가 부족합니다");

    // 1단계가 찾은 상자 자리에 그대로 이름을 붙인 판독 답을 만든다
    let mut comps = Vec::new();
    for (i, n) in a.graph.nodes.iter().enumerate().take(3) {
        let (x, y, w, h) = (
            (n.x as f32 / s) as i32,
            (n.y as f32 / s) as i32,
            (n.w as f32 / s).max(2.0) as i32,
            (n.h as f32 / s).max(2.0) as i32,
        );
        let (label, kind) = match i {
            0 => ("DS", "source"),
            1 => ("TR-1", "transformer"),
            _ => ("CB1", "breaker"),
        };
        comps.push(format!(
            "{{\"label\":\"{}\",\"kind\":\"{}\",\"bbox\":[{},{},{},{}],\"conf\":0.9}}",
            label, kind, x, y, w, h
        ));
    }
    let json = format!(
        "{{\"model\":\"Qwen3.5-4B\",\"title\":\"시험 계통도\",\"components\":[{}],\"flows\":[]}}",
        comps.join(",")
    );
    let v = eng::analyze_with_vision(&img, "/tmp/dg-test-empty.txt", "", &json);
    let (applied, model) = v.vis.clone().expect("비전 결과가 없습니다");
    assert_eq!(model, "Qwen3.5-4B");
    assert_eq!(applied.matched, 3, "상자 3개에 이름이 앉아야 합니다: {applied:?}");
    let labels: Vec<&str> = v.inf.nodes.iter().map(|n| n.label.as_str()).collect();
    assert!(labels.contains(&"DS"), "{labels:?}");
    assert!(labels.contains(&"TR-1"), "{labels:?}");
    assert!(v.inf.nodes.iter().filter(|n| n.vis == 1).count() >= 3);
    let out = eng::analysis_json(&v);
    assert!(out.contains("\"vision\":{\"active\":1"), "JSON 에 비전 블록이 없습니다");
    assert!(out.contains("\"model\":\"Qwen3.5-4B\""));
}

#[test]
fn vision_flow_turns_into_line_direction() {
    let img = synthetic_diagram();
    let a = eng::analyze(&img, "/tmp/dg-test-empty.txt");
    let s = a.scale.max(1) as f32;
    // 서로 연결된 두 상자를 고른다
    let e = a.graph.edges.iter().find(|e| e.a != e.b).expect("연결이 없습니다");
    let (na, nb) = (&a.graph.nodes[e.a], &a.graph.nodes[e.b]);
    let bx = |n: &eng::graph::Node| {
        format!(
            "[{},{},{},{}]",
            (n.x as f32 / s) as i32,
            (n.y as f32 / s) as i32,
            (n.w as f32 / s).max(2.0) as i32,
            (n.h as f32 / s).max(2.0) as i32
        )
    };
    let json = format!(
        "{{\"components\":[{{\"label\":\"P1\",\"kind\":\"pump\",\"bbox\":{}}},{{\"label\":\"V1\",\"kind\":\"valve\",\"bbox\":{}}}],\
         \"flows\":[{{\"from\":\"P1\",\"to\":\"V1\",\"medium\":\"water\",\"conf\":0.8}}]}}",
        bx(na),
        bx(nb)
    );
    let v = eng::analyze_with_vision(&img, "/tmp/dg-test-empty.txt", "", &json);
    let (applied, _) = v.vis.clone().expect("비전 결과가 없습니다");
    assert_eq!(applied.matched, 2);
    assert_eq!(applied.links.len(), 1);
    assert_eq!(applied.links[0].medium, "water");
    assert!(applied.flows + applied.flows_lost >= 1);
    let out = eng::analysis_json(&v);
    assert!(out.contains("\"links\":["));
}

#[test]
fn broken_vision_answer_leaves_stage_one_untouched() {
    let img = synthetic_diagram();
    let a = eng::analyze(&img, "/tmp/dg-test-empty.txt");
    let v = eng::analyze_with_vision(&img, "/tmp/dg-test-empty.txt", "", "모델이 아무 말도 하지 않았습니다");
    assert!(v.vis.is_none());
    assert_eq!(v.inf.nodes.len(), a.inf.nodes.len());
    assert!(eng::analysis_json(&v).contains("\"vision\":{\"active\":0}"));
}

#[test]
fn vision_summary_reaches_the_json() {
    let img = synthetic_diagram();
    let a = eng::analyze(&img, "/tmp/dg-test-empty.txt");
    let s = a.scale.max(1) as f32;
    let n = &a.graph.nodes[0];
    let json = format!(
        "{{\"title\":\"수배전 계통도\",\n\
          \"summary\":\"한전 전력을 받아 변압기로 낮춰 각 반으로 보내는 계통도입니다.\",\n\
          \"components\":[{{\"label\":\"DS\",\"kind\":\"source\",\"bbox\":[{},{},{},{}]}}]}}",
        (n.x as f32 / s) as i32,
        (n.y as f32 / s) as i32,
        (n.w as f32 / s).max(2.0) as i32,
        (n.h as f32 / s).max(2.0) as i32
    );
    let v = eng::analyze_with_vision(&img, "/tmp/dg-test-empty.txt", "", &json);
    let (applied, _) = v.vis.clone().expect("비전 결과가 없습니다");
    assert!(applied.summary.contains("변압기"), "해석이 앉지 않았습니다: {:?}", applied.summary);
    let out = eng::analysis_json(&v);
    assert!(
        out.contains("\"summary\":\"한전 전력을 받아 변압기로"),
        "JSON 에 회로 해석이 없습니다: {out}"
    );
}

#[test]
fn vision_prompt_carries_the_image_size() {
    let p = eng::vision::prompt(1080, 660);
    assert!(p.contains("1080 x 660"));
    assert!(p.contains("\"components\""));
    assert!(p.contains("\"flows\""));
    assert!(p.contains("\"summary\""));
}
