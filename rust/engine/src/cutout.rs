//! 누끼 (cutout): separates diagram ink from paper/photo background.
//!
//! Pipeline: luminance/chroma → local (Sauvola) adaptive threshold with an
//! illumination-corrected background → gridline & speckle suppression →
//! run bridging for thin broken strokes → soft alpha cutout.

use crate::png::Image;

#[derive(Clone, Default)]
pub struct CutoutStats {
    pub ink_ratio: f32,
    pub grid_cols: usize,
    pub grid_rows: usize,
    pub specks_removed: usize,
    pub bridges: usize,
    pub threshold: u8,
}

pub struct Cutout {
    pub w: usize,
    pub h: usize,
    pub mask: Vec<u8>,
    pub rgba: Vec<u8>,
    pub stats: CutoutStats,
}

impl Cutout {
    #[inline]
    pub fn is_ink(&self, x: usize, y: usize) -> bool {
        self.mask[y * self.w + x] > 127
    }
    #[inline]
    pub fn at(&self, x: usize, y: usize) -> u8 {
        self.mask[y * self.w + x]
    }
}

fn luma(c: [u8; 4]) -> u8 {
    ((c[0] as u32 * 299 + c[1] as u32 * 587 + c[2] as u32 * 114) / 1000) as u8
}

fn chroma(c: [u8; 4]) -> u8 {
    let mx = c[0].max(c[1]).max(c[2]);
    let mn = c[0].min(c[1]).min(c[2]);
    mx - mn
}

fn integral_u32(src: &[u32], w: usize, h: usize) -> Vec<u64> {
    let mut out = vec![0u64; (w + 1) * (h + 1)];
    for y in 0..h {
        let mut row = 0u64;
        for x in 0..w {
            row += src[y * w + x] as u64;
            out[(y + 1) * (w + 1) + x + 1] = out[y * (w + 1) + x + 1] + row;
        }
    }
    out
}

fn integral(src: &[u8], w: usize, h: usize) -> Vec<u64> {
    let wide: Vec<u32> = src.iter().map(|&v| v as u32).collect();
    integral_u32(&wide, w, h)
}

fn area(sum: &[u64], w1: usize, x0: usize, y0: usize, x1: usize, y1: usize) -> u64 {
    sum[y1 * w1 + x1] + sum[y0 * w1 + x0] - sum[y0 * w1 + x1] - sum[y1 * w1 + x0]
}

pub fn cutout(img: &Image) -> Cutout {
    let (w, h) = (img.w, img.h);
    let mut gray = vec![0u8; w * h];
    let mut sat = vec![0u8; w * h];
    for y in 0..h {
        for x in 0..w {
            let c = img.get(x, y);
            let a = c[3] as u32;
            // transparent pixels are background
            let g = luma(c) as u32;
            let g = (g * a + 255 * (255 - a)) / 255;
            gray[y * w + x] = g as u8;
            sat[y * w + x] = chroma(c);
        }
    }
    let sum = integral(&gray, w, h);
    let sq: Vec<u32> = gray.iter().map(|&g| g as u32 * g as u32).collect();
    let sum2 = integral_u32(&sq, w, h);
    let w1 = w + 1;

    let win = (w.min(h) / 12).clamp(12, 48) | 1;
    let half = win / 2;

    let mut mask = vec![0u8; w * h];
    let mut ink_total = 0u64;
    let mut chosen_t = 0u8;
    for &k in &[0.22f32, 0.16, 0.30, 0.10] {
        mask.iter_mut().for_each(|m| *m = 0);
        let mut ink = 0u64;
        for y in 0..h {
            let y0 = y.saturating_sub(half);
            let y1 = (y + half + 1).min(h);
            for x in 0..w {
                let x0 = x.saturating_sub(half);
                let x1 = (x + half + 1).min(w);
                let n = ((x1 - x0) * (y1 - y0)) as f32;
                let s = area(&sum, w1, x0, y0, x1, y1) as f32;
                let s2 = area(&sum2, w1, x0, y0, x1, y1) as f32;
                let mean = s / n;
                let var = (s2 / n) - mean * mean;
                let std = var.max(0.0).sqrt();
                let t = mean * (1.0 + k * (std / 128.0 - 1.0));
                let g = gray[y * w + x] as f32;
                let colored = sat[y * w + x] > 55 && g < 232.0;
                let dark = g < t - 4.0;
                if dark || colored {
                    mask[y * w + x] = 255;
                    ink += 1;
                }
            }
        }
        let ratio = ink as f32 / (w * h) as f32;
        ink_total = ink;
        chosen_t = (k * 255.0) as u8;
        if ratio > 0.0008 && ratio < 0.40 {
            break;
        }
    }
    let _ = ink_total;

    // ── gridline suppression: lone, very thin full-span lines ──────────
    let mut grid_cols = 0usize;
    let mut grid_rows = 0usize;
    let mut col_cnt = vec![0u32; w];
    for y in 0..h {
        for x in 0..w {
            if mask[y * w + x] > 0 {
                col_cnt[x] += 1;
            }
        }
    }
    let thin_col: Vec<bool> = (0..w)
        .map(|x| {
            let c = col_cnt[x];
            if c < (h as f32 * 0.55) as u32 {
                return false;
            }
            let nb = |d: isize| -> u32 {
                let xx = x as isize + d;
                if xx < 0 || xx >= w as isize {
                    0
                } else {
                    col_cnt[xx as usize]
                }
            };
            // a gridline is a narrow peak; a bus bar or frame is wide/dark
            nb(-2) + nb(-1) + nb(1) + nb(2) < c / 2
        })
        .collect();
    for x in 0..w {
        if thin_col[x] {
            grid_cols += 1;
            for y in 0..h {
                mask[y * w + x] = 0;
            }
        }
    }
    let mut row_cnt = vec![0u32; h];
    for y in 0..h {
        for x in 0..w {
            if mask[y * w + x] > 0 {
                row_cnt[y] += 1;
            }
        }
    }
    let thin_row: Vec<bool> = (0..h)
        .map(|y| {
            let c = row_cnt[y];
            if c < (w as f32 * 0.55) as u32 {
                return false;
            }
            let nb = |d: isize| -> u32 {
                let yy = y as isize + d;
                if yy < 0 || yy >= h as isize {
                    0
                } else {
                    row_cnt[yy as usize]
                }
            };
            nb(-2) + nb(-1) + nb(1) + nb(2) < c / 2
        })
        .collect();
    for y in 0..h {
        if thin_row[y] {
            grid_rows += 1;
            for x in 0..w {
                mask[y * w + x] = 0;
            }
        }
    }

    // ── speckle removal ────────────────────────────────────────────────
    let specks_removed = despeckle(&mut mask, w, h, 3);

    // ── bridge 1-2 px gaps in thin strokes (JPEG / scan breaks) ────────
    let bridges = bridge_runs(&mut mask, w, h, 2, 5);

    // ── soft alpha for the cutout ──────────────────────────────────────
    let mut soft = vec![0u8; w * h];
    for y in 0..h {
        for x in 0..w {
            let m = mask[y * w + x];
            if m > 0 {
                soft[y * w + x] = 255;
            } else {
                // half-covered edge pixels pick up some alpha
                let mut n = 0;
                for dy in -1i32..=1 {
                    for dx in -1i32..=1 {
                        let xx = x as i32 + dx;
                        let yy = y as i32 + dy;
                        if xx >= 0 && yy >= 0 && xx < w as i32 && yy < h as i32 && mask[yy as usize * w + xx as usize] > 0 {
                            n += 1;
                        }
                    }
                }
                if n >= 2 {
                    soft[y * w + x] = 110;
                }
            }
        }
    }

    let mut rgba = vec![0u8; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let i = (y * w + x) * 4;
            let c = img.get(x, y);
            let a = soft[y * w + x];
            rgba[i] = c[0];
            rgba[i + 1] = c[1];
            rgba[i + 2] = c[2];
            rgba[i + 3] = if a > 0 { 255 } else { 0 };
        }
    }

    let ink_count: u64 = mask.iter().filter(|&&v| v > 0).count() as u64;
    Cutout {
        w,
        h,
        mask,
        rgba,
        stats: CutoutStats {
            ink_ratio: ink_count as f32 / (w * h) as f32,
            grid_cols,
            grid_rows,
            specks_removed,
            bridges,
            threshold: chosen_t,
        },
    }
}

fn despeckle(mask: &mut [u8], w: usize, h: usize, min_area: usize) -> usize {
    let mut label = vec![0u32; w * h];
    let mut next = 1u32;
    let mut stack: Vec<usize> = Vec::new();
    let mut sizes: Vec<usize> = vec![0];
    for start in 0..w * h {
        if mask[start] == 0 || label[start] != 0 {
            continue;
        }
        stack.clear();
        stack.push(start);
        label[start] = next;
        let mut area = 0usize;
        let mut huge = false;
        while let Some(p) = stack.pop() {
            area += 1;
            if area > 400_000 {
                huge = true;
            }
            let (x, y) = (p % w, p / w);
            for dy in -1i32..=1 {
                for dx in -1i32..=1 {
                    let xx = x as i32 + dx;
                    let yy = y as i32 + dy;
                    if xx < 0 || yy < 0 || xx >= w as i32 || yy >= h as i32 {
                        continue;
                    }
                    let q = yy as usize * w + xx as usize;
                    if mask[q] > 0 && label[q] == 0 {
                        label[q] = next;
                        stack.push(q);
                    }
                }
            }
        }
        sizes.push(if huge { usize::MAX } else { area });
        next += 1;
    }
    let mut removed = 0;
    for i in 0..w * h {
        let l = label[i] as usize;
        if l > 0 && sizes[l] <= min_area {
            mask[i] = 0;
            removed += 1;
        }
    }
    removed
}

fn bridge_runs(mask: &mut [u8], w: usize, h: usize, max_gap: usize, min_arm: usize) -> usize {
    let mut bridges = 0;
    // horizontal
    for y in 0..h {
        let mut x = 0;
        while x < w {
            if mask[y * w + x] > 0 {
                x += 1;
                continue;
            }
            let gap_start = x;
            while x < w && mask[y * w + x] == 0 {
                x += 1;
            }
            let gap = x - gap_start;
            if gap >= 1 && gap <= max_gap && gap_start >= min_arm && x + min_arm <= w {
                let left = (gap_start - min_arm..gap_start).all(|i| mask[y * w + i] > 0);
                let right = (x..x + min_arm).all(|i| mask[y * w + i] > 0);
                if left && right {
                    for i in gap_start..x {
                        mask[y * w + i] = 255;
                    }
                    bridges += 1;
                }
            }
        }
    }
    // vertical
    for x in 0..w {
        let mut y = 0;
        while y < h {
            if mask[y * w + x] > 0 {
                y += 1;
                continue;
            }
            let gap_start = y;
            while y < h && mask[y * w + x] == 0 {
                y += 1;
            }
            let gap = y - gap_start;
            if gap >= 1 && gap <= max_gap && gap_start >= min_arm && y + min_arm <= h {
                let up = (gap_start - min_arm..gap_start).all(|j| mask[j * w + x] > 0);
                let down = (y..y + min_arm).all(|j| mask[j * w + x] > 0);
                if up && down {
                    for j in gap_start..y {
                        mask[j * w + x] = 255;
                    }
                    bridges += 1;
                }
            }
        }
    }
    bridges
}
