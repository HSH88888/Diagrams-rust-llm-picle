//! dgbench — 계통도 엔진 벤치마크/확인 도구 (PC).
//!
//!   dgbench analyze <png> <out-prefix> [learn.txt]
//!   dgbench bench <manifest.txt> <outdir>

use diagrams_engine as eng;
use eng::png::Image;
use std::path::Path;

fn load(path: &str) -> Option<Image> {
    let bytes = std::fs::read(path).ok()?;
    match eng::png::decode_png(&bytes) {
        Ok(img) => Some(img),
        Err(e) => {
            eprintln!("decode failed for {}: {}", path, e);
            None
        }
    }
}

fn cmd_analyze(png_path: &str, prefix: &str, learn: &str) -> Option<(usize, usize, usize, usize)> {
    let img = load(png_path)?.on_white();
    let t0 = std::time::Instant::now();
    let a = eng::analyze(&img, learn);
    let total = t0.elapsed().as_millis();
    // cutout on white for inspection
    let cut_png = eng::png::encode_png(&eng::graph::cut_on_white(&a.cut));
    std::fs::write(format!("{}.cutout.png", prefix), &cut_png).ok();
    let labels: Vec<String> = a.inf.nodes.iter().map(|n| n.label.clone()).collect();
    let overlay = eng::graph::overlay_png(&a.cut, &a.graph, &labels);
    std::fs::write(format!("{}.overlay.png", prefix), &overlay).ok();
    std::fs::write(format!("{}.redraw.png", prefix), &a.redraw.png).ok();
    std::fs::write(format!("{}.redraw.svg", prefix), a.redraw.svg.as_bytes()).ok();
    let json = eng::analysis_json(&a);
    std::fs::write(format!("{}.json", prefix), json.as_bytes()).ok();
    // v1.1.2 — 선 추적 겹침 확인 그림
    let lines_img = eng::lines::paint_lines(&img, &a.trace.lines, a.scale as f32);
    std::fs::write(format!("{}.lines.png", prefix), eng::png::encode_png(&lines_img)).ok();
    let drawn = eng::lines::redraw_drawn(&a.trace.lines, a.cut.w, a.cut.h);
    let cov = eng::lines::coverage_image(&a.graph.line_mask, &drawn, a.cut.w, a.cut.h);
    std::fs::write(format!("{}.coverage.png", prefix), eng::png::encode_png(&cov)).ok();
    println!(
        "  lines={} match={:.1}% recall={:.1}% precision={:.1}% passes={} passRecall={:?} residual={} ink={} trace={}ms",
        a.trace.lines.len(),
        a.trace.match_pct,
        a.trace.recall * 100.0,
        a.trace.precision * 100.0,
        a.trace.passes,
        a.trace.pass_recall.iter().map(|v| (v * 1000.0).round() / 10.0).collect::<Vec<_>>(),
        a.trace.residual_px,
        a.trace.ink_px,
        a.ms_trace
    );
    println!(
        "{}  nodes={} edges={} arrows={} texts={} ink={:.3} grid={}/{} conf={:.2} domain={} {}ms (c{} g{} t{} b{} r{})",
        Path::new(png_path).file_name().and_then(|s| s.to_str()).unwrap_or("?"),
        a.graph.nodes.len(),
        a.graph.edges.len(),
        a.graph.edges.iter().filter(|e| e.arrow).count(),
        a.graph.stats.text_regions,
        a.cut.stats.ink_ratio,
        a.cut.stats.grid_cols,
        a.cut.stats.grid_rows,
        a.inf.avg_conf,
        eng::brain::EXPERT_SHORT[a.inf.expert],
        total,
        a.ms_cutout,
        a.ms_graph,
        a.ms_trace,
        a.ms_brain,
        a.ms_redraw
    );
    for n in &a.inf.nodes {
        let g = &a.graph.nodes[n.node];
        println!(
            "   #{} {:?} {}x{}@({},{}) {} '{}' {} {}% in{} out{}",
            n.node + 1,
            g.kind,
            g.w,
            g.h,
            g.x,
            g.y,
            eng::brain::CATS[n.category].en,
            n.label,
            n.role,
            (n.conf * 100.0) as i32,
            g.degree_in,
            g.degree_out
        );
    }
    if std::env::var("DG_DEBUG").is_ok() {
        for n in &a.inf.nodes {
            let tops: Vec<String> = n
                .top
                .iter()
                .map(|(c, p)| format!("{}:{:.2}", eng::brain::CATS[*c].en, p))
                .collect();
            let g = &a.graph.nodes[n.node];
            println!(
                "   top #{} {}x{} aspect={:.1} size={:.2} deg {}>{} glyphs={} hue={} sat={:.2} area={:.3} => {}",
                n.node + 1, g.w, g.h, g.aspect(), (g.w.min(g.h) as f32) / a.graph.h as f32,
                g.degree_in, g.degree_out, g.glyphs, g.hue, g.sat,
                (g.w * g.h) as f32 / (a.graph.w * a.graph.h) as f32,
                tops.join("  ")
            );
        }
    }
    for (k, e) in a.graph.edges.iter().enumerate() {
        println!("   edge {}->{} arrow={} pts={} med={} color={:?} hue={} chroma={:.3}", e.a + 1, e.b + 1, e.arrow, e.pts.len(), eng::color::MEDIUMS[a.inf.edges[k].medium].en, e.color, eng::color::hue_bucket(e.color), eng::color::chroma(e.color));
    }
    let ok = a.graph.nodes.len();
    let _ = ok;
    Some((a.graph.nodes.len(), a.graph.edges.len(), a.graph.edges.iter().filter(|e| e.arrow).count(), a.graph.stats.text_regions))
}

mod img {
    // small helper kept local: build a png Image view of the cutout
    pub fn to_image(cut: &diagrams_engine::cutout::Cutout) -> diagrams_engine::png::Image {
        let mut im = diagrams_engine::png::Image::new(cut.w, cut.h);
        im.rgba.copy_from_slice(&cut.rgba);
        im
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        eprintln!("usage: dgbench analyze <png> <out-prefix> [learn.txt]");
        eprintln!("       dgbench bench <manifest.txt> <outdir>");
        return;
    }
    match args[1].as_str() {
        "analyze" => {
            let learn = args.get(4).cloned().unwrap_or_else(|| "/tmp/dg-learn.txt".to_string());
            cmd_analyze(&args[2], &args[3], &learn);
        }
        "bench" => {
            let manifest = std::fs::read_to_string(&args[2]).unwrap_or_default();
            let outdir = args.get(3).cloned().unwrap_or_else(|| "/tmp/dgbench".to_string());
            std::fs::create_dir_all(&outdir).ok();
            let mut rows: Vec<String> = Vec::new();
            for line in manifest.lines() {
                let line = line.trim();
                if line.is_empty() || line.starts_with('#') {
                    continue;
                }
                let f: Vec<&str> = line.split('|').collect();
                if f.len() < 5 {
                    continue;
                }
                let name = f[0];
                let path = f[1];
                let exp_n: usize = f[2].parse().unwrap_or(0);
                let exp_e: usize = f[3].parse().unwrap_or(0);
                let domain = f[4];
                let prefix = format!("{}/{}", outdir, name);
                if let Some((n, e, a, t)) = cmd_analyze(path, &prefix, "/tmp/dg-learn.txt") {
                    let rec_n = if exp_n > 0 { (n.min(exp_n) as f32 / exp_n as f32) } else { 0.0 };
                    let rec_e = if exp_e > 0 { (e.min(exp_e) as f32 / exp_e as f32) } else { 0.0 };
                    let prec_n = if n > 0 { (n.min(exp_n) as f32 / n as f32) } else { 0.0 };
                    let prec_e = if e > 0 { (e.min(exp_e) as f32 / e as f32) } else { 0.0 };
                    let row = format!(
                        "{}|{}|{}|{}|{}|{}|{}|{}|{}",
                        name, domain, n, exp_n, e, exp_e, a, t,
                        format!(
                            "nodeR={:.2} nodeP={:.2} edgeR={:.2} edgeP={:.2}",
                            rec_n, prec_n, rec_e, prec_e
                        )
                    );
                    println!("RESULT {}", row);
                    rows.push(row);
                }
            }
            let summary = rows.join("\n");
            std::fs::write(format!("{}/summary.txt", outdir), &summary).ok();
            println!("\n== summary written to {}/summary.txt", outdir);
        }
        other => eprintln!("unknown command {}", other),
    }
}
