//! C ABI used by the thin JNI shim (jni_shim.c). No JNI types here so the
//! same code links on the phone and on the host for tests.

use std::ffi::CStr;
use std::os::raw::c_char;

#[no_mangle]
pub extern "C" fn dg_version() -> i32 {
    20002
}

unsafe fn cstr<'a>(p: *const c_char) -> &'a str {
    if p.is_null() {
        ""
    } else {
        CStr::from_ptr(p).to_str().unwrap_or("")
    }
}

fn leak(mut v: Vec<u8>, out_len: *mut i32) -> *mut u8 {
    v.shrink_to_fit();
    let len = v.len();
    let ptr = v.as_mut_ptr();
    std::mem::forget(v);
    if !out_len.is_null() {
        unsafe {
            *out_len = len as i32;
        }
    }
    ptr
}

fn parse_rgba(ptr: *const u8, w: i32, h: i32) -> Option<(Vec<u8>, usize, usize)> {
    if ptr.is_null() || w <= 0 || h <= 0 || w > 12000 || h > 12000 {
        return None;
    }
    let n = w as usize * h as usize * 4;
    let slice = unsafe { std::slice::from_raw_parts(ptr, n) };
    Some((slice.to_vec(), w as usize, h as usize))
}

/// Full analysis → JSON (UTF-8).
#[no_mangle]
pub extern "C" fn dg_analyze(
    rgba: *const u8,
    w: i32,
    h: i32,
    learn: *const c_char,
    edits: *const c_char,
    out_len: *mut i32,
) -> *mut u8 {
    let Some((buf, ww, hh)) = parse_rgba(rgba, w, h) else {
        return leak(b"{\"ok\":false,\"error\":\"bad image\"}".to_vec(), out_len);
    };
    let path = unsafe { cstr(learn) };
    let edits = unsafe { cstr(edits) };
    match crate::run_analysis_edited(&buf, ww, hh, path, edits) {
        Some(a) => leak(crate::analysis_json(&a).into_bytes(), out_len),
        None => leak(b"{\"ok\":false,\"error\":\"analysis failed\"}".to_vec(), out_len),
    }
}

/// v2.0.0 — 1단계 + 2단계(비전 판독 JSON) 한 번에 → JSON (UTF-8).
#[no_mangle]
pub extern "C" fn dg_analyze_vision(
    rgba: *const u8,
    w: i32,
    h: i32,
    learn: *const c_char,
    edits: *const c_char,
    vision: *const c_char,
    out_len: *mut i32,
) -> *mut u8 {
    let Some((buf, ww, hh)) = parse_rgba(rgba, w, h) else {
        return leak(b"{\"ok\":false,\"error\":\"bad image\"}".to_vec(), out_len);
    };
    let path = unsafe { cstr(learn) };
    let edits = unsafe { cstr(edits) };
    let vision = unsafe { cstr(vision) };
    match crate::run_analysis_vision(&buf, ww, hh, path, edits, vision) {
        Some(a) => leak(crate::analysis_json(&a).into_bytes(), out_len),
        None => leak(b"{\"ok\":false,\"error\":\"analysis failed\"}".to_vec(), out_len),
    }
}

/// 비전 모델에게 보낼 판독 지시문 (사진 크기를 넣어 만든다).
#[no_mangle]
pub extern "C" fn dg_vision_prompt(w: i32, h: i32, out_len: *mut i32) -> *mut u8 {
    let w = w.max(1) as usize;
    let h = h.max(1) as usize;
    leak(crate::vision::prompt(w, h).into_bytes(), out_len)
}

/// 모델 내려받기 계획(주소·크기·이어받을 위치) → JSON.
#[no_mangle]
pub extern "C" fn dg_model_plan(dir: *const c_char, out_len: *mut i32) -> *mut u8 {
    let dir = unsafe { cstr(dir) };
    leak(crate::model_dl::plan_json(dir).into_bytes(), out_len)
}

/// 지금까지 받은 양과 상태 → JSON.
#[no_mangle]
pub extern "C" fn dg_model_state(dir: *const c_char, out_len: *mut i32) -> *mut u8 {
    let dir = unsafe { cstr(dir) };
    leak(crate::model_dl::state_json(dir).into_bytes(), out_len)
}

/// 파일 하나 최종 검증(크기·SHA-256·GGUF 머리) → JSON.
#[no_mangle]
pub extern "C" fn dg_model_verify(dir: *const c_char, name: *const c_char, out_len: *mut i32) -> *mut u8 {
    let dir = unsafe { cstr(dir) };
    let name = unsafe { cstr(name) };
    leak(crate::model_dl::verify_json(dir, name).into_bytes(), out_len)
}

/// Transparent-background cutout at the same size → RGBA bytes.
#[no_mangle]
pub extern "C" fn dg_cutout(rgba: *const u8, w: i32, h: i32, out_len: *mut i32) -> *mut u8 {
    let Some((buf, ww, hh)) = parse_rgba(rgba, w, h) else {
        return leak(Vec::new(), out_len);
    };
    let Some(img) = crate::rgba_to_image(&buf, ww, hh) else {
        return leak(Vec::new(), out_len);
    };
    leak(crate::cutout_rgba(&img), out_len)
}

#[no_mangle]
pub extern "C" fn dg_redraw_png(
    rgba: *const u8,
    w: i32,
    h: i32,
    learn: *const c_char,
    edits: *const c_char,
    out_len: *mut i32,
) -> *mut u8 {
    let Some((buf, ww, hh)) = parse_rgba(rgba, w, h) else {
        return leak(Vec::new(), out_len);
    };
    let Some(img) = crate::rgba_to_image(&buf, ww, hh) else {
        return leak(Vec::new(), out_len);
    };
    leak(crate::redraw_png_edited(&img, unsafe { cstr(learn) }, unsafe { cstr(edits) }), out_len)
}

#[no_mangle]
pub extern "C" fn dg_redraw_svg(
    rgba: *const u8,
    w: i32,
    h: i32,
    learn: *const c_char,
    edits: *const c_char,
    out_len: *mut i32,
) -> *mut u8 {
    let Some((buf, ww, hh)) = parse_rgba(rgba, w, h) else {
        return leak(Vec::new(), out_len);
    };
    let Some(img) = crate::rgba_to_image(&buf, ww, hh) else {
        return leak(Vec::new(), out_len);
    };
    let _ = edits;
    leak(crate::redraw_svg_edited(&img, unsafe { cstr(learn) }, unsafe { cstr(edits) }), out_len)
}

/// Sample diagram as a display list (UTF-8). Korean labels are drawn by the
/// Android canvas from these coordinates.
#[no_mangle]
pub extern "C" fn dg_sample(idx: i32, out_len: *mut i32) -> *mut u8 {
    leak(crate::sample_display(idx.max(0) as usize).into_bytes(), out_len)
}

/// Append one human correction record ("label\tkey\tvalue" etc).
#[no_mangle]
pub extern "C" fn dg_learn(path: *const c_char, line: *const c_char) -> i32 {
    let ok = crate::teach(unsafe { cstr(path) }, unsafe { cstr(line) });
    if ok {
        1
    } else {
        0
    }
}

#[no_mangle]
pub extern "C" fn dg_free(ptr: *mut u8, len: i32) {
    if ptr.is_null() || len < 0 {
        return;
    }
    unsafe {
        let _ = Vec::from_raw_parts(ptr, len as usize, len as usize);
    }
}

/// A tiny self-test the app runs at startup (engine + codec sanity).
#[no_mangle]
pub extern "C" fn dg_selftest() -> i32 {
    let img = crate::png::Image::filled(64, 48, [255, 255, 255, 255]);
    let enc = crate::png::encode_png(&img);
    let dec = crate::png::decode_png(&enc);
    match dec {
        Ok(d) if d.w == 64 && d.h == 48 => 1,
        _ => 0,
    }
}
