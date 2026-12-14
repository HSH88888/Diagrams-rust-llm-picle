//! Diagram Brain v2.1.4 — 2단계 비전 판독 런타임 (Qwen3.5-4B · mistral.rs)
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
//!   * `dgv_init_android(env, context)` — 안드로이드 TLS(인증서 검증)를 켠다. 앱이
//!     `NativeVlm.initContext(context)` 로 **모델을 올리기 전에** 한 번 부른다.
//!   * `dgv_free(ptr, len)`, `dgv_state()` — 메모리 해제·상태.
//!
//! ── v2.1.4: `4B로 읽기` 가 `RING_CONFIG must be set: NotPresent` 로 멈추던 문제 ──
//!
//! `vlm/Cargo.toml` 의 mistralrs 기능에 `"ring"` 이 켜져 있었다. mistral.rs 에서 그것은
//! TLS 가 아니라 **여러 서버로 나눠 돌리는 ring-allreduce** 이고, 그 빌드는 모델을
//! 올릴 때마다 `RingConfig::load()`(mistralrs-quant/src/distributed/mod.rs:32)를
//! 지나면서 `RING_CONFIG` 환경변수를 요구한다. 폰에는 그런 환경이 없으니 panic:
//!
//! ```text
//! RING_CONFIG must be set: NotPresent
//!   (mistralrs-quant/src/distributed/mod.rs:32) · step 3: builder_start
//! ```
//!
//! 그래서 `"ring"` 을 뺐다(단일 기기 CPU 추론에는 필요 없다). TLS 는 그대로
//! rustls + aws-lc-rs 가 맡으므로 v2.1.3 의 안드로이드 인증서 검증 수정은 그대로 산다.
//! 빌드 스크립트(vlm/build-android.sh)는 .so 안에 `RING_CONFIG` 문자열이 다시
//! 들어오면 실패하도록 확인 단계를 두었다.
//!
//! ── v2.1.3: `4B로 읽기` 가 `Expect rustls-platform-verifier to be initialized` 로 멈추던 문제 ──
//!
//! 4B 를 올리면 mistral.rs 가 **GGUF 머리말로 원본 모델 이름을 찾아** Hugging Face 에
//! `config.json`·`tokenizer.json` 같은 곁파일을 물어본다(비전 GGUF 는 이 경로가 꼭 지나간다).
//! 그 HTTP 는 hf-hub → reqwest 0.13 이고, reqwest 0.13 은 인증서 검증을
//! `rustls-platform-verifier` 에 맡긴다. 그 크레이트는 안드로이드에서 **JVM 과 Context 를
//! 먼저 받아 두지 않으면** 검증하는 순간 panic 한다:
//!
//! ```text
//! Expect rustls-platform-verifier to be initialized
//!   (rustls-platform-verifier-0.7.1/src/android.rs:90)
//! ```
//!
//! 그래서 0.7.1 이 실제로 내놓은 API(`android::init_with_env`)를 그대로 쓴다 —
//! 0.7.1 에는 `init_hosted` 가 없다(그 이름은 옛 0.5 이하 문서의 것). 초기화는
//! `Once`(원자 값)로 감싸 여러 번 불러도 한 번만 하고, panic 은 `catch_unwind` 로
//! 잡아 **앱을 죽이지 않고 -1 로 돌려준다.**
//!
//! ── v2.1.2: 폰에서 `4B로 읽기` 를 누르면 앱이 그냥 꺼지던 문제 ──────────
//!
//! `panic = "abort"` 로 빌드된 .so 는 **Rust 가 한 번 panic 하면 프로세스를 그대로
//! 끝낸다.** 안드로이드에서 그것은 곧 "앱이 튕김" 이고, Kotlin 은 오류 문장을
//! 받을 기회조차 없다. 그래서:
//!   * `panic = "unwind"` (Cargo.toml) — panic 이 스택을 풀고 돌아올 수 있게.
//!   * `load`·`ask` 를 `catch_unwind` 로 감싸 **panic → 오류 코드 -4 + 문장**.
//!   * panic hook 이 panic 문장과 파일:줄을 `LAST_ERROR` 와 추적 로그에 남긴다.
//!   * 8MB 스택 스레드에서 모델을 올린다(안드로이드 기본 1MB 에서 스택 넘침 방지).
//!   * 단계마다 `$dir/vlm_last_trace.log` 에 즉시 flush — `lmkd` 가 메모리 때문에
//!     프로세스를 죽여도 **어느 단계에서** 죽었는지 앱이 다음 실행에 읽을 수 있다.
//!   * `MAX_CONTEXT` 8192 → 2048, `MAX_EDGE` 1280 → 768 — KV 캐시·비전 토큰을 줄여
//!     애초에 메모리로 죽지 않게.

use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Mutex, MutexGuard, Once, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use mistralrs::{GgufModelBuilder, MultimodalMessages, TextMessageRole, TokenSource};

pub const MODEL_FILE: &str = "Qwen3.5-4B-Q4_K_M.gguf";
pub const MMPROJ_FILE: &str = "mmproj-F16.gguf";

/// 사진 긴 변 상한 — 4B 비전이 한 장에 쓰는 토큰을 줄여 폰에서 감당하게 한다.
/// v2.1.2: 1280 → 768 (비전 타워가 보는 픽셀 수가 절반 이하로 줄어든다)
pub const MAX_EDGE: u32 = 768;

/// v2.1.0 — 문맥(시퀀스) 길이 상한. Qwen3.5-4B 의 native 문맥은 수십만 토큰이라
/// CPU·폰에서 그대로 잡으면 KV 캐시만으로 수 GB 를 예약한다.
/// v2.1.2: 8192 → 2048 — 사진 한 장 + 지시문 + JSON 답에는 2K 면 충분하고,
/// KV 캐시 예약이 1/4 로 줄어 4B 가 폰 메모리에 들어간다.
pub const MAX_CONTEXT: usize = 2048;

/// 모델을 올리고 묻는 일은 **전용 스레드**에서 한다.
/// 안드로이드의 기본 스레드 스택은 1MB 라, mistral.rs 가 깊게 들어가는 순간
/// 스택 넘침(SIGSEGV)으로 프로세스가 죽는다. 8MB 를 준다.
pub const STACK_BYTES: usize = 8 * 1024 * 1024;

/// 추적 로그 이름 — 앱(Kotlin `VlmTraceLog.FILE_NAME`)과 같은 문자열이어야 한다.
pub const TRACE_FILE: &str = "vlm_last_trace.log";

/// panic 을 잡았을 때 앱에 돌려주는 코드(앱은 이 값을 "네이티브 패닉" 으로 읽는다).
pub const RC_PANIC: i32 = -4;

/// `LAST_ERROR` 에 담아 두는 문장의 상한 — 화면에 띄울 수 있는 길이만.
const ERROR_CAP: usize = 4000;

/// v2.1.0 — 마지막 실패의 진짜 까닭.
///
/// 예전 `load` 는 어떤 실패든 `-1` 만 돌려줬고, 화면에는 "코드 -1" 밖에 쓸 수 없었다.
/// 이제 anyhow 오류 전체(문맥 사슬 포함)·panic 문장을 이 자리에 남기고
/// `dgv_last_error()` 로 꺼낸다.
static LAST_ERROR: OnceLock<Mutex<String>> = OnceLock::new();

fn err_slot() -> &'static Mutex<String> {
    LAST_ERROR.get_or_init(|| Mutex::new(String::new()))
}

/// 잠금이 panic 으로 오염(poison)돼도 **내용은 그대로 쓴다.**
/// (panic 방어가 목적이므로 "오염됐으니 못 쓴다" 로 다시 죽으면 안 된다)
fn lock_or_recover<T>(m: &'static Mutex<T>) -> MutexGuard<'static, T> {
    match m.lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    }
}

fn set_last_error(msg: String) {
    let mut g = lock_or_recover(err_slot());
    *g = clip(msg, ERROR_CAP);
}

/// 글자 경계를 지켜 자른다(UTF-8 중간에서 자르면 문장이 깨진다).
fn clip(mut s: String, cap: usize) -> String {
    if s.len() <= cap {
        return s;
    }
    let mut end = cap;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    s.truncate(end);
    s.push('…');
    s
}

/// 앱이 화면에 그대로 띄울 오류 문장(없으면 빈 문자열).
pub fn last_error() -> String {
    match err_slot().lock() {
        Ok(g) => g.clone(),
        Err(p) => p.into_inner().clone(),
    }
}

/* ── 단계 추적 로그 ──────────────────────────────────────────────────
 * `lmkd`(안드로이드 메모리 감시)는 프로세스를 예고 없이 SIGKILL 한다. 그때는
 * 어떤 오류 문장도 남지 않으므로, **단계마다 디스크에 먼저 적고 flush** 해 둔다.
 * 다음 실행에서 앱이 이 파일을 읽어 "지난번엔 step 3 에서 끝났다" 를 보여 준다.
 */

static TRACE_DIR: OnceLock<Mutex<Option<String>>> = OnceLock::new();

fn trace_dir_slot() -> &'static Mutex<Option<String>> {
    TRACE_DIR.get_or_init(|| Mutex::new(None))
}

fn trace_path() -> Option<PathBuf> {
    lock_or_recover(trace_dir_slot())
        .as_ref()
        .map(|d| PathBuf::from(d).join(TRACE_FILE))
}

/// `HH:MM:SSZ (epoch N)` — chrono 없이. 사람이 읽고, 앱은 시각을 그대로 보여 준다.
fn stamp() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let sod = secs % 86_400;
    format!(
        "{:02}:{:02}:{:02}Z (epoch {})",
        sod / 3600,
        (sod / 60) % 60,
        sod % 60,
        secs
    )
}

/// 새 실행 — 로그를 비우고 머리말을 쓴다. 모델 폴더를 기억해 둔다.
fn trace_begin(dir: &str, op: &str) {
    *lock_or_recover(trace_dir_slot()) = Some(dir.to_string());
    let head = format!(
        "--- {} {} start (runtime v2.1.4 · maxEdge {MAX_EDGE} · maxContext {MAX_CONTEXT}) ---\n",
        stamp(),
        op
    );
    if let Some(p) = trace_path() {
        let _ = std::fs::write(&p, head);
    }
    trace_mem("mem at start");
}

/// 이미 있는 로그에 한 줄 덧붙인다(추적할 폴더가 없으면 아무것도 하지 않는다).
fn trace_line(msg: &str) {
    let Some(p) = trace_path() else {
        return;
    };
    let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&p) else {
        return;
    };
    let _ = writeln!(f, "{}", msg);
    let _ = f.flush();
    // flush 만으로는 페이지 캐시에만 있을 수 있다 — SIGKILL 전에 디스크로 보낸다
    let _ = f.sync_all();
}

/// 지금 실행 중인 op 의 머리말(로그는 지우지 않는다 — load 단계를 남겨 둔다).
fn trace_mark(op: &str) {
    if trace_path().is_some() {
        trace_line(&format!("--- {} {} start ---", stamp(), op));
    }
}

fn trace_end(outcome: &str) {
    trace_line(&format!("end: {}", outcome));
}

/// 남은 메모리를 로그에 남긴다 — OOM 으로 죽었는지 나중에 가릴 수 있게.
fn trace_mem(tag: &str) {
    if trace_path().is_none() {
        return;
    }
    let Ok(text) = std::fs::read_to_string("/proc/meminfo") else {
        return;
    };
    for line in text.lines().take(3) {
        if line.starts_with("MemTotal") || line.starts_with("MemAvailable") || line.starts_with("MemFree") {
            trace_line(&format!("{}: {}", tag, line.trim()));
        }
    }
}

/* ── panic hook ───────────────────────────────────────────────────── */

static HOOK: Once = Once::new();

fn payload_text(p: &(dyn std::any::Any + Send)) -> String {
    if let Some(s) = p.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = p.downcast_ref::<String>() {
        s.clone()
    } else {
        "알 수 없는 panic".to_string()
    }
}

/// panic 이 나면 **문장과 위치**를 남기고, 원래 hook(Logcat)도 그대로 부른다.
fn install_panic_hook() {
    HOOK.call_once(|| {
        let prev = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let msg = payload_text(info.payload());
            let loc = info
                .location()
                .map(|l| format!("{}:{}", l.file(), l.line()))
                .unwrap_or_else(|| "위치 미상".to_string());
            set_last_error(format!("네이티브 패닉: {msg} ({loc})"));
            trace_line(&format!("panic: {msg} ({loc})"));
            prev(info);
        }));
    });
}

/* ── 안드로이드 TLS 초기화 (v2.1.3) ─────────────────────────────────
 * reqwest 0.13(hf-hub 경유)은 인증서 검증을 rustls-platform-verifier 에 맡긴다.
 * 그 크레이트는 안드로이드에서 JVM·Context 를 먼저 받아 두지 않으면 검증하는 순간
 * `Expect rustls-platform-verifier to be initialized` 로 panic 한다.
 * 그래서 앱이 Context 를 들고 들어오는 문(JNI 다리)에서 한 번 초기화해 둔다.
 *
 * 0 = 아직 안 했다, 1 = 성공, -1 = 실패(다시 시도하지 않는다)
 */
static TLS_INIT: AtomicI32 = AtomicI32::new(0);

/// 안드로이드에서 `NativeVlm.initContext(context)` 가 부른다.
///
/// * 여러 번 불러도 실제 초기화는 **한 번만** 한다(이미 했으면 그 결과를 그대로 돌려준다).
/// * panic 은 `catch_unwind` 로 잡아 -1 로 돌려준다 — JNI 경계로 panic 이 넘어가면
///   그 자리에서 프로세스가 죽기 때문이다.
/// * 0 = 성공, -1 = 실패(까닭은 `dgv_last_error()`).
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "C" fn dgv_init_android(env: *mut std::ffi::c_void, context: *mut std::ffi::c_void) -> i32 {
    install_panic_hook();
    let prev = TLS_INIT.load(Ordering::SeqCst);
    if prev != 0 {
        return if prev > 0 { 0 } else { -1 };
    }
    let rc = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        init_android_tls(env, context)
    }))
    .unwrap_or(-1);
    TLS_INIT.store(if rc == 0 { 1 } else { -1 }, Ordering::SeqCst);
    rc
}

#[cfg(target_os = "android")]
fn init_android_tls(env: *mut std::ffi::c_void, context: *mut std::ffi::c_void) -> i32 {
    if env.is_null() || context.is_null() {
        set_last_error("TLS 초기화: JNIEnv 또는 Context 가 비어 있습니다".to_string());
        return -1;
    }
    // 0.7.1 의 입구는 `init_with_env(&mut Env, JObject)` 다(init_hosted 는 없다).
    let mut unowned = unsafe { jni::EnvUnowned::from_raw(env as *mut jni::sys::JNIEnv) };
    let raw = context as jni::sys::jobject;
    let outcome = unowned
        .with_env(|e| {
            let ctx = unsafe { jni::objects::JObject::from_raw(e, raw) };
            rustls_platform_verifier::android::init_with_env(e, ctx)
        })
        .into_outcome();
    match outcome {
        jni::Outcome::Ok(()) => 0,
        jni::Outcome::Err(err) => {
            set_last_error(format!("TLS 초기화 실패: {err}"));
            -1
        }
        jni::Outcome::Panic(_) => {
            set_last_error("TLS 초기화 중 네이티브 패닉".to_string());
            -1
        }
    }
}

/// 안드로이드가 아닌 곳(호스트 시험)에서는 할 일이 없다.
#[cfg(not(target_os = "android"))]
#[no_mangle]
pub extern "C" fn dgv_init_android(_env: *mut std::ffi::c_void, _context: *mut std::ffi::c_void) -> i32 {
    0
}

/// 추적 로그에 남길 TLS 상태 한 마디.
fn tls_state_text() -> &'static str {
    match TLS_INIT.load(Ordering::SeqCst) {
        1 => "ok",
        -1 => "실패 — 네트워크 인증서 검증이 panic 할 수 있습니다",
        _ => "없음 — 앱이 initContext 를 부르지 않았습니다(네트워크 인증서 검증 시 panic)",
    }
}

/* ── 모델 상태 ─────────────────────────────────────────────────────── */

struct Runtime {
    model: mistralrs::Model,
    rt: tokio::runtime::Runtime,
}

static RUNTIME: OnceLock<Mutex<Option<Runtime>>> = OnceLock::new();
/// 두 스레드가 동시에 4.2GB 모델을 올리면 그 자체로 OOM 이다 — 한 번에 하나만.
static LOADING: AtomicBool = AtomicBool::new(false);

fn slot() -> &'static Mutex<Option<Runtime>> {
    RUNTIME.get_or_init(|| Mutex::new(None))
}

/// 올리는 동안 잠그는 표 — 함수를 벗어나면(panic 포함) 자동으로 풀린다.
struct LoadingGuard;

impl LoadingGuard {
    fn acquire() -> Option<Self> {
        if LOADING.swap(true, Ordering::SeqCst) {
            None
        } else {
            Some(LoadingGuard)
        }
    }
}

impl Drop for LoadingGuard {
    fn drop(&mut self) {
        LOADING.store(false, Ordering::SeqCst);
    }
}

/* ── 8MB 스택 + panic 차단 실행기 ─────────────────────────────────── */

/// `f` 를 8MB 스택 전용 스레드에서 돌리고, 그 안의 panic 을 잡아 오류로 바꾼다.
///
/// 돌려주는 오류는 `(코드, 문장)` — 앱은 코드로 분기하고 문장을 그대로 보여 준다.
fn run_guarded<T, F>(name: &str, f: F) -> Result<T, (i32, String)>
where
    F: FnOnce() -> Result<T, (i32, String)> + Send + 'static,
    T: Send + 'static,
{
    let spawned = std::thread::Builder::new()
        .name(name.to_string())
        .stack_size(STACK_BYTES)
        .spawn(move || std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)));
    let handle = match spawned {
        Ok(h) => h,
        Err(e) => return Err((-5, format!("작업 스레드를 만들지 못했습니다: {e}"))),
    };
    // join → Result<catch_unwind 결과, 스레드 자체가 죽었는가>
    //      → Ok(Ok(Ok(v))) 성공 · Ok(Ok(Err(e))) 실패 · Ok(Err(_)) panic · Err(_) 스레드 사망
    match handle.join() {
        Ok(Ok(Ok(v))) => Ok(v),
        Ok(Ok(Err(e))) => Err(e),
        // 차단막 안에서 panic — hook 이 남긴 문장을 그대로 쓴다
        Ok(Err(_)) | Err(_) => Err((RC_PANIC, panic_error())),
    }
}

fn panic_error() -> String {
    let msg = last_error();
    if msg.is_empty() {
        "네이티브 패닉 — 런타임이 오류 문장을 남기지 않았습니다".to_string()
    } else {
        msg
    }
}

/* ── 모델 올리기 ───────────────────────────────────────────────────── */

/// 모델을 한 번만 올린다. 이미 올라 있으면 0.
pub fn load(dir: &str) -> i32 {
    install_panic_hook();
    set_last_error(String::new());
    trace_begin(dir, "load");
    trace_line("step 0: begin");

    // 이미 올라와 있으면 그대로 0
    if lock_or_recover(slot()).is_some() {
        trace_end("ok (이미 올라와 있음)");
        return 0;
    }
    let Some(_loading) = LoadingGuard::acquire() else {
        let msg = "다른 스레드가 이미 모델을 올리는 중입니다".to_string();
        set_last_error(msg.clone());
        trace_end(&format!("error -3 · {msg}"));
        return -3;
    };

    // v2.1.1 — 안드로이드에는 HOME 이 없다.
    // mistral.rs·hf-hub·dirs 가 "No home directory." 로 죽던 자리라,
    // 모델 폴더를 HOME 으로 삼아 캐시 자리를 미리 만든다.
    trace_line("step 1: prepare_env");
    prepare_env(dir);
    // v2.1.3 — 안드로이드 TLS. 비전 GGUF 는 HF 에 곁파일을 물어보므로 이 상태가 중요하다.
    trace_line(&format!("tls: {}", tls_state_text()));

    let dir_owned = dir.to_string();
    let res = run_guarded("vlm-load", move || load_inner(dir_owned));
    match res {
        Ok(()) => {
            trace_end("ok");
            0
        }
        Err((code, why)) => {
            set_last_error(why.clone());
            trace_line(&format!("end: error {code} · {why}"));
            code
        }
    }
}

fn load_inner(dir: String) -> Result<(), (i32, String)> {
    trace_line("step 2: tokio_rt");
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        // 워커도 같은 8MB 스택 — 토크나이저·비전 전처리가 깊게 들어가도 버틴다
        .thread_stack_size(STACK_BYTES)
        .enable_all()
        .build()
        .map_err(|e| (-2, format!("tokio 런타임을 만들지 못했습니다: {e}")))?;

    trace_line(&format!(
        "step 3: builder_start ({MODEL_FILE} · {MMPROJ_FILE} · maxEdge {MAX_EDGE} · maxContext {MAX_CONTEXT} · cpu)"
    ));
    trace_mem("mem before build");
    let built = rt.block_on(async move { GgubBuilder(dir).build().await });
    match built {
        Ok(model) => {
            trace_line("step 4: build_ok");
            trace_mem("mem after build");
            *lock_or_recover(slot()) = Some(Runtime { model, rt });
            Ok(())
        }
        Err(e) => {
            // anyhow 의 {:#} — "context: cause" 사슬을 한 줄로 이어 준다
            Err((-1, format!("{e:#}")))
        }
    }
}

/// v2.1.1 — 런타임이 찾는 홈·캐시·임시 폴더를 모델 폴더 아래에 만든다.
///
/// 앱(Kotlin)도 `Os.setenv` 로 같은 값을 넣지만, .so 를 다른 경로로 부르는 곳
/// (시험·CLI)에서도 같게 동작하도록 Rust 에서 한 번 더 맡아 둔다.
/// `set_var` 는 프로세스 전역이라 한 번만 넣으면 그 뒤 모든 호출이 본다.
fn prepare_env(dir: &str) {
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
            // v2.1.3 — 이 폰 런타임은 토큰 없이 공개 모델만 본다.
            //   (CacheToken 이면 $HOME/.cache/huggingface/token 을 뒤져 '없다' 경고를 남긴다)
            .with_token_source(TokenSource::None)
            .with_max_edge(MAX_EDGE)
            .with_force_cpu()
            // 한 번에 한 질문만 — KV 캐시를 늘리지 않는다
            .with_max_num_seqs(1)
            // v2.1.2 — 문맥 길이를 2K 로 묶어 KV 캐시 예약을 줄인다(폰 메모리)
            .with_max_model_len(MAX_CONTEXT)
            .build()
            .await?;
        Ok(model)
    }
}

/* ── 묻기 ─────────────────────────────────────────────────────────── */

/// 사진 + 지시문 → 답. 실패하면 Err(문자열).
pub fn ask(rgba: &[u8], w: usize, h: usize, prompt: &str) -> Result<String, String> {
    install_panic_hook();
    trace_mark("ask");
    trace_line(&format!("ask: {w}x{h} · 지시문 {}자", prompt.chars().count()));
    trace_mem("mem before ask");

    // 8MB 스택 스레드로 넘기려면 사진을 소유해야 한다 — 호출자 버퍼는 곧바로 풀린다
    let buf = rgba.to_vec();
    let p = prompt.to_string();
    let res = run_guarded("vlm-ask", move || -> Result<String, (i32, String)> {
        ask_inner(&buf, w, h, &p).map_err(|e| (-1, e))
    });
    match res {
        Ok(text) => {
            trace_line(&format!("ask ok: {}자", text.chars().count()));
            trace_end("ask_ok");
            Ok(text)
        }
        Err((code, why)) => {
            trace_end(&format!("ask_error {code} · {why}"));
            Err(why)
        }
    }
}

fn ask_inner(rgba: &[u8], w: usize, h: usize, prompt: &str) -> Result<String, String> {
    let mut guard = lock_or_recover(slot());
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
    let buf: ImageBuffer<Rgba<u8>, _> =
        ImageBuffer::from_raw(w as u32, h as u32, rgba[..w * h * 4].to_vec())?;
    Some(image::DynamicImage::ImageRgba8(buf))
}

pub fn state() -> String {
    let up = slot().lock().map(|g| g.is_some()).unwrap_or(false);
    let busy = LOADING.load(Ordering::SeqCst);
    format!(
        "{{\"loaded\":{},\"loading\":{},\"model\":\"Qwen3.5-4B\",\"quant\":\"Q4_K_M\",\"maxEdge\":{},\"maxContext\":{},\"stackMb\":{},\"device\":\"cpu\"}}",
        up,
        busy,
        MAX_EDGE,
        MAX_CONTEXT,
        STACK_BYTES / (1024 * 1024)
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
    20104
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
    // ask() 가 8MB 스택 스레드로 넘기며 한 번만 복사한다 — 여기서 또 복사하지 않는다
    let buf = unsafe { std::slice::from_raw_parts(rgba, n) };
    let p = cstr(prompt);
    match ask(buf, w as usize, h as usize, p) {
        Ok(text) => leak(text.into_bytes(), out_len),
        Err(e) => leak(
            format!("{{\"error\":\"{}\"}}", esc(&e)).into_bytes(),
            out_len,
        ),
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
