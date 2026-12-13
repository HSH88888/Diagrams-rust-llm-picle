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
NativeVlm.load(dir)        → 0 성공   (dir 안의 Qwen3.5-4B-Q4_K_M.gguf + mmproj-F16.gguf)
NativeVlm.ask(rgba,w,h,p)  → 모델 답(UTF-8, JSON) | {"error":…}
NativeVlm.state()          → {"loaded":1,"model":"Qwen3.5-4B","quant":"Q4_K_M","maxEdge":1280,"device":"cpu"}
```

`ask` 의 답은 그대로 `NativeBrain.analyzeVision(...)` 에 들어가 1단계가 따라간 선 위에
부품 이름·흐름 방향으로 앉습니다(`rust/engine/src/vision.rs`). 판독 지시문은
`NativeBrain.visionPrompt(w,h)` 가 만듭니다. 런타임이 없어도 앱은 1단계만으로 그대로 동작합니다.
