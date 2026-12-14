# 🧠 Rust LLM Diagram Brain 2.1.4

**순수 Rust(std만, 외부 크레이트 0개)로 읽는 계통도 뇌** — 사진을 넣으면 선을 눅여(누끼)
상자·기호·**배관 폴리라인**을 뽑고, **진짜 Transformer Encoder**(학습된 25,785개 가중치)가
부품 종류·흐름 방향·매체를 판단해 **계통 색으로 흐르는 애니메이션**을 그립니다.
2.0.0 은 여기에 **2단계(비전 판독)** 를 더했습니다 — 판독 JSON 이 오면 실제 이름(DS·CB·L1·펌프…)과
흐름 방향을 **1단계가 따라간 선 위에** 앉히고, 확인되지 않은 과검출 상자는 숨깁니다.
2.0.2 는 판독에 **한국어 회로 해석**(`summary`)을 붙였습니다.

**2.1.0 은 화면을 도면에 내줍니다** — "화면 99% 도면 + 초미니 서랍형".
탭(분석·편집 / 자동 재작도)과 `영역`·`+ 노드`·설명 줄을 모두 걷어 냈습니다.
도면이 화면을 가득 채우고, 위에는 반투명 `사진` `카메라` `AI 모델` `⛶` 만 떠 있으며,
아래에는 **24dp 손잡이(▲ 회로 해석)** 하나뿐입니다. 손잡이를 누르거나 끌어 올리면
서랍이 열려 **4B 회로 해석 · 보기(원본/누끼/AI 흐름) · 재생·속도 · 계통 · 한 줄 요약**을 보여 줍니다.
도면을 누르면 펄스가 멈추고/다시 흐르고, 두 손가락으로 확대·이동합니다.
사람이 이름·종류·방향을 고치면 그 자리에서 뇌가 배워(`brain_learn.txt`) 다시 순위를 바꿉니다.

**2.1.2 는 `4B로 읽기` 를 눌렀을 때 앱이 문장 하나 없이 튕기던 문제를 잡습니다** —
`panic = "unwind"` + `catch_unwind`(panic → 코드 -4 + 문장), 8MB 스택, 단계별 추적 로그,
문맥 8K→2K · 사진 긴 변 1280→768 로 메모리를 줄였습니다.

**2.1.3 은 그 다음 문턱을 넘습니다** — `Expect rustls-platform-verifier to be initialized`
로 멈추던 자리입니다. 4B 를 올리면 mistral.rs 가 GGUF 머리말로 원본 모델을 찾아 Hugging Face 에
곁파일(`config.json`·`tokenizer.json`)을 물어보고, 그 HTTPS 의 인증서 검증은
`rustls-platform-verifier` 가 하는데 — 안드로이드에서는 **JVM·Context 를 먼저 넘겨 주지 않으면**
검증하는 순간 panic 합니다. 이제 앱이 뜰 때·모델을 올리기 직전에 Context 를 넘겨 둡니다
(`NativeVlm.initContext` → `dgv_init_android` → `init_with_env`). 짝이 되는 Kotlin AAR
(`org.rustls:rustls-platform-verifier:0.2.0`)도 넣었고, R8 이 그 클래스를 지우지 않게 keep 규칙을 두었습니다.

**2.1.4 는 `4B로 읽기` 가 `RING_CONFIG must be set: NotPresent` 로 멈추던 문제를 잡습니다** —
`vlm/Cargo.toml` 의 mistralrs 기능에 `"ring"` 이 켜져 있었는데, mistral.rs 에서 그것은 TLS 가 아니라
**여러 기기로 나눠 돌리는 ring-allreduce** 입니다(`mistralrs` `ring` → `mistralrs-core/ring` →
`mistralrs-quant/ring`). 그 빌드는 모델을 올릴 때마다 `RingConfig::load()`
(`mistralrs-quant/src/distributed/mod.rs:32`)를 지나면서 `RING_CONFIG` 환경변수를 요구하고,
폰에는 그런 것이 없으니 그대로 panic 했습니다. 폰은 한 대로 도는 CPU 추론이라 그 기능이 필요 없어
**`"ring"` 만 뺐습니다** — TLS 는 그대로 rustls + aws-lc-rs 가 맡으므로 2.1.3 의 안드로이드 인증서
검증 수정은 그대로 삽니다.

```
사진 ─ 확대(작은 도면 2~3배) ─ 누끼 ─ 그래프(상자·기호·배관 웨이포인트)
     ─ Transformer 뇌(종류·방향·매체) ─ 계통(루프) ─ 재작도 + 흐르는 펄스
```

## 받기

- **APK**: `Diagrams-Brain-2.1.4-signed.apk` (versionCode 12 · arm64-v8a · 59.5MB · 서명됨 · v2+v3) — 채팅으로 받아 폰에 설치
  (GitHub Actions 빌드 `v2.1.4-build7` 도 같은 키로 서명되어 있습니다)
  (GitHub Actions 가 Releases 에 올리는 APK 는 서명키 비밀값이 없으면 **서명 없이** 나와 폰에 설치되지 않습니다 — 로컬 서명본을 쓰세요)
- **자동 빌드**: `.github/workflows/build-apk.yml` — GitHub Actions 에서 엔진 시험 + arm64 `.so` +
vlm(4B 런타임) + 서명 APK 를 만들어 Release 에 올립니다 (vlm 단계가 실패해도 APK 는 나옵니다).
- **미리보기 (v2.1.2)**: `diagrams-v212-model-crash.png` — 지난 4B 로드가 도중에 끊겼을 때
  모델 창이 보여 주는 단계 기록(「step 3: builder_start」에서 멈춤 + 마지막 6줄)
- **미리보기 (v2.1.0)**: `diagrams-preview-v210.png` (99% 도면 — 손잡이만), `diagrams-preview-v210-drawer.png`
  (서랍을 열어 4B 회로 해석), `diagrams-preview-v210-landscape.png` (가로), `diagrams-preview-v210-error.png`
  (모델을 올리지 못했을 때 진짜 오류 문장)
- **미리보기 (v2.0.1 모델 창)**: `diagrams-v201-model-running.png` (받는 중 — 전체·파일 막대와 MB/s),
  `diagrams-v201-model-failed.png` (실패 문구가 창 안에 남는다), `diagrams-v201-model-done.png` (완료)
- **미리보기 (v2.0.0)**: `diagrams-v200-landscape.png` (가로 1:2), `diagrams-v200-vision.png`
  (2단계 판독이 따라간 선 위에 앉은 화면), `diagrams-v200-model.png` (모델 창), `diagrams-v200-samples.png` (샘플 창)
- v1.1.2 미리보기: `diagrams-v112-preview-lines.png`, `diagrams-v112-elec-screen.png`, 실제 도면 3장
  `diagrams-v112-elec-test.png` · `diagrams-v112-hvac-test.png` · `diagrams-v112-ash-test.png`

## 2.1.4 — `RING_CONFIG must be set: NotPresent`

증상: 2.1.3 은 TLS 인증서 검증을 통과했지만, 모델을 올리는 첫 단계에서 멈췄습니다.
`모델 오류: 네이티브 패닉: RING_CONFIG must be set: NotPresent
(/home/runner/.cargo/git/checkouts/mistral.rs-…/mistralrs-quant/src/distributed/mod.rs:32) · step 3: builder_start`

원인(크레이트 소스로 확인):

- `mistralrs` 의 `ring` 기능은 TLS 선택지가 아니라 **분산(ring-allreduce) 백엔드** 입니다 —
  `mistralrs/Cargo.toml:305` `ring = ["mistralrs-core/ring"]` → `mistralrs-core/Cargo.toml:154`
  `ring = ["mistralrs-quant/ring"]` → `mistralrs-quant/Cargo.toml:69` `ring = []` (표식 기능).
- 그 기능이 켜지면 `mistralrs-core/src/distributed.rs` 의 `else if cfg!(feature = "ring")` 가지가
  모델을 올릴 때 `RingConfig::load()` 를 부르고, 그 함수는 첫 줄에서
  `std::env::var("RING_CONFIG").expect("RING_CONFIG must be set")` — 폰에는 그 변수가 없어 panic.
  (`get_global_tp_size_from_devices()` 도 ring 이 켜지면 같은 값을 요구합니다.)
- 폰은 한 기기 CPU 추론이라 분산 백엔드가 필요 없습니다.

고친 것:

| 자리 | 무엇을 |
|---|---|
| `vlm/Cargo.toml` | mistralrs 의 `features = ["ring"]` 제거(`default-features = false` 만 남김) · 크레이트 버전 2.1.4 |
| `vlm/src/lib.rs` | `dgv_version()` 20104, 추적 로그 머리말 `runtime v2.1.4` |
| `vlm/build-android.sh` | 빌드 뒤 .so 안에 `runtime v2.1.4` 가 있는지 확인(없으면 실패) — 옛 소스가 섞이지 않게 |
| `app/build.gradle.kts` | `versionCode = 12`, `versionName = "2.1.4"` |

**확인한 것**: `cargo tree -e features` 로 `mistralrs-quant` 에 `ring` 기능이 붙지 않은 것을 확인했고
(`distributed` 의 ring 가지가 컴파일에서 빠짐), `rust/engine` 시험 43건과 Gradle 단위 시험 전부 통과.
TLS 는 여전히 rustls + aws-lc-rs 이므로 2.1.3 의 `initContext` 경로는 손대지 않았습니다.
참고: `.so` 안에는 `RING_CONFIG must be set` 문자열이 남을 수 있습니다 —
`mistralrs-quant/src/distributed` 모듈은 기능과 상관없이 컴파일되는 모듈이라 문자열 자체는 있지만,
그것을 부르는 경로(`cfg!(feature = "ring")`)가 꺼졌습니다.

## 2.1.3 — `Expect rustls-platform-verifier to be initialized`

증상: `4B로 읽기` 를 누르면 앱은 안 튕기지만(2.1.2 의 catch_unwind),
`모델 오류: 네이티브 패닉: Expect rustls-platform-verifier to be initialized
(rustls-platform-verifier-0.7.1/src/android.rs:90) · step 3` 으로 멈춥니다.

원인(크레이트 소스로 확인):

- `hf-hub` 의 `rustls-tls` → `reqwest/rustls` → reqwest **0.13.5** 는 인증서 검증기를
  `rustls-platform-verifier` 로 만듭니다(`Client` 를 만들 때). 안드로이드에서는 그 검증기가
  **JVM·Context 를 먼저 받아 둬야** 하고, 아니면 검증하는 순간 `global()` 의
  `.expect(...)` (android.rs:90) 에서 panic 합니다.
- 그 검증을 실제로 부르는 곳은 `GGUFLoader::infer_multimodal_asset_paths` 입니다 —
  비전 GGUF(`mmproj` 있음) 는 `config.json`/`preprocessor_config.json`/`processor_config.json`/
  `tokenizer.json` 이 모델 폴더에 없으면 **GGUF 머리말로 원본 모델을 찾아 HF 에 물어봅니다**
  (`list_repo_files`). `qwen35` 는 `Synthesized` 가 아니라 `Resolve` 라 `config_missing = true`
  → 이 요청이 실패하면 로드를 포기합니다. 그래서 "네트워크를 끄는" 우회는 안 됩니다.
- 0.7.1 의 입구는 `init_with_env(&mut Env, JObject)` 입니다(`init_hosted` 는 0.7.1 에 없습니다).
  `jni` 0.22.4 를 쓰고, `JObject::from_raw` 가 `&Env` 를 받습니다.

고친 것:

| 자리 | 무엇을 |
|---|---|
| `vlm/src/lib.rs` | `dgv_init_android(env, context)` — `Once`/원자값으로 멱등, `catch_unwind` 로 panic 차단, `dgv_version()` 20103, 추적 로그에 `tls:` 한 줄 |
| `vlm/jni_shim.c` | `Java_com_hsh_diagrambrain_NativeVlm_initContext(JNIEnv*, jclass, jobject)` |
| `Native.kt` | `private external fun initContext(context)` + 감싼 `prepareTls(context)`(옛 .so 면 false) |
| `Engine.kt` | `AppState.init()` 에서 한 번, `runOnDeviceVision()` 의 `load()` 직전에 또 한 번(멱등) |
| `settings.gradle.kts` / `app/build.gradle.kts` | `org.rustls:rustls-platform-verifier:0.2.0` (rustls 의 GitHub maven-archive) |
| `app/proguard-rules.pro` | `-keep, includedescriptorclasses class org.rustls.platformverifier.** { *; }` |
| `vlm/Cargo.toml` | `rustls-platform-verifier = "0.7.1"`, `jni = "0.22"`, `with_token_source(TokenSource::None)` |

모델 창에는 `TLS 인증서 검증: 준비됨` / `준비 안 됨` 한 줄이 뜨고,
`vlm_last_trace.log` 에는 `tls: ok` 처럼 남습니다 — 다음에 또 멈추면 그 두 곳으로 갈라 볼 수 있습니다.

## 2.1.2 — `4B로 읽기` 를 누르면 앱이 튕기던 문제(패닉·스택·메모리)
증상: 2.1.1 에서 `No home directory.` 는 지나갔지만, `4B로 읽기` 를 누르면 **오류 문장도 없이
앱이 그대로 꺼졌습니다**(사용자 확인: "4B 누르니까."). 원인은 셋이 겹쳐 있었습니다.

1. **`panic = "abort"`** — `.so` 가 abort 로 빌드되면 Rust 가 panic 하는 순간 프로세스를 끝냅니다.
   Kotlin 은 `lastError()` 를 읽을 기회조차 없습니다. → `panic = "unwind"` 로 바꾸고
   `load()`·`ask()` 를 `std::panic::catch_unwind` 로 감싸 **panic → 오류 코드 -4 + 문장**으로 돌려줍니다.
   (`build-android.sh` 는 panic 설정을 덮어쓰지 않으며, 바깥 `RUSTFLAGS` 의 `-C panic=abort` 는 떼어 냅니다.)
2. **스택 1MB** — 안드로이드 기본 스레드 스택에서 mistral.rs 가 깊게 들어가면 스택 넘침(SIGSEGV).
   → 모델 올리기/묻기를 **8MB 스택 전용 스레드**(`run_guarded`)에서 하고, tokio 런타임 워커도
   `.thread_stack_size(8MB)` 로 만듭니다. (JNI 로 부른 Kotlin 스레드의 스택은 1MB 라, 그 위에서 돌리면 안 됩니다.)
3. **메모리** — 3.4GB GGUF + 8K 문맥 KV 캐시 + 1280px 비전 토큰이 폰에서 버티지 못하면
   안드로이드 `lmkd` 가 프로세스를 SIGKILL 합니다(이때는 어떤 예외도 남지 않습니다).
   → `MAX_CONTEXT` 8192 → **2048**, `MAX_EDGE` 1280 → **768**, `android:largeHeap="true"`.

여기에 **단계 추적 로그**를 더했습니다 — `load()` 가 `step 0: begin` → `step 1: prepare_env` →
`step 2: tokio_rt` → `step 3: builder_start` → `step 4: build_ok` 를 `$dir/vlm_last_trace.log` 에
**매 단계 flush·sync** 하고, panic hook 이 `panic: … (파일:줄)` 을 같은 파일과 `LAST_ERROR` 에 남깁니다.
앱(`VlmTraceLog`/`VlmTrace`)은 다음 실행에서 이 파일을 읽어 — 마지막 줄이 `end:` 가 아니면 —
모델 창에 **"지난번 4B 로드가 「step 3: builder_start」에서 멈췄습니다 — 앱이 강제 종료되었습니다"**
와 마지막 6줄을 보여 줍니다. 이 기록은 읽기만 하므로 파일이 깨져 있어도 앱은 그대로 뜹니다.

시험: Rust 26+17 통과, Robolectric 62(VlmTraceTest 6건 추가 — 끊긴 실행·정상·오류·panic·파일 없음·머리말만) 통과.

## 2.1.0 — 화면 99% 도면 + 초미니 서랍, 그리고 "코드 -1" 대신 진짜 오류

1. **자동 재작도 탭을 없앴습니다** — 사용자 요구: "자동재작도 필요하지 않고 내가 올려준 사진에서 표현해 주는게 좋음."
   `TabRow`·`RedrawTab`·`RedrawCanvas`·재작도 PNG/SVG 내보내기를 모두 걷어 냈습니다(엔진의 `redraw` 자체는 남겨 둠 —
   JSON 계약·시험에 쓰이고, 분석 때 재작도 비트맵을 만들지 않아 분석이 더 빨라졌습니다).
2. **개발자용 잔떼를 걷어 냈습니다** — `영역 (자동/전기/배관/로직)`, `+ 노드`, 보기 줄, 요약 줄, 상태 줄.
   (`domainHint` 는 샘플을 읽을 때만 내부적으로 씁니다.)
3. **화면 99% 도면** — `AnalyzeCanvas` 가 화면 전체를 덮습니다. 위에는 반투명 알약 셋(`사진` `카메라` `AI 모델`)
   과 `⛶` 만 떠 있고, 나머지는 모두 도면입니다. 기본 보기는 **AI 흐름(2)** — 사진을 넣으면 바로 선과 펄스가 보입니다.
4. **초미니 서랍** — 아래 24dp 손잡이(`▲ 회로 해석`). 누르거나 위로 끌면 열리고, 아래로 끌면 돌아갑니다.
   서랍 안에 4B 회로 해석 / 보기(원본·누끼·AI 흐름) / 일시정지·1x·2x / 계통 칩 / 한 줄 요약이 모두 들어갑니다.
5. **탭 조작** — 도면 빈 곳을 누르면 펄스가 멈추고/다시 흐릅니다. 선을 누르면 방향이 뒤집히고,
   부품을 누르면 이름·종류를 고치는 시트가 열립니다. 두 손가락 확대·이동, 두 번 탭 1:1 은 그대로.
6. **4B 오류를 그대로 보여 줍니다** — `vlm/src/lib.rs` 의 `load()` 가 실패를 `-1` 로만 돌려주던 것을 고쳐
   anyhow 오류 전체를 `LAST_ERROR` 에 남기고 `dgv_last_error()` → `NativeVlm.lastError()` 로 꺼냅니다.
   화면에는 `모델 오류: <진짜 오류>` 가 뜨고(예전엔 `코드 -1`), 런타임이 이 함수를 아직 안 가진 빌드여도
   앱이 죽지 않게 Kotlin 쪽에서 감쌌습니다.
7. **문맥 상한 8K** — `GgufModelBuilder::with_max_num_seqs(1)` 은 그대로 두고 `with_max_model_len(8192)` 를 더했습니다.
   Qwen3.5-4B 의 native 문맥은 수십만 토큰이라 CPU 폰에서 KV 캐시로만 수 GB 를 잡을 수 있습니다.
   (mistral.rs `3de766de` 의 `mistralrs/src/gguf.rs` 에 있는 메서드임을 원본에서 확인함.)
8. **서명 v3 까지** — `enableV3Signing = true` (v2 + v3).

## 2.1.1 — 폰에서 4B가 `No home directory.` 로 죽던 문제, 샘플 계통도 제거

1. **원인** — 안드로이드 프로세스에는 `HOME` 이 없습니다. mistral.rs 는 모델을 올리기 전에 HF 토큰을
   찾으면서(`mistralrs-core/src/utils/tokens.rs` → `pipeline/hf.rs`) `HF_TOKEN_PATH` → `HF_HOME` →
   `XDG_CACHE_HOME/huggingface` → `~/.cache/huggingface` 순으로 홈을 찾고, 폰에는 셋 다 없어
   `TokenRetrievalError::HomeDirectoryMissing`("No home directory.")로 멈췄습니다.
2. **고칩** — 앱이 뜰 때(`AppState.init()`)와 `4B로 읽기` 직전에 `ModelEnv.prepare(modelDir)` 가
   `android.system.Os.setenv` 로 `HOME`·`HF_HOME`·`XDG_CACHE_HOME`·`XDG_DATA_HOME`·`XDG_CONFIG_HOME`·`TMPDIR`
   을 모델 폴더 아래로 넣고 그 폴더들(`.hf .cache .local/share .config .tmp`)을 만듭니다. `Os.setenv` 는
   프로세스의 C `environ` 을 바꾸므로 `.so` 를 다시 빌드하지 않아도 Rust 런타임이 곧바로 봅니다.
   `vlm/src/lib.rs` 의 `load()` 맨 앞에도 같은 일을 하는 `prepare_env()` 를 두어, 다른 경로로 `.so` 를
   부를 때(시험·CLI)도 같게 동작합니다.
3. **샘플 계통도 제거** — 서랍의 `샘플 계통도` 글자 버튼과 `SampleDialog`/`SamplePanel` 창을 지웠습니다.
   (첫 화면에 도면 한 장을 자동으로 띄우는 것은 그대로 — 사진을 넣으면 대체됩니다.)
4. **시험** — Rust 26+17 통과, Robolectric 54+2(`ModelEnvTest`: 캐시 폴더 생성·prepare 성공) 통과.

## 2.0.2 — 2단계 판독에 한국어 회로 해석 + 자동 빌드 워크플로

1. **`summary` 를 지시문에 넣었습니다** — `dg_vision_prompt` 가 이제 `"summary"` 를 함께 요구합니다:
   "이 회로/계통도가 무엇인지와 전체 흐름을 **한국어 2~3문장**으로 쉽게 설명". 부품 이름을 죽 나열하지 말고
   무엇을 하는 설비이고 전력·물·공기·신호가 어디서 어디로 흐르는지 쓰라고 규칙 6)에 못박았습니다.
2. **엔진이 `summary` 를 읽어 JSON 에 싣습니다** — `vision::parse` 가 `"summary"`(없으면 `"explanation"`)를 꺼내
   `dg_analyze_vision` 의 `"vision"` 블록에 `"summary":"…"` 로 넣습니다. 부품·흐름 없이 해석만 온 답도 받습니다.
3. **앱 화면에 「4B 회로 해석」 카드** — `VisionInfo.summary` 를 도면 **바로 아래**(세로 화면)와
   **왼쪽 패널**(가로 1:2 화면)에 두세 문장 카드로 보여 줍니다(접기/펼치기, 모델 이름 표시).
   해석이 비어 있으면 카드는 뜨지 않습니다.
4. **가로 패널에서 판독 줄이 찌그러지던 문제를 고쳤습니다** — 좁은 폭에서 제목이 다른 칸을 밀어내
   "이름 교정 5" 가 한 글자씩 세로로 쌓였습니다. 제목이 폭을 나눠 갖고(weight), 두 줄까지 말줄임으로 줄입니다.
5. **`docs/build-apk.yml`** — ubuntu-latest(16GB)에서 ① 엔진 시험 + arm64 `.so` ② vlm(4B 런타임)
   ③ 서명 release APK ④ Actions artifact + Release 업로드. vlm 단계는 실패해도 APK 는 나옵니다.
   `rust/build.sh`·`vlm/build-android.sh` 도 런처 환경(`$HOME`, `JAVA_HOME`, `CARGO_TARGET_DIR`)에서 돌게 고쳤습니다
   — 예전 스크립트는 `/workspace/…` 경로와 `$ROOT/target`(vlm 은 `vlm/target` 에 생김)을 전제로 했습니다.

## 2.0.1 — 모델 내려받기 수리(리다이렉트·진행률·오류 표시)

2.0.0 에서 「내려받기」를 눌러도 아무 일도 일어나지 않던 문제를 고쳤습니다.

1. **인터넷 권한이 없었습니다** — `AndroidManifest.xml` 에 `android.permission.INTERNET` 이 없어
   소켓이 `EACCES` 로 즉시 막혔습니다(한 바이트도 받지 못함). 권한을 넣고, 이 경우의 오류는
   "인터넷을 쓸 수 없습니다" 로 바로 알립니다.
2. **302 리다이렉트를 직접 따라갑니다** — `huggingface.co` 는 실제 파일을 `us.aws.cdn.hf.co` 로
   넘깁니다(호스트가 바뀜). `HttpFetch` 가 301/302/303/307/308 을 최대 8번 직접 따라가고,
   **한 칸 넘어갈 때마다 `Range` 를 새 주소에 다시 붙입니다**. `Accept-Encoding: identity` 로
   압축을 꺼 진행률과 Content-Length 를 맞춥니다. 200(이어받기 거부)·206(부분)·416(위치 거절)을 구분.
3. **끊겨도 4번까지 다시 잇습니다** — 디스크에 받은 데서 이어서. 서버가 이어받기를 거부하면 처음부터.
4. **창 안에서 진행률이 움직입니다** — 전체(두 파일 합) 막대 + 파일별 막대가 실제 바이트·MB/s 로
   갱신됩니다(`~400ms`). 버튼은 누르는 즉시 「취소」로 바뀝니다.
5. **오류·완료 문구가 사라지지 않습니다** — 예전에는 `running` 일 때만 보여서 "받기 실패: …" 가
   창에서 지워졌습니다. 이제 실패(빨강)·진행(파랑)·완료(초록)·취소(회색)로 남고, 버튼도 「다시 시도」가 됩니다.
6. 시험 — `ModelDownloadRedirectTest` 가 작은 HTTP 서버로 **302 → 다른 호스트 307 → 206 이어받기** 사슬과
   Range 재전송을 실제로 확인하고, `DG_NET_TEST=1` 이면 진짜 허깅페이스(`huggingface.co → us.aws.cdn.hf.co`, 206)까지 확인합니다.

## 2.0.0 — 2단계 하이브리드(선 먼저 → 비전 판독) + UI 수정 3건

v1.1.2 의 선 추적은 그대로 두고, 그 **위에** 실제 부품 이름과 흐름 방향을 앉히는 2단계를 열었습니다.

1. **1단계(빠름, ~1초)** — `lines.rs` 가 종이의 모든 획을 따라가 95~99% 일치로 남깁니다(그대로).
2. **2단계(비전 판독)** — 판독 JSON(모델이 읽은 부품 이름·bbox·흐름)을 받으면,
   - 상자와 겹치는 부품은 **이름·종류를 덮어쓰고**(모델이 이김), 확신도를 올립니다.
   - 상자가 없던 부품은 점선 상자 + 이름표로 남깁니다.
   - 흐름은 그 두 부품을 잇는 **따라간 선**을 찾아 방향 화살표로 그립니다(매체 색).
   - 판독이 켜져 있는 동안 **모델이 확인하지 않은 과검출 상자는 숨깁니다**(화면이 낙서처럼 보이지 않게).
   - 판독이 깨져 있으면 조용히 1단계 결과 그대로 돌아갑니다.
   - 새 코드: `rust/engine/src/json.rs`(std 만의 JSON), `vision.rs`(지시문·답 파싱·매핑), `ffi.rs` 의 `dg_analyze_vision`,
     앱의 `Vision.kt`(판독 결과·모델 계획·다운로더).
3. **모델 내려받기** — Hugging Face 공개 주소에서 Qwen3.5-4B 4bit 를 **로그인 없이** 받습니다.
   진행률·**이어받기(Range)**·취소·**크기 + SHA-256 + GGUF 머리 검증**까지. 계획·상태·검증은 Rust(`model_dl.rs`),
   바이트 전송만 앱이 합니다. 받는 곳: `unsloth/Qwen3.5-4B-GGUF @ e87f1764`
   (`Qwen3.5-4B-Q4_K_M.gguf` 2,740,937,888 B + `mmproj-F16.gguf` 672,423,616 B).
4. **UI 수정 3건**
   - **전체화면 겹침**: 계통 칩 줄 폭을 78% 로 묶고 안내 문구를 아래 오른쪽으로 옮겨 서로 덮지 않습니다.
     노드 이름표도 **겹치지 않는 자리(위→아래→오른쪽→왼쪽)** 를 골라 놓습니다.
   - **가로 화면 1:2**: 왼쪽 1/3 에 제목·탭·조작·요약, 오른쪽 2/3 에 도면이 **세로 끝까지**.
     도면이 0 높이로 찌그러지지 않습니다(`LayoutMath.landscapeSplit`).
   - **샘플 정리**: 상단 메뉴의 샘플 4종을 `샘플` 창 하나로 모았습니다(설명 포함).

### 4B 런타임은 이 빌드에 없습니다 (정직하게)

`mistral.rs`(Qwen3.5-4B 비전, GGUF + mmproj)를 `aarch64-linux-android` 로 빌드하는 것을 실제로 시도했고,
**이 작업 환경에서는 컴파일이 불가능**했습니다: 프로세스당 데이터 메모리 상한 `RLIMIT_DATA = 2GiB`(하드리밋),
전체 RAM 4GB. 의존 크레이트 700여 개는 전부 컴파일되지만 `mistralrs-core` 한 덩어리에서 rustc 가 OOM 이고,
타입검사만 하는 `cargo check` 도 같은 지점에서 죽습니다. 게다가 mistral.rs 는 `aws-lc-sys`(C) · `esaxx-rs`(C++) ·
`ring`(C/asm) 을 끌고 와 "순수 Rust" 규칙에도 걸립니다.

그래서 APK 에는 런타임을 넣지 않았고, 앱은 **모델 창에서 그 사실을 먼저 알립니다**
("4B 온디바이스 런타임: 이 빌드에는 미포함"). 대신:
- 모델 파일은 지금도 내려받아 **검증해 둘 수 있고**(런타임이 붙으면 그대로 씀),
- 판독 JSON 을 창에 **붙여넣어 앉힐 수 있고**(같은 판독을 다른 기기·다른 도구에서 만들어도 됨),
- 준비물은 저장소에 다 있습니다: `vlm/` (mistral.rs 크레이트·JNI 다리·`build-android.sh`·계약 문서).
  메모리 8GB 이상 머신에서 `cd vlm && sh build-android.sh` → `app/src/main/jniLibs/arm64-v8a/libdiagramvlm.so`
  가 생기면 앱이 자동으로 런타임을 켭니다(`System.loadLibrary("diagramvlm")`).

## 1.1.2 — 선을 먼저 따라가고, 스스로 겹쳐 보며 95~99%까지

v1.1.1 은 **검출한 부품 상자를 잇는 선만** 남겨서, 종이에 그어진 대부분의 선(모선 L1/L2/L3,
변압기 리드, PT·CT, 접지, 개방된 전선, 대각 스위치)이 사라졌습니다. 1.1.2 는 순서를 뒤집습니다.

1. **선 먼저(line-first)** — 부품 상자와 무관하게, 글자(부품 이름·설명)만 빼고 **종이의 모든 획**을
   1px 골격으로 줄여 교차점·꺾임에서 나눈 폴리라인으로 따라갑니다(RDP). 획 두께도 선마다 재서
   같은 굵기로 다시 그립니다(굵은 모선은 굵게).
2. **자가검증 겹침 루프** — 따라간 선을 원본 위에 다시 그려(래스터화) **선 재현율·정밀도·일치율**을
   잽니다. 일치율이 99% 아래면 **빠진 잉크(residual)** 만 골라, 최소 길이를 낮추고 2~5px 끊김을
   메우며(팽창→세척) 다시 따라가 붙입니다. **최대 4차**까지, 새 선만 잇고(같은 선을 여러 차수에
   걸쳐 이으면 허공을 가로지릅니다) 잉크 위에 앉지 않은 선은 버립니다.
3. **화면** — `AI 흐름` 탭이 원본 위에 따라간 선 전체를 청록으로 입히고, 요약줄에
   **`선 일치 98.2% (4차 검증)`** 을 띄웁니다. 선을 **탭하면 그 선의 흐름 방향이 뒤집히고**
   (◀/▶) 고른 선은 주황으로 굵게 + 방향 화살표가 붙습니다.

**실제 도면 3장 결과** (`cargo` 엔진, 원본 해상도):

| 도면 | 선 | 선 일치 | 재현율 | 정밀도 | 차수 | 차수별 재현율 |
|---|---|---|---|---|---|---|
| 전기 수배전(사용자 사진) | 1,456 | **98.3%** | 98.6% | 98.0% | 4 | 97.4 → 98.0 → 98.4 → 98.6 |
| 회처리설비 계통도 | 1,949 | **97.0%** | 97.4% | 96.6% | 4 | 90.8 → 91.9 → 96.3 → 97.4 |
| 공조설비전체 흐름도 | 899 | **96.9%** | 98.4% | 95.3% | 4 | 96.4 → 96.8 → 97.9 → 98.4 |

## 1.1.1 — 확대가 안 되던 문제와 ⛶ 가로 전체화면

- **경계 자르기**: 도면 캔버스에 `clipToBounds()` — 아무리 확대·이동해도 옆 버튼·탭을 덮지 않습니다.
- **제대로 된 줌/팬**(`ZoomMath`): 두 손가락 중심점을 붙든 채 확대, 이동은 그림 둘레에서 멈춤,
  1배 이하로 줄이면 **정확히 1배·가운데**로 스냅. **두 번 탭** 1:1 ↔ 2.2x, 구석의 **－ / 1:1 / ＋** 단추.
- **접히는 상단 메뉴**: 사진 선택·보기(원본/누끼/AI 흐름)만 한 줄로 남기고 샘플·영역은 `▾ 메뉴`로 접어
  세로 화면에서도 도면 자리를 크게 넓혔습니다. 재작도 탭의 리포트도 `▾ 펼치기`로 접힙니다.
- **⛶ 가로 전체화면 뷰어**: 두 캔버스 구석의 `크게 보기` 단추 → 화면 100%가 도면,
  가로(센서) 방향 요청 + 시스템 막대 숨김, 닫기·뒤로가기에서 원래 방향으로 복귀.
  안에서는 반투명 막대만: 왼쪽 아래 `재생/일시정지 · 0.5x/1x/2x · 계통 칩`, 왼쪽 위 `－/1:1/＋`, 오른쪽 위 `✕ 닫기`.

## 앱

**탭 1 — 분석 · 편집**
- 사진 선택(갤러리) · 카메라 · **샘플 계통도 4종**(① 전기 수배전 ② 설비·배관 P&ID ③ 제품·로직 블록도 ④ 공조설비)
  — 샘플·영역은 `▾ 메뉴` 안에 접혀 있습니다
- 보기 전환: `원본` / `누끼` / **`AI 흐름`** (두 손가락 확대·이동, 두 번 탭 1:1, **⛶ 크게 보기**)
- **AI 흐름**: 추출한 배관 폴리라인을 따라 계통 색 펄스가 흐릅니다 — **재생/일시정지**, **속도 0.5x/1x/2x**,
  계통 범례(누르면 그 계통만 밝게)
- 노드를 누르면: 그 부품의 계통을 강조 + **이름** 고치기 · **종류** 바꾸기 · **삭제** · **연결**
- 연결(선)을 누르면: **방향 뒤집기**(학습)
- **원본 위의 선을 탭**하면 그 선의 흐름 방향이 그 자리에서 뒤집힙니다(◀/▶) — 따라간 선 전체가 청록으로 입혀집니다
- 영역 힌트: `자동` / `전기` / `배관` / `로직`

**탭 2 — 자동 재작도**
- Rust 가 계산한 **깨끗한 재작도**(좌→우 레이어 배치, 직교 배선, 화살표, 한글 라벨)
- **재작도 위에서도 흐르는 펄스** (같은 재생/속도 제어)
- **흐름 요약 리포트**: 단계별 부품 · 연결 수 · 화살표로 확인한 방향 · 평균 신뢰도 · 전문가(MoE) 선택
- **PNG 저장**(갤러리 `Pictures/DiagramBrain`), **SVG 내보내기/공유**

## 엔진 (rust/engine, std만)

| 파일 | 하는 일 |
|---|---|
| `scale.rs` | Catmull-Rom 2~3배 확대 (작은 사진의 1px 선 보존) |
| `nn.rs` | **Transformer Encoder** 순전파/역전파 — MHSA 2 head · LayerNorm · GELU FFN · 잔차 · 이웃 문맥 2차 패스 |
| `png.rs` | 순수 Rust PNG 코덱 (inflate + fixed-Huffman deflate, 8/16bit, 팔레트) |
| `cutout.rs` | Sauvola 지역 임계값 · 색 잉크 · 격자/잡점 제거 · 1~2px 끊김 메우기 · 투명 배경 누끼 |
| `graph.rs` | 글자 영역 분리 · 긴 선분 짝으로 상자 · **닫힌 내부(flood fill)** 로 상자/원/탱크 · 색 채움 핵 · 골격 + **방향 Dijkstra** 로 배선·화살표 추적 · **웨이포인트(RDP)** · 획 색 · 글자 뺀 **선 잉크** 마스크 |
| `lines.rs` | **선 먼저 따라가기** — 골격/교차점 분할 폴리라인 · 획 두께(30% 분위) · 끊김 잇기 · 꽉 찬 면(볼록껍질) 채움 · **자가검증 겹침 루프(재현율/정밀도/일치율, 최대 4차 재추적)** |
| `brain.rs` | 44종 부품·12종 매체 분류 · **Transformer 추론** + 모양 사전 + 영역별 구조 규칙 + 사람 교정(Engram) |
| `loops.rs` | 매체별 계통 묶기(Union-Find) · 이름·색·경로 요약 |
| `redraw.rs` | 레이어(SuGIyama식) 배치 · barycentre 정렬 · **계통 색 직교 배선** · display list · SVG · 애니메이션용 흐름 폴리라인 |
| `json.rs` | std 만의 JSON 읽기기 — 모델 답의 ```json 담요·설명 문장 걷어내기, 문자열 안 중괄호 무시, 서로게이트 짝 |
| `vision.rs` | **2단계 판독 계약** — 판독 지시문(사진 크기 포함), 답 파싱(관대하게), 상자 맞춤(중심 포함→IoU), 이름·종류 덮어쓰기, 흐름→따라간 선 방향(그래프 연결→기하), 사진 밖 좌표 버리기 |
| `model_dl.rs` | 모델 계획·이어받기 위치·진행률 · **SHA-256(std)** · GGUF 머리(architecture) 검증 |
| `ffi.rs` + `jni_shim.c` | 얇은 C/JNI 다리 (`dg_analyze`, `dg_cutout`, `dg_redraw_png/svg`, `dg_sample`, `dg_learn`, **`dg_analyze_vision`·`dg_vision_prompt`·`dg_model_plan/state/verify`**) |

**설계 원칙**
- 판단은 전부 폰 안에서. 인터넷 권한 없음. **0 API 토큰** — 학습된 가중치가 .so 안에 들어 있다.
- 좌표·글자 위치는 Rust 가 정하고, 화면·PNG·SVG 는 같은 display list 를 쓴다 → 한글이 어디서나 또렷하다.
- 사람이 고친 것은 `files/brain_learn.txt` 에 `label|cat|edge` 줄로 남고, 같은 모양의 노드 순위에 즉시 반영된다.

## 빌드

```sh
# 엔진 시험
sh rust/build.sh --test

# 2단계(4B) 런타임 — 별도 머신(메모리 8GB+), vlm/README.md
cd vlm && sh build-android.sh

# 폰용 .so (NDK 27, arm64-v8a)
sh rust/build.sh

# APK
./gradlew :app:assembleRelease
# → app/build/outputs/apk/release/app-release.apk
```

**GitHub Actions 로 빌드** — `docs/build-apk.yml` 을 GitHub 웹(`Actions → New workflow`)에 붙여 넣으면
main 에 푸시할 때마다 엔진·vlm·APK 를 만들고 Release 에 올립니다. 서명키는 비밀값 `KEYSTORE_BASE64`
(`base64 -w0 app/diagram-brain.keystore`)로 넣습니다. 없으면 서명 없이 빌드하고 경고만 남깁니다.

서명키(`app/diagram-brain.keystore`)는 저장소에 올리지 않습니다. 키가 없으면 서명 없이 빌드됩니다.

## 시험

- `cargo test` — **43개**: PNG 왕복, 누끼, 상자/연결 추출, 뇌(역할·단계·신뢰), 사람 교정·방향 학습,
  재작도, 샘플 4종, 외부 크레이트 0개, Transformer 가중치 내장·사용, 작은 사진 확대·웨이포인트, 계통 묶음,
  역전파 수치 미분 검사, **JSON 읽기 5개**, **2단계 판독 14개**(답 파싱·종류 사전·정규화 bbox·이름 앉기·흐름→선·
  깨진 답이면 1단계 유지·지시문·**한국어 해석 파싱/대체 키/해석만 온 답/JSON 출력**), **모델 5개**(SHA-256 벡터·GGUF 머리·이어받기 위치·계획)
- `./gradlew :app:testDebugUnitTest` — **51개**(1개는 사진 없을 때 건너뜀 · Robolectric + JVM): JNI 로드·자체시험, display list 렌더, 분석 JSON,
  노드 삭제/추가/연결, SVG 한글, 교정 학습, 줌/팬 계산 7개, 전체화면 방향 요청/복귀,
  **2단계 판독 파싱 5개**(해석 포함·해석 없음/공백·깨진 답), **모델 계획/상태/진행률 + 가로 1:2 분할 5개**,
  화면 14장 (샘플 분석·재작도·가로 전체화면·실제 사진 3장·가로 1:2·2단계 판독·모델 창·**회로 해석 카드 세로/가로**·샘플 창)

## 실제 계통도 10장 벤치마크 (v1.1 · 2026-12-13)

Wikimedia Commons 의 실제 도면(스캔·사진·CAD 출력)으로 누끼→그래프→뇌→재작도를 돌려
**1차 엔진 → 개선 엔진** 을 같은 조건에서 비교했습니다. 자세한 표는 `docs/benchmark.md`.

v1.0 → v1.1 (같은 10장): 노드 재현율 0.93 → **0.91**, 노드 정밀도 0.62 → **0.64**,
연결 재현율 0.47 → **0.53**, 연결 정밀도 0.67 → **0.71**.
v1.1 은 여기에 **작은 사진 확대 · 배관 웨이포인트 · 계통 색 · 흐르는 애니메이션 · Transformer** 를 더했습니다.

## 한계 (솔직하게)

- **엔진 자체의 글자 인식(OCR)은 없습니다.** 1단계는 라벨 "TR-1" 을 읽지 않고 모양·연결·위치·색으로 종류를 추론합니다.
  실제 이름과 한국어 회로 해석은 **2단계 판독**(4B 런타임 또는 붙여넣은 판독 JSON)이 앉힙니다. 채팅으로 받는 APK 에는 4B 런타임이 없고,
  `docs/build-apk.yml` 로 빌드한 APK 에는 들어갈 수 있습니다(`vlm/README.md`).
  그래서 실제 공조 사진에서 냉각탑을 '여과기'로 부르는 식의 오분류가 남습니다(앱에서 고치면 학습됩니다).
- 손으로 그린 단선도처럼 **작은 기호만 늘어선 도면**은 노드가 적게 잡힙니다(`sl_wiring`: 2/8).
- 자세한 Transformer 구조·학습은 `docs/transformer.md`.
- 큰 P&ID 한 장(장비 40여 개 + 계기 50여 개)은 계기까지 노드로 잡아 **과검출**이 생깁니다.
- 표(table)가 섞인 사진은 표 칸을 상자로 봅니다.
- 사진이 2° 이상 기울면 상자 검출이 약해집니다(기울기 보정은 다음 과제).
