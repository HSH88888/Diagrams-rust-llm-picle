# vlm/ — 2단계 비전 판독 런타임 (Qwen3.5-4B · mistral.rs)

이 폴더는 **준비물**입니다. Diagram Brain 2.0.0 의 APK 에는 **들어가지 않습니다**.

## 왜 빠졌나 (2026-12-13 실측)

| 확인한 것 | 결과 |
|---|---|
| `Qwen/Qwen3.5-4B` | 존재 · `image-text-to-text`(비전) · Apache-2.0 |
| 공개 4bit 양자화본 | `unsloth/Qwen3.5-4B-GGUF` @ `e87f1764` — `Q4_K_M` 2,740,937,888 B + `mmproj-F16` 672,423,616 B · **로그인/토큰 불필요** |
| GGUF 머리 | `general.architecture = "qwen35"`, 32블록, emb 2560, head 16/kv 4, `full_attention_interval=4` + `ssm.*` (하이브리드 SSM) |
| mistral.rs 최신 main | `qwen3_5` / `qwen3_5_moe` 비전 로더 + GGUF+mmproj 경로 있음 (`gguf.rs`, `vision_models/qwen3_5`) |
| 이 컨테이너에서 `aarch64-linux-android` 컴파일 | **실패** — 의존 크레이트 700여 개는 전부 컴파일되지만 `mistralrs-core` 한 덩어리에서 rustc OOM |
| 원인 | 프로세스당 데이터 메모리 상한 `RLIMIT_DATA = 2GiB`(하드리밋, 올릴 수 없음), 전체 RAM 4GB. `debuginfo=0`·`-j1`·`CodegenUnits` 기본값에서도, 타입검사만 하는 `cargo check` 도 같은 지점에서 OOM |
| C/C++ 의존 | `aws-lc-sys`(AWS-LC, C) · `esaxx-rs`(C++) · `ring`(C/asm). 순수 Rust 규칙에 걸림 |

## 다른 머신에서 빌드하기

가장 쉬운 길은 GitHub Actions 입니다 — `docs/build-apk.yml` 이 ubuntu-latest(16GB)에서
이 스크립트를 돌려 `libdiagramvlm.so` 를 만들고, 같은 APK 에 넣어 Release 에 올립니다
(vlm 단계가 실패해도 APK 는 나옵니다 — 그러면 1단계만 동작).
직접 빌드하려면:

```sh
# 메모리 8GB 이상, cmake·make·NDK r27·Rust 1.95+
cd vlm && sh build-android.sh
# → app/src/main/jniLibs/arm64-v8a/libdiagramvlm.so
```

그 다음 APK 를 다시 빌드하면 앱이 `System.loadLibrary("diagramvlm")` 로 런타임을 찾아
**모델 화면의 "4B 온디바이스 런타임: 있음"** 으로 바뀌고, 내려받은 모델로 사진을 판독합니다.

## 앱과의 계약

```
NativeVlm.load(dir)        → 0 성공    (dir 안의 Qwen3.5-4B-Q4_K_M.gguf + mmproj-F16.gguf)
                             -1 실패   (오류 문서는 NativeVlm.lastError())
                             -2 tokio 런타임을 만들지 못함
                             -3 다른 스레드가 이미 올리는 중
                             -4 panic  (catch_unwind 가 잡음 — 앱은 죽지 않는다)
                             -5 8MB 스레드를 만들지 못함
NativeVlm.initContext(ctx) → 0 성공 / -1 실패 (v2.1.3 — 안드로이드 TLS 초기화, 멱등)
NativeVlm.ask(rgba,w,h,p)  → 모델 답(UTF-8, JSON) | {"error":…}
NativeVlm.state()          → {"loaded":1,"loading":0,"model":"Qwen3.5-4B","quant":"Q4_K_M","maxEdge":768,"maxContext":2048,"stackMb":8,"device":"cpu"}
```

### 안드로이드 TLS (v2.1.3)

`4B로 읽기` 가 이 문장으로 멈추던 문제를 고쳤다:

```
Expect rustls-platform-verifier to be initialized (rustls-platform-verifier-0.7.1/src/android.rs:90)
```

원인: 4B 를 올리면 mistral.rs 가 **GGUF 머리말로 원본 모델을 찾아** Hugging Face 에
`config.json`·`tokenizer.json` 같은 곁파일을 물어본다(비전 GGUF 는 이 길을 꼭 지난다).
그 HTTP 는 hf-hub → reqwest 0.13 이고, reqwest 0.13 은 인증서 검증을
`rustls-platform-verifier` 에 맡긴다. 그 크레이트는 안드로이드에서 **JVM·Context 를
먼저 받아 두지 않으면** 검증하는 순간 panic 한다.

고친 방법:

| 자리 | 무엇을 |
|---|---|
| `vlm/src/lib.rs` | `dgv_init_android(env, context)` → `rustls_platform_verifier::android::init_with_env(&mut Env, JObject)` (0.7.1 의 실제 API. `init_hosted` 는 0.7.1 에 없다). `Once`/원자값으로 멱등, `catch_unwind` 로 panic 차단 |
| `vlm/jni_shim.c` | `Java_com_hsh_diagrambrain_NativeVlm_initContext` |
| `Native.kt` | `NativeVlm.initContext(context)` + 감싼 `prepareTls(context)` |
| `Engine.kt` | `AppState.init()` 에서 한 번, `load()` 직전에 또 한 번(멱등) |
| `app/build.gradle.kts` · `settings.gradle.kts` | Kotlin 짝 AAR `org.rustls:rustls-platform-verifier:0.2.0` (rustls 의 GitHub maven-archive) |
| `app/proguard-rules.pro` | R8 이 JNI 로만 불리는 검증기 클래스를 지우지 않게 keep |
| `vlm/Cargo.toml` | `rustls-platform-verifier = "0.7.1"`, `jni = "0.22"` |

### 단계 추적 로그 (v2.1.2)

`load()` 는 단계마다 `$dir/vlm_last_trace.log` 에 한 줄씩 적고 **flush·sync** 합니다.
안드로이드 `lmkd` 가 메모리 때문에 프로세스를 SIGKILL 하면 아무 예외도 남지 않으므로,
이 파일만이 "어디까지 갔는지" 를 알려 줍니다. 앱(`VlmTraceLog`)은 다음 실행에서 이 파일의
마지막 줄이 `end:` 인지 보고, 아니면 모델 창에 끊긴 단계를 보여 줍니다.

```
--- 21:30:00Z (epoch 1797000000) load start (runtime v2.1.2 · maxEdge 768 · maxContext 2048) ---
mem at start: MemAvailable:    3212345 kB
step 0: begin
step 1: prepare_env
step 2: tokio_rt
step 3: builder_start (Qwen3.5-4B-Q4_K_M.gguf · mmproj-F16.gguf · maxEdge 768 · maxContext 2048 · cpu)
step 4: build_ok
end: ok
```

panic 이 나면 `panic: <문장> (파일:줄)` 이 끼어들고, 잡은 뒤 `end: error -4 · …` 로 끝납니다.

`ask` 의 답은 그대로 `NativeBrain.analyzeVision(...)` 에 들어가 1단계가 따라간 선 위에
부품 이름·흐름 방향으로 앉습니다(`rust/engine/src/vision.rs`). 판독 지시문은
`NativeBrain.visionPrompt(w,h)` 가 만듭니다. 런타임이 없어도 앱은 1단계만으로 그대로 동작합니다.
