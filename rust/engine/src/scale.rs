//! 저해상도 도면 확대 (pure Rust, 외부 크레이트 없음).
//!
//! 폰 사진이 작게 저장된 도면(예: 420×294 `공조설비전체 흐름도`)은 1px 선이
//! 글자 획과 붙어 버려 상자·기호 검출이 무너진다. 그래서 아주 작은 입력은
//! Catmull-Rom(bicubic) 보간으로 2~3배 키운 뒤 읽는다. 확대한 좌표에서 모든
//! 판단을 하고, 밖으로 내보낼 때 다시 나눈다(`Analysis.scale`).

use crate::png::Image;

/// 입력 폭에 따라 확대 배수(1·2·3). 900px 미만은 키우고, 이미 큰 도면은 그대로.
/// 다만 확대한 픽셀 수가 260만을 넘으면 한 단계 줄인다 — 큰 사진을 두 배로
/// 키우면 획이 뭉개지고(선 추적 정확도 하락) 시간만 두 배로 든다.
pub fn factor_for(w: usize, h: usize) -> usize {
    let mut f = if w < 620 {
        3
    } else if w < 900 {
        2
    } else {
        1
    };
    while f > 1 && (w * f) * (h * f) > 2_600_000 {
        f -= 1;
    }
    f
}

fn at(img: &Image, x: i32, y: i32) -> [f32; 4] {
    let xx = x.clamp(0, img.w as i32 - 1) as usize;
    let yy = y.clamp(0, img.h as i32 - 1) as usize;
    let c = img.get(xx, yy);
    [c[0] as f32, c[1] as f32, c[2] as f32, c[3] as f32]
}

fn catmull(p0: f32, p1: f32, p2: f32, p3: f32, t: f32) -> f32 {
    let t2 = t * t;
    let t3 = t2 * t;
    0.5 * ((2.0 * p1)
        + (-p0 + p2) * t
        + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2
        + (-p0 + 3.0 * p1 - 3.0 * p2 + p3) * t3)
}

/// Catmull-Rom 확대. 미리 곱셈 알파로 투명 픽셀의 색 번짐을 막는다.
pub fn upscale(img: &Image, f: usize) -> Image {
    if f <= 1 {
        return Image {
            w: img.w,
            h: img.h,
            rgba: img.rgba.clone(),
        };
    }
    let (w, h) = (img.w, img.h);
    let (ow, oh) = (w * f, h * f);
    let mut out = Image::new(ow, oh);
    let mut src = vec![0f32; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let c = img.get(x, y);
            let a = c[3] as f32 / 255.0;
            let i = (y * w + x) * 4;
            src[i] = c[0] as f32 * a;
            src[i + 1] = c[1] as f32 * a;
            src[i + 2] = c[2] as f32 * a;
            src[i + 3] = c[3] as f32;
        }
    }
    let get = |x: i32, y: i32, c: usize| -> f32 {
        let xx = x.clamp(0, w as i32 - 1) as usize;
        let yy = y.clamp(0, h as i32 - 1) as usize;
        src[(yy * w + xx) * 4 + c]
    };
    // 1단: 가로 확대
    let mut mid = vec![0f32; ow * h * 4];
    for y in 0..h {
        for ox in 0..ow {
            let sx = (ox as f32 + 0.5) / f as f32 - 0.5;
            let x0 = sx.floor() as i32;
            let t = sx - x0 as f32;
            for c in 0..4 {
                mid[(y * ow + ox) * 4 + c] =
                    catmull(get(x0 - 1, y as i32, c), get(x0, y as i32, c), get(x0 + 1, y as i32, c), get(x0 + 2, y as i32, c), t);
            }
        }
    }
    // 2단: 세로 확대
    for oy in 0..oh {
        let sy = (oy as f32 + 0.5) / f as f32 - 0.5;
        let y0 = sy.floor() as i32;
        let t = sy - y0 as f32;
        for x in 0..ow {
            let i = (oy * ow + x) * 4;
            for c in 0..4 {
                let p0 = mid[(((y0 - 1).clamp(0, h as i32 - 1) as usize) * ow + x) * 4 + c];
                let p1 = mid[(((y0).clamp(0, h as i32 - 1) as usize) * ow + x) * 4 + c];
                let p2 = mid[(((y0 + 1).clamp(0, h as i32 - 1) as usize) * ow + x) * 4 + c];
                let p3 = mid[(((y0 + 2).clamp(0, h as i32 - 1) as usize) * ow + x) * 4 + c];
                let v = catmull(p0, p1, p2, p3, t).clamp(0.0, 255.0);
                out.rgba[i + c] = v as u8;
            }
            let a = out.rgba[i + 3] as f32 / 255.0;
            if a > 0.004 {
                for c in 0..3 {
                    out.rgba[i + c] = (out.rgba[i + c] as f32 / a).clamp(0.0, 255.0) as u8;
                }
            } else {
                out.rgba[i] = 255;
                out.rgba[i + 1] = 255;
                out.rgba[i + 2] = 255;
            }
        }
    }
    let _ = at;
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upscale_keeps_a_single_dark_line() {
        let mut img = Image::filled(40, 20, [255, 255, 255, 255]);
        for y in 0..20 {
            img.set(20, y, [20, 20, 20, 255]);
        }
        let up = upscale(&img, 3);
        assert_eq!((up.w, up.h), (120, 60));
        let mut dark = 0;
        for x in 0..up.w {
            if up.get(x, 30)[0] < 160 {
                dark += 1;
            }
        }
        assert!(dark >= 1 && dark <= 4, "3배 확대에서 세로선 폭이 {}px", dark);
    }
}
