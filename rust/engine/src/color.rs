//! 선 색(획 색) 분석 — 색으로 흐름 계통(매체)을 나눈다.
//!
//! 컬러 P&ID(예: 회처리설비 계통도)는 파랑=물, 갈색=회, 회색=공기처럼
//! 선 색이 곧 매체다. 흑백 도면은 색이 없으므로(무채색) 연결 구조와
//! 양 끝 부품 종류로 매체를 정한다.

use crate::png::Image;

/// 매체(계통). 색은 화면·재작도에서 루프마다 쓰는 기본색.
pub struct Medium {
    pub name: &'static str,
    pub en: &'static str,
    pub ko: &'static str,
    pub color: [u8; 3],
}

pub const NMED: usize = 12;
pub const MEDIUMS: [Medium; NMED] = [
    Medium { name: "cooling_water", en: "COOLING WATER", ko: "냉각수", color: [31, 118, 235] },
    Medium { name: "chilled_water", en: "CHILLED WATER", ko: "냉수", color: [0, 158, 196] },
    Medium { name: "steam", en: "STEAM", ko: "증기", color: [224, 76, 62] },
    Medium { name: "condensate", en: "CONDENSATE", ko: "응축수", color: [190, 112, 44] },
    Medium { name: "supply_air", en: "SUPPLY AIR", ko: "급기", color: [40, 160, 74] },
    Medium { name: "return_air", en: "RETURN AIR", ko: "환기", color: [126, 76, 220] },
    Medium { name: "exhaust", en: "EXHAUST", ko: "배기", color: [120, 128, 140] },
    Medium { name: "power", en: "POWER / CONTROL", ko: "전력·제어", color: [240, 160, 40] },
    Medium { name: "ash", en: "ASH", ko: "회·분진", color: [154, 106, 63] },
    Medium { name: "water", en: "WATER / SLURRY", ko: "용수·슬러리", color: [35, 96, 168] },
    Medium { name: "air", en: "COMPRESSED AIR", ko: "압축공기", color: [92, 106, 122] },
    Medium { name: "unknown", en: "UNKNOWN", ko: "미상", color: [138, 148, 166] },
];

/// 색상환 8칸: 0 빨강 1 주황 2 노랑 3 초록 4 청록 5 파랑 6 보라 7 무채
pub fn hue_bucket(c: [u8; 3]) -> u8 {
    let (r, g, b) = (c[0] as f32, c[1] as f32, c[2] as f32);
    let mx = r.max(g).max(b);
    let mn = r.min(g).min(b);
    let d = mx - mn;
    if d < 26.0 || mx < 40.0 {
        return 7;
    }
    let h = if mx == r {
        60.0 * (((g - b) / d) % 6.0)
    } else if mx == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    let h = if h < 0.0 { h + 360.0 } else { h };
    match h {
        h if h < 20.0 || h >= 345.0 => 0,
        h if h < 45.0 => 1,
        h if h < 70.0 => 2,
        h if h < 160.0 => 3,
        h if h < 200.0 => 4,
        h if h < 255.0 => 5,
        h if h < 320.0 => 6,
        _ => 0,
    }
}

pub fn chroma(c: [u8; 3]) -> f32 {
    let mx = c[0].max(c[1]).max(c[2]) as f32;
    let mn = c[0].min(c[1]).min(c[2]) as f32;
    (mx - mn) / 255.0
}

/// 색이 뚜렷한가 (흑백 스캔/회색 사진이면 false)
pub fn is_chromatic(c: [u8; 3]) -> bool {
    chroma(c) > 0.12 && c[0].max(c[1]).max(c[2]) > 55
}

/// 한 점 주변의 진한(잉크) 픽셀 색을 모아 대표 색을 낸다.
pub fn sample_color(img: &Image, x: f32, y: f32, r: i32) -> Option<[u8; 3]> {
    // 진한 픽셀 중 '가장 색이 뚜렷한' 것들의 평균 — 컬러 배관의 선 색을 잡는다.
    let mut px: Vec<[u8; 3]> = Vec::new();
    for dy in -r..=r {
        for dx in -r..=r {
            let xx = x as i32 + dx;
            let yy = y as i32 + dy;
            if xx < 0 || yy < 0 || xx >= img.w as i32 || yy >= img.h as i32 {
                continue;
            }
            let c = img.get(xx as usize, yy as usize);
            if c[3] < 128 {
                continue;
            }
            let l = (c[0] as u32 * 299 + c[1] as u32 * 587 + c[2] as u32 * 114) / 1000;
            if l > 205 {
                continue;
            }
            px.push([c[0], c[1], c[2]]);
        }
    }
    if px.len() < 2 {
        return None;
    }
    px.sort_by(|a, b| chroma(*b).partial_cmp(&chroma(*a)).unwrap());
    let keep = (px.len() / 8).max(1);
    let mut acc = [0u32; 3];
    for c in px.iter().take(keep) {
        acc[0] += c[0] as u32;
        acc[1] += c[1] as u32;
        acc[2] += c[2] as u32;
    }
    Some([(acc[0] / keep as u32) as u8, (acc[1] / keep as u32) as u8, (acc[2] / keep as u32) as u8])
}

/// 폴리라인을 따라가며 가장 많이 나온 진한 색.
pub fn path_color(img: &Image, pts: &[(f32, f32)]) -> [u8; 3] {
    if pts.len() < 2 {
        return [80, 86, 98];
    }
    let mut acc = [0f32; 3];
    let mut n = 0f32;
    for w in pts.windows(2) {
        let (x1, y1) = w[0];
        let (x2, y2) = w[1];
        let len = ((x2 - x1).powi(2) + (y2 - y1).powi(2)).sqrt();
        let steps = (len / 6.0).ceil().max(1.0) as i32;
        for k in 0..=steps {
            let t = k as f32 / steps as f32;
            let x = x1 + (x2 - x1) * t;
            let y = y1 + (y2 - y1) * t;
            if let Some(c) = sample_color(img, x, y, 3) {
                acc[0] += c[0] as f32;
                acc[1] += c[1] as f32;
                acc[2] += c[2] as f32;
                n += 1.0;
            }
        }
    }
    if n < 1.0 {
        [80, 86, 98]
    } else {
        [(acc[0] / n) as u8, (acc[1] / n) as u8, (acc[2] / n) as u8]
    }
}

/// 획 색 → 매체 후보 (색만으로). 확신이 없으면 None.
pub fn medium_by_color(c: [u8; 3]) -> Option<usize> {
    if !is_chromatic(c) {
        return None;
    }
    let h = hue_bucket(c);
    Some(match h {
        0 => 2,  // 빨강 = 증기
        1 => 3,  // 주황/갈색 = 응축수 또는 회 (구조가 가른다)
        2 => 9,  // 노랑 = 용수
        3 => 4,  // 초록 = 급기
        4 => 1,  // 청록 = 냉수
        5 => 0,  // 파랑 = 냉각수
        6 => 5,  // 보라 = 환기
        _ => 10, // 무채 = 압축공기
    })
}

/// 밝기를 조금 바꿔 루프마다 다른 색을 만든다.
pub fn shade(c: [u8; 3], k: f32) -> [u8; 3] {
    let f = |v: u8| -> u8 {
        let x = v as f32 * k;
        x.clamp(0.0, 255.0) as u8
    };
    [f(c[0]), f(c[1]), f(c[2])]
}
