//! Diagram Brain v2.0.0 — 2단계 비전 판독 런타임 (Qwen3.5-4B · mistral.rs)
//!
//! **이 크레이트는 이 저장소의 기본 빌드에 들어가지 않는다.** 만든 환경
//! (프로세스당 메모리 2GiB)에서는 mistralrs-core 를 컴파일할 수 없어서
//! 런타임 .so 를 여기서 만들지 못했다. 준비물(코드·빌드 스크립트·JNI)은
//! 다 갖춰 두었으니, 메모리 8GB 이상 머신에서 `vlm/build-android.sh` 를
//! 돌리면 `app/src/main/jniLibs/arm64-v8a/libdiagramvlm.so` 가 생기고
//! 앱은 그것을 자동으로 찾아 쓴다(없으면 1단계만 동작).
//!
//! 계약(앱 ↔ 런타임):
//!   * `dgv_load(dir)` — `dir` 안의 `Qwen3.5-4B-Q4_K_M.gguf` + `mmproj-F16.gguf`
//!     를 CPU 로 올린다. 0 = 성공, 그 밖은 오류 코드.
//!   * `dgv_ask(rgba, w, h, prompt)` — 사진 + 판독 지시문 → 모델 답(UTF-8 JSON 문자열).
//!     앱은 이 답을 `dg_analyze_vision` 에 그대로 넘겨 1단계 선 위에 앉힌다.
//!   * `dgv_free(ptr, len)`, `dgv_state()` — 메모리 해제·상태.

use std::sync::{Mutex, OnceLock};

use mistralrs::{GgufModelBuilder, MultimodalMessages, TextMessageRole};

pub const MODEL_FILE: &str = "Qwen3.5-4B-Q4_K_M.gguf";
pub const MMPROJ_FILE: &str = "mmproj-F16.gguf";
/// 사진 긴 변 상한 — 4B 비전이 한 장에 쓰는 토큰을 줄여 폰에서 감당하게 한다.
pub const MAX_EDGE: u32 = 1280;
/// v2.1.0 — 문맥(시퀀스) 길이 상한. Qwen3.5-4B 의 native 문맥은 수십만 토큰이라
/// CPU·폰에서 그대로 잡으면 KV 캐시만으로 수 GB 를 예약한다. 사진 한 장 + 지시문 +
/// JSON 답에는 8K 면 넉넉하다(`with_max_model_len`).
pub const MAX_CONTEXT: usize = 8192;

/// v2.1.0 — 마지막 `load` 실패의 진짜 까닭.
///
/// 예전 `load` 는 어떤 실패든 `-1` 만 돌려줬고, 화면에는 "코드 -1" 밖에 쓸 수 없었다.
/// 이제 anyhow 오류 전체(문맥 사슬 포함)를 이 자리에 남기고 `dgv_last_error()` 로 꺼낸다.
static LAST_ERROR: OnceLock<Mutex<String>> = OnceLock::new();

fn err_slot() -> &'static Mutex<String> {
    LAST_ERROR.get_or_init(|| Mutex::new(String::new()))
}

fn set_last_error(msg: String) {
    if let Ok(mut g) = err_slot().lock() {
        *g = msg;
    }
}

/// 앱이 화면에 그대로 띄울 오류 문장(없으면 빈 문자열).
pub fn last_error() -> String {
    match err_slot().lock() {
        Ok(g) => g.clone(),
        Err(_) => String::new(),
    }
}

struct Runtime {
    model: mistralrs::Model,
    rt: tokio::runtime::Runtime,
}

static RUNTIME: OnceLock<Mutex<Option<Runtime>>> = OnceLock::new();

fn slot() -> &'static Mutex<Option<Runtime>> {
    RUNTIME.get_or_init(|| Mutex::new(None))
}

/// 모델을 한 번만 올린다. 이미 올라 있으면 0.
pub fn load(dir: &str) -> i32 {
    set_last_error(String::new());
    // v2.1.1 — 안드로이드에는 HOME 이 없다.
    // mistral.rs·hf-hub·dirs 가 "No home directory." 로 죽던 자리라,
    // 모델 폴더를 HOME 으로 삼아 캐시 자리를 미리 만든다.
    prepare_env(dir);
    let mut guard = match slot().lock() {
        Ok(g) => g,
        Err(_) => {
            set_last_error("런타임 잠금을 얻지 못했습니다(다른 스레드가 모델을 올리는 중)".to_string());
            return -3;
        }
    };
    if guard.is_some() {
        return 0;
    }
    let rt = match tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => {
            set_last_error(format!("tokio 런타임을 만들지 못했습니다: {e}"));
            return -2;
        }
    };
    let dir_owned = dir.to_string();
    let built = rt.block_on(async move {
        GgubBuilder(dir_owned).build().await
    });
    match built {
        Ok(model) => {
            *guard = Some(Runtime { model, rt });
            0
        }
        Err(e) => {
            // anyhow 의 {:#} — "context: cause" 사슬을 한 줄로 이어 준다
            set_last_error(format!("{e:#}"));
            -1
        }
    }
}

/// v2.1.1 — 런타임이 찾는 홈·캐시·임시 폴더를 모델 폴더 아래에 만든다.
///
/// 앱(Kotlin)도 `Os.setenv` 로 같은 값을 넣지만, .so 를 다른 경로로 부르는 곳
/// (시험·CLI)에서도 같게 동작하도록 Rust 에서 한 번 더 맡아 둔다.
/// `set_var` 는 프로세스 전역이라 한 번만 넣으면 그 뒤 모든 호출이 본다.
fn prepare_env(dir: &str) {
    use std::path::PathBuf;
    let home = PathBuf::from(dir);
    if std::fs::create_dir_all(&home).is_err() {
        return;
    }
    let mut pairs: Vec<(&str, PathBuf)> = vec![
        ("HOME", home.clone()),
        ("HF_HOME", home.join(".hf")),
        ("XDG_CACHE_HOME", home.join(".cache")),
        ("XDG_DATA_HOME", home.join(".local/share")),
        ("XDG_CONFIG_HOME", home.join(".config")),
        ("TMPDIR", home.join(".tmp")),
    ];
    for (key, path) in pairs.drain(..) {
        let _ = std::fs::create_dir_all(&path);
        let empty = std::env::var_os(key).map(|v| v.is_empty()).unwrap_or(true);
        if empty {
            std::env::set_var(key, &path);
        }
    }
}

/// 로컬 GGUF 디렉터리를 mistral.rs 빌더로 감싼다.
struct GgubBuilder(String);

impl GgubBuilder {
    async fn build(self) -> anyhow::Result<mistralrs::Model> {
        let dir = self.0;
        let model = GgufModelBuilder::new(dir.clone(), vec![MODEL_FILE])
            // 비전 타워(mmproj) — 이것이 있어야 사진을 읽는다
            .with_mmproj_files(vec![MMPROJ_FILE])
            .with_max_edge(MAX_EDGE)
            .with_force_cpu()
            // 한 번에 한 질문만 — KV 캐시를 늘리지 않는다
            .with_max_num_seqs(1)
            // v2.1.0 — 문맥 길이를 8K 로 묶어 KV 캐시 예약을 줄인다(폰 메모리)
            .with_max_model_len(MAX_CONTEXT)
            .build()
            .await?;
        Ok(model)
    }
}

/// 사진 + 지시문 → 답. 실패하면 Err(문자열).
pub fn ask(rgba: &[u8], w: usize, h: usize, prompt: &str) -> Result<String, String> {
    let mut guard = slot().lock().map_err(|_| "런타임 잠금 실패".to_string())?;
    let Some(state) = guard.as_mut() else {
        return Err("모델이 아직 올라가지 않았습니다".to_string());
    };
    let img = rgba_to_image(rgba, w, h).ok_or_else(|| "사진을 읽지 못했습니다".to_string())?;
    let messages = MultimodalMessages::new().add_image_message(
        TextMessageRole::User,
        prompt.to_string(),
        vec![img],
    );
    let rt = &state.rt;
    // 모델은 Send + Sync 이므로 잠금을 쥔 채로 block_on 해도 된다(한 번에 한 질문).
    let model = &state.model;
    let resp = rt
        .block_on(async { model.send_chat_request(messages).await })
        .map_err(|e| format!("모델 오류: {e}"))?;
    resp.choices
        .first()
        .and_then(|c| c.message.content.clone())
        .ok_or_else(|| "빈 답".to_string())
}

fn rgba_to_image(rgba: &[u8], w: usize, h: usize) -> Option<image::DynamicImage> {
    use image::{ImageBuffer, Rgba};
    if w == 0 || h == 0 || rgba.len() < w * h * 4 {
        return None;
    }
    let buf: ImageBuffer<Rgba<u8>, _> = ImageBuffer::from_raw(w as u32, h as u32, rgba[..w * h * 4].to_vec())?;
    Some(image::DynamicImage::ImageRgba8(buf))
}

pub fn state() -> String {
    let up = slot().lock().map(|g| g.is_some()).unwrap_or(false);
    format!(
        "{{\"loaded\":{},\"model\":\"Qwen3.5-4B\",\"quant\":\"Q4_K_M\",\"maxEdge\":{},\"device\":\"cpu\"}}",
        up, MAX_EDGE
    )
}

/* ── C ABI (JNI 다리 vlm/jni_shim.c 가 부른다) ─────────────────────── */

use std::ffi::CStr;
use std::os::raw::c_char;

fn cstr<'a>(p: *const c_char) -> &'a str {
    if p.is_null() {
        ""
    } else {
        unsafe { CStr::from_ptr(p).to_str().unwrap_or("") }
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

#[no_mangle]
pub extern "C" fn dgv_version() -> i32 {
    20000
}

#[no_mangle]
pub extern "C" fn dgv_load(dir: *const c_char) -> i32 {
    load(cstr(dir))
}

/// v2.1.0 — 마지막 `load` 실패의 진짜 오류 문장(UTF-8, 없으면 빈 문자열).
/// JNI 다리(vlm/jni_shim.c)가 `NativeVlm.lastError()` 로 넘긴다.
#[no_mangle]
pub extern "C" fn dgv_last_error(out_len: *mut i32) -> *mut u8 {
    leak(last_error().into_bytes(), out_len)
}

/// 호출자가 쓰고 있는지 알려 준다(0 = 놀고 있음). 앱은 진행 표시에만 쓴다.
#[no_mangle]
pub extern "C" fn dgv_state(out_len: *mut i32) -> *mut u8 {
    leak(state().into_bytes(), out_len)
}

#[no_mangle]
pub extern "C" fn dgv_ask(
    rgba: *const u8,
    w: i32,
    h: i32,
    prompt: *const c_char,
    out_len: *mut i32,
) -> *mut u8 {
    if rgba.is_null() || w <= 0 || h <= 0 {
        return leak(b"{\"error\":\"bad image\"}".to_vec(), out_len);
    }
    let n = w as usize * h as usize * 4;
    let buf = unsafe { std::slice::from_raw_parts(rgba, n) }.to_vec();
    let p = cstr(prompt);
    match ask(&buf, w as usize, h as usize, p) {
        Ok(text) => leak(text.into_bytes(), out_len),
        Err(e) => leak(format!("{{\"error\":\"{}\"}}", crate::esc(&e)).into_bytes(), out_len),
    }
}

#[no_mangle]
pub extern "C" fn dgv_free(ptr: *mut u8, len: i32) {
    if ptr.is_null() || len < 0 {
        return;
    }
    unsafe {
        let _ = Vec::from_raw_parts(ptr, len as usize, len as usize);
    }
}

fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' | '\r' | '\t' => o.push(' '),
            c if (c as u32) < 0x20 => o.push(' '),
            c => o.push(c),
        }
    }
    o
}
