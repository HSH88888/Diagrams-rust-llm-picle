//! Pure-Rust rasterizer: anti-aliased strokes, shapes, and a compact
//! engineering stroke font (ASCII). Korean labels are placed through the
//! display list and drawn by the Android canvas from the very same
//! coordinates, so text stays crisp on screen, PNG and SVG.

use crate::png::Image;

#[derive(Clone, Copy, Debug)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub const fn new(r: u8, g: u8, b: u8) -> Rgb {
        Rgb { r, g, b }
    }
    pub const INK: Rgb = Rgb::new(28, 32, 40);
    pub const ACCENT: Rgb = Rgb::new(20, 96, 200);
    pub const WARM: Rgb = Rgb::new(200, 72, 40);
    pub const GREEN: Rgb = Rgb::new(24, 132, 88);
    pub const GRAY: Rgb = Rgb::new(122, 130, 142);
    pub const PAPER: Rgb = Rgb::new(255, 255, 255);
    pub const SOFT: Rgb = Rgb::new(244, 246, 250);
    pub fn hex(&self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }
}

pub struct Canvas {
    pub img: Image,
}

impl Canvas {
    pub fn new(w: usize, h: usize, bg: Rgb) -> Canvas {
        Canvas { img: Image::filled(w, h, [bg.r, bg.g, bg.b, 255]) }
    }

    pub fn from_image(img: Image) -> Canvas {
        Canvas { img }
    }

    #[inline]
    fn blend(&mut self, x: i32, y: i32, c: Rgb, a: f32) {
        if x < 0 || y < 0 || x as usize >= self.img.w || y as usize >= self.img.h || a <= 0.0 {
            return;
        }
        let i = (y as usize * self.img.w + x as usize) * 4;
        let a = a.clamp(0.0, 1.0);
        let dst_a = self.img.rgba[i + 3] as f32 / 255.0;
        let out_a = a + dst_a * (1.0 - a);
        for k in 0..3 {
            let src = [c.r, c.g, c.b][k] as f32;
            let dst = self.img.rgba[i + k] as f32;
            let v = if out_a > 0.0 { (src * a + dst * dst_a * (1.0 - a)) / out_a } else { 0.0 };
            self.img.rgba[i + k] = v.clamp(0.0, 255.0) as u8;
        }
        self.img.rgba[i + 3] = (out_a * 255.0).clamp(0.0, 255.0) as u8;
    }

    pub fn fill_rect(&mut self, x: f32, y: f32, w: f32, h: f32, c: Rgb, alpha: f32) {
        let x0 = x.floor().max(0.0) as i32;
        let y0 = y.floor().max(0.0) as i32;
        let x1 = (x + w).ceil() as i32;
        let y1 = (y + h).ceil() as i32;
        for py in y0..y1 {
            for px in x0..x1 {
                let cov_x = ((px as f32 + 1.0).min(x + w) - (px as f32).max(x)).clamp(0.0, 1.0);
                let cov_y = ((py as f32 + 1.0).min(y + h) - (py as f32).max(y)).clamp(0.0, 1.0);
                self.blend(px, py, c, cov_x * cov_y * alpha);
            }
        }
    }

    pub fn rounded_rect(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
        fill: Option<(Rgb, f32)>,
        stroke: Option<(Rgb, f32, f32)>,
    ) {
        let r = r.min(w * 0.5).min(h * 0.5).max(0.0);
        if let Some((c, alpha)) = fill {
            for py in y.floor() as i32..(y + h).ceil() as i32 {
                for px in x.floor() as i32..(x + w).ceil() as i32 {
                    let cx = px as f32 + 0.5;
                    let cy = py as f32 + 0.5;
                    let cov = round_rect_cov(cx, cy, x, y, w, h, r);
                    if cov > 0.0 {
                        self.blend(px, py, c, cov * alpha);
                    }
                }
            }
        }
        if let Some((c, lw, alpha)) = stroke {
            let hw = lw * 0.5;
            let outer = round_rect_sdf;
            let x0 = (x - lw - 1.0).floor().max(0.0) as i32;
            let y0 = (y - lw - 1.0).floor().max(0.0) as i32;
            let x1 = (x + w + lw + 1.0).ceil() as i32;
            let y1 = (y + h + lw + 1.0).ceil() as i32;
            for py in y0..y1 {
                for px in x0..x1 {
                    let cx = px as f32 + 0.5;
                    let cy = py as f32 + 0.5;
                    let d = outer(cx, cy, x, y, w, h, r).abs();
                    let cov = (hw + 0.5 - d).clamp(0.0, 1.0);
                    if cov > 0.0 {
                        self.blend(px, py, c, cov * alpha);
                    }
                }
            }
        }
    }

    pub fn line(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, w: f32, c: Rgb, alpha: f32) {
        let hw = (w * 0.5).max(0.35);
        let x0 = (x1.min(x2) - hw - 1.0).floor().max(0.0) as i32;
        let y0 = (y1.min(y2) - hw - 1.0).floor().max(0.0) as i32;
        let x3 = (x1.max(x2) + hw + 1.0).ceil() as i32;
        let y3 = (y1.max(y2) + hw + 1.0).ceil() as i32;
        for py in y0..y3 {
            for px in x0..x3 {
                let d = dist_seg(px as f32 + 0.5, py as f32 + 0.5, x1, y1, x2, y2);
                let cov = (hw + 0.5 - d).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend(px, py, c, cov * alpha);
                }
            }
        }
    }

    pub fn dashed_line(
        &mut self,
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        w: f32,
        dash: f32,
        gap: f32,
        c: Rgb,
        alpha: f32,
    ) {
        let len = ((x2 - x1).powi(2) + (y2 - y1).powi(2)).sqrt();
        if len < 0.01 {
            return;
        }
        let (ux, uy) = ((x2 - x1) / len, (y2 - y1) / len);
        let mut t = 0.0;
        while t < len {
            let e = (t + dash).min(len);
            self.line(x1 + ux * t, y1 + uy * t, x1 + ux * e, y1 + uy * e, w, c, alpha);
            t = e + gap;
        }
    }

    pub fn polyline(&mut self, pts: &[(f32, f32)], w: f32, c: Rgb, alpha: f32) {
        for i in 1..pts.len() {
            self.line(pts[i - 1].0, pts[i - 1].1, pts[i].0, pts[i].1, w, c, alpha);
        }
    }

    pub fn circle(&mut self, cx: f32, cy: f32, r: f32, fill: Option<Rgb>, stroke: Option<(Rgb, f32)>) {
        let x0 = (cx - r - 2.0).floor().max(0.0) as i32;
        let y0 = (cy - r - 2.0).floor().max(0.0) as i32;
        let x1 = (cx + r + 2.0).ceil() as i32;
        let y1 = (cy + r + 2.0).ceil() as i32;
        for py in y0..y1 {
            for px in x0..x1 {
                let d = ((px as f32 + 0.5 - cx).powi(2) + (py as f32 + 0.5 - cy).powi(2)).sqrt();
                if let Some(c) = fill {
                    let cov = (r + 0.5 - d).clamp(0.0, 1.0);
                    if cov > 0.0 {
                        self.blend(px, py, c, cov);
                    }
                }
                if let Some((c, lw)) = stroke {
                    let cov = (lw * 0.5 + 0.5 - (d - r).abs()).clamp(0.0, 1.0);
                    if cov > 0.0 {
                        self.blend(px, py, c, cov);
                    }
                }
            }
        }
    }

    pub fn triangle(&mut self, p: [(f32, f32); 3], c: Rgb) {
        let minx = p[0].0.min(p[1].0).min(p[2].0).floor() as i32;
        let maxx = p[0].0.max(p[1].0).max(p[2].0).ceil() as i32;
        let miny = p[0].1.min(p[1].1).min(p[2].1).floor() as i32;
        let maxy = p[0].1.max(p[1].1).max(p[2].1).ceil() as i32;
        for y in miny..=maxy {
            for x in minx..=maxx {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                let d = edge(px, py, p[0], p[1]).min(edge(px, py, p[1], p[2])).min(edge(px, py, p[2], p[0]));
                let inside = inside_tri(px, py, p);
                let cov = if inside { (-d + 0.5).clamp(0.0, 1.0) } else { (0.5 - d).clamp(0.0, 1.0) * 0.6 };
                if cov > 0.0 {
                    self.blend(x, y, c, cov);
                }
            }
        }
    }

    pub fn arrow(&mut self, x: f32, y: f32, dx: f32, dy: f32, size: f32, c: Rgb) {
        let len = (dx * dx + dy * dy).sqrt().max(0.001);
        let (ux, uy) = (dx / len, dy / len);
        let (bx, by) = (x - ux * size, y - uy * size);
        let (nx, ny) = (-uy * size * 0.45, ux * size * 0.45);
        self.triangle([(x, y), (bx + nx, by + ny), (bx - nx, by - ny)], c);
    }

    pub fn text_w(&self, s: &str, size: f32) -> f32 {
        let n = s.chars().count() as f32;
        n * size * 0.80 - size * 0.18 * if n > 0.0 { 1.0 } else { 0.0 }
    }

    /// Draws ASCII text. Returns the advance width.
    pub fn text(&mut self, s: &str, x: f32, y: f32, size: f32, c: Rgb, bold: bool) -> f32 {
        let sc = size / 10.0;
        let stroke = if bold { size * 0.16 } else { size * 0.12 };
        let mut cx = x;
        for ch in s.chars() {
            if ch == ' ' {
                cx += size * 0.52;
                continue;
            }
            for line in glyph(ch) {
                let mut i = 1;
                while i < line.len() {
                    self.line(
                        cx + line[i - 1].0 as f32 * sc,
                        y + line[i - 1].1 as f32 * sc,
                        cx + line[i].0 as f32 * sc,
                        y + line[i].1 as f32 * sc,
                        stroke,
                        c,
                        1.0,
                    );
                    i += 1;
                }
            }
            cx += size * 0.78;
        }
        cx - x
    }

    pub fn measure_text(s: &str, size: f32) -> f32 {
        let mut w = 0.0;
        for ch in s.chars() {
            w += if ch == ' ' { size * 0.52 } else { size * 0.78 };
        }
        w
    }

    pub fn to_png(&self) -> Vec<u8> {
        crate::png::encode_png(&self.img)
    }
}

fn round_rect_cov(cx: f32, cy: f32, x: f32, y: f32, w: f32, h: f32, r: f32) -> f32 {
    let d = round_rect_sdf(cx, cy, x, y, w, h, r);
    (0.5 - d).clamp(0.0, 1.0)
}

fn round_rect_sdf(cx: f32, cy: f32, x: f32, y: f32, w: f32, h: f32, r: f32) -> f32 {
    let hx = w * 0.5 - r;
    let hy = h * 0.5 - r;
    let qx = (cx - (x + w * 0.5)).abs() - hx;
    let qy = (cy - (y + h * 0.5)).abs() - hy;
    let ax = qx.max(0.0);
    let ay = qy.max(0.0);
    (ax * ax + ay * ay).sqrt() + qx.max(qy).min(0.0) - r
}

fn dist_seg(px: f32, py: f32, x1: f32, y1: f32, x2: f32, y2: f32) -> f32 {
    let dx = x2 - x1;
    let dy = y2 - y1;
    let l2 = dx * dx + dy * dy;
    if l2 < 0.0001 {
        return ((px - x1).powi(2) + (py - y1).powi(2)).sqrt();
    }
    let t = (((px - x1) * dx + (py - y1) * dy) / l2).clamp(0.0, 1.0);
    ((px - (x1 + t * dx)).powi(2) + (py - (y1 + t * dy)).powi(2)).sqrt()
}

fn edge(px: f32, py: f32, a: (f32, f32), b: (f32, f32)) -> f32 {
    let ex = b.0 - a.0;
    let ey = b.1 - a.1;
    let len = (ex * ex + ey * ey).sqrt().max(0.001);
    ((px - a.0) * ey - (py - a.1) * ex) / len
}

fn inside_tri(px: f32, py: f32, p: [(f32, f32); 3]) -> bool {
    let d1 = edge(px, py, p[0], p[1]);
    let d2 = edge(px, py, p[1], p[2]);
    let d3 = edge(px, py, p[2], p[0]);
    (d1 >= 0.0 && d2 >= 0.0 && d3 >= 0.0) || (d1 <= 0.0 && d2 <= 0.0 && d3 <= 0.0)
}

/* ── stroke font (uppercase engineering lettering) ─────────────────────── */

type Glyph = &'static [&'static [(u8, u8)]];

fn glyph(ch: char) -> Glyph {
    match ch.to_ascii_uppercase() {
        'A' => &[&[(0, 10), (0, 3), (3, 0), (6, 3), (6, 10)], &[(0, 6), (6, 6)]],
        'B' => &[
            &[(0, 10), (0, 0), (4, 0), (6, 2), (6, 3), (4, 5), (0, 5)],
            &[(4, 5), (6, 7), (6, 8), (4, 10), (0, 10)],
        ],
        'C' => &[&[(6, 1), (4, 0), (2, 0), (0, 2), (0, 8), (2, 10), (4, 10), (6, 9)]],
        'D' => &[&[(0, 0), (0, 10), (3, 10), (6, 7), (6, 3), (3, 0), (0, 0)]],
        'E' => &[&[(6, 0), (0, 0), (0, 10), (6, 10)], &[(0, 5), (4, 5)]],
        'F' => &[&[(6, 0), (0, 0), (0, 10)], &[(0, 5), (4, 5)]],
        'G' => &[&[(6, 1), (4, 0), (2, 0), (0, 2), (0, 8), (2, 10), (6, 10), (6, 5), (4, 5)]],
        'H' => &[&[(0, 0), (0, 10)], &[(6, 0), (6, 10)], &[(0, 5), (6, 5)]],
        'I' => &[&[(3, 0), (3, 10)], &[(1, 0), (5, 0)], &[(1, 10), (5, 10)]],
        'J' => &[&[(6, 0), (6, 8), (4, 10), (2, 10), (0, 8)]],
        'K' => &[&[(0, 0), (0, 10)], &[(6, 0), (0, 6)], &[(2, 4), (6, 10)]],
        'L' => &[&[(0, 0), (0, 10), (6, 10)]],
        'M' => &[&[(0, 10), (0, 0), (3, 4), (6, 0), (6, 10)]],
        'N' => &[&[(0, 10), (0, 0), (6, 10), (6, 0)]],
        'O' => &[&[(2, 0), (4, 0), (6, 2), (6, 8), (4, 10), (2, 10), (0, 8), (0, 2), (2, 0)]],
        'P' => &[&[(0, 10), (0, 0), (4, 0), (6, 2), (6, 3), (4, 5), (0, 5)]],
        'Q' => &[
            &[(2, 0), (4, 0), (6, 2), (6, 8), (4, 10), (2, 10), (0, 8), (0, 2), (2, 0)],
            &[(3, 7), (6, 10)],
        ],
        'R' => &[
            &[(0, 10), (0, 0), (4, 0), (6, 2), (6, 3), (4, 5), (0, 5)],
            &[(3, 5), (6, 10)],
        ],
        'S' => &[&[
            (6, 1), (4, 0), (2, 0), (0, 2), (0, 3), (2, 5), (4, 5), (6, 7), (6, 8), (4, 10),
            (2, 10), (0, 9),
        ]],
        'T' => &[&[(0, 0), (6, 0)], &[(3, 0), (3, 10)]],
        'U' => &[&[(0, 0), (0, 8), (2, 10), (4, 10), (6, 8), (6, 0)]],
        'V' => &[&[(0, 0), (3, 10), (6, 0)]],
        'W' => &[&[(0, 0), (1, 10), (3, 4), (5, 10), (6, 0)]],
        'X' => &[&[(0, 0), (6, 10)], &[(0, 10), (6, 0)]],
        'Y' => &[&[(0, 0), (3, 5), (6, 0)], &[(3, 5), (3, 10)]],
        'Z' => &[&[(0, 0), (6, 0), (0, 10), (6, 10)]],
        '0' => &[
            &[(2, 0), (4, 0), (6, 2), (6, 8), (4, 10), (2, 10), (0, 8), (0, 2), (2, 0)],
            &[(0, 10), (6, 0)],
        ],
        '1' => &[&[(1, 2), (3, 0), (3, 10)], &[(1, 10), (5, 10)]],
        '2' => &[&[(0, 1), (2, 0), (4, 0), (6, 2), (6, 3), (0, 10), (6, 10)]],
        '3' => &[&[(0, 0), (6, 0), (3, 4), (5, 5), (6, 7), (6, 8), (4, 10), (2, 10), (0, 9)]],
        '4' => &[&[(5, 10), (5, 0), (0, 7), (6, 7)]],
        '5' => &[&[(6, 0), (0, 0), (0, 4), (4, 4), (6, 6), (6, 8), (4, 10), (2, 10), (0, 9)]],
        '6' => &[&[(5, 0), (3, 0), (1, 2), (0, 5), (0, 8), (2, 10), (4, 10), (6, 8), (6, 6), (4, 4), (1, 4)]],
        '7' => &[&[(0, 0), (6, 0), (2, 10)]],
        '8' => &[
            &[(2, 0), (4, 0), (6, 2), (6, 3), (4, 5), (2, 5), (0, 3), (0, 2), (2, 0)],
            &[(2, 5), (0, 7), (0, 8), (2, 10), (4, 10), (6, 8), (6, 7), (4, 5)],
        ],
        '9' => &[&[(1, 10), (3, 10), (5, 8), (6, 5), (6, 2), (4, 0), (2, 0), (0, 2), (0, 4), (2, 6), (5, 6)]],
        '.' => &[&[(2, 9), (3, 10)]],
        ',' => &[&[(3, 9), (2, 11)]],
        '-' => &[&[(1, 5), (5, 5)]],
        '_' => &[&[(0, 10), (6, 10)]],
        '/' => &[&[(0, 10), (6, 0)]],
        '\\' => &[&[(0, 0), (6, 10)]],
        '(' => &[&[(4, 0), (2, 3), (2, 7), (4, 10)]],
        ')' => &[&[(2, 0), (4, 3), (4, 7), (2, 10)]],
        '[' => &[&[(4, 0), (2, 0), (2, 10), (4, 10)]],
        ']' => &[&[(2, 0), (4, 0), (4, 10), (2, 10)]],
        ':' => &[&[(3, 3), (3, 4)], &[(3, 9), (3, 10)]],
        ';' => &[&[(3, 3), (3, 4)], &[(3, 9), (2, 11)]],
        '%' => &[&[(6, 0), (0, 10)], &[(1, 1), (2, 1), (2, 2), (1, 2), (1, 1)], &[(4, 8), (5, 8), (5, 9), (4, 9), (4, 8)]],
        '+' => &[&[(3, 2), (3, 8)], &[(0, 5), (6, 5)]],
        '=' => &[&[(0, 3), (6, 3)], &[(0, 7), (6, 7)]],
        '#' => &[&[(2, 0), (2, 10)], &[(4, 0), (4, 10)], &[(0, 3), (6, 3)], &[(0, 7), (6, 7)]],
        '?' => &[&[(0, 2), (2, 0), (4, 0), (6, 2), (6, 3), (3, 5), (3, 7)], &[(3, 9), (3, 10)]],
        '!' => &[&[(3, 0), (3, 7)], &[(3, 9), (3, 10)]],
        '<' => &[&[(5, 2), (1, 5), (5, 8)]],
        '>' => &[&[(1, 2), (5, 5), (1, 8)]],
        '*' => &[&[(3, 2), (3, 8)], &[(1, 3), (5, 7)], &[(5, 3), (1, 7)]],
        '&' => &[&[(6, 10), (1, 5), (1, 2), (3, 0), (5, 2), (2, 5), (1, 7), (1, 9), (3, 10), (6, 7)]],
        '\'' => &[&[(3, 0), (3, 2)]],
        '"' => &[&[(2, 0), (2, 2)], &[(4, 0), (4, 2)]],
        _ => &[&[(0, 0), (6, 10)], &[(0, 10), (6, 0)]],
    }
}
