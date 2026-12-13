# 🧠 Rust LLM Diagram Brain 1.1.0

**순수 Rust(std만, 외부 크레이트 0개)로 읽는 계통도 뇌** — 사진을 넣으면 선을 눅여(누끼)
상자·기호·**배관 폴리라인**을 뽑고, **진짜 Transformer Encoder**(학습된 25,785개 가중치)가
부품 종류·흐름 방향·매체를 판단해 **계통 색으로 흐르는 애니메이션**과 깨끗한 재작도를 그립니다.
사람이 이름·종류·방향을 고치면 그 자리에서 뇌가 배워(`brain_learn.txt`) 다시 순위를 바꿉니다.

```
사진 ─ 확대(작은 도면 2~3배) ─ 누끼 ─ 그래프(상자·기호·배관 웨이포인트)
     ─ Transformer 뇌(종류·방향·매체) ─ 계통(루프) ─ 재작도 + 흐르는 펄스
```

## 받기

- **APK**: `diagrams-rust-llm-picle-1.1.0.apk` (arm64-v8a, 서명됨, 약 1.8MB) — 채팅으로 받아 폰에 설치
- **미리보기**: `diagrams-v110-preview-analyze.png`, `diagrams-v110-preview-redraw.png`,
  실제 사진 시험 `diagrams-v110-hvac-test.png`, `diagrams-v110-ash-test.png`

## 앱

**탭 1 — 분석 · 편집**
- 사진 선택(갤러리) · 카메라 · **샘플 계통도 4종**(① 전기 수배전 ② 설비·배관 P&ID ③ 제품·로직 블록도 ④ 공조설비)
- 보기 전환: `원본` / `누끼` / **`AI 흐름`** (들여다보기: 두 손가락 확대·이동)
- **AI 흐름**: 추출한 배관 폴리라인을 따라 계통 색 펄스가 흐릅니다 — **재생/일시정지**, **속도 0.5x/1x/2x**,
  계통 범례(누르면 그 계통만 밝게)
- 노드를 누르면: 그 부품의 계통을 강조 + **이름** 고치기 · **종류** 바꾸기 · **삭제** · **연결**
- 연결(선)을 누르면: **방향 뒤집기**(학습)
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
| `graph.rs` | 글자 영역 분리 · 긴 선분 짝으로 상자 · **닫힌 내부(flood fill)** 로 상자/원/탱크 · 색 채움 핵 · 골격 + **방향 Dijkstra** 로 배선·화살표 추적 · **웨이포인트(RDP)** · 획 색 |
| `brain.rs` | 44종 부품·12종 매체 분류 · **Transformer 추론** + 모양 사전 + 영역별 구조 규칙 + 사람 교정(Engram) |
| `loops.rs` | 매체별 계통 묶기(Union-Find) · 이름·색·경로 요약 |
| `redraw.rs` | 레이어(SuGIyama식) 배치 · barycentre 정렬 · **계통 색 직교 배선** · display list · SVG · 애니메이션용 흐름 폴리라인 |
| `ffi.rs` + `jni_shim.c` | 얇은 C/JNI 다리 (`dg_analyze`, `dg_cutout`, `dg_redraw_png/svg`, `dg_sample`, `dg_learn`) |

**설계 원칙**
- 판단은 전부 폰 안에서. 인터넷 권한 없음. **0 API 토큰** — 학습된 가중치가 .so 안에 들어 있다.
- 좌표·글자 위치는 Rust 가 정하고, 화면·PNG·SVG 는 같은 display list 를 쓴다 → 한글이 어디서나 또렷하다.
- 사람이 고친 것은 `files/brain_learn.txt` 에 `label|cat|edge` 줄로 남고, 같은 모양의 노드 순위에 즉시 반영된다.

## 빌드

```sh
# 엔진 시험
sh rust/build.sh --test

# 폰용 .so (NDK 27, arm64-v8a)
sh rust/build.sh

# APK
./gradlew :app:assembleRelease
# → app/build/outputs/apk/release/app-release.apk
```

서명키(`app/diagram-brain.keystore`)는 저장소에 올리지 않습니다. 키가 없으면 서명 없이 빌드됩니다.

## 시험

- `cargo test` — 16개: PNG 왕복, 누끼, 상자/연결 추출, 뇌(역할·단계·신뢰), 사람 교정·방향 학습,
  재작도, 샘플 4종, 외부 크레이트 0개, **Transformer 가중치 내장·사용**, **작은 사진 확대·웨이포인트**, **계통 묶음**,
  **역전파 수치 미분 검사**
- `./gradlew :app:testDebugUnitTest` — 11개 (Robolectric): JNI 로드·자체시험, display list 렌더, 분석 JSON,
  노드 삭제/추가/연결, SVG 한글, 교정 학습, 화면 4장(샘플 분석·재작도 + 실제 사진 2장)

## 실제 계통도 10장 벤치마크 (v1.1 · 2026-12-13)

Wikimedia Commons 의 실제 도면(스캔·사진·CAD 출력)으로 누끼→그래프→뇌→재작도를 돌려
**1차 엔진 → 개선 엔진** 을 같은 조건에서 비교했습니다. 자세한 표는 `docs/benchmark.md`.

v1.0 → v1.1 (같은 10장): 노드 재현율 0.93 → **0.91**, 노드 정밀도 0.62 → **0.64**,
연결 재현율 0.47 → **0.53**, 연결 정밀도 0.67 → **0.71**.
v1.1 은 여기에 **작은 사진 확대 · 배관 웨이포인트 · 계통 색 · 흐르는 애니메이션 · Transformer** 를 더했습니다.

## 한계 (솔직하게)

- **글자 인식(OCR)은 없습니다.** 라벨 "TR-1" 을 읽지 않고, 모양·연결·위치·색으로 종류를 추론한 뒤 한국어 이름을 붙입니다.
  그래서 실제 공조 사진에서 냉각탑을 '여과기'로 부르는 식의 오분류가 남습니다(앱에서 고치면 학습됩니다).
- 손으로 그린 단선도처럼 **작은 기호만 늘어선 도면**은 노드가 적게 잡힙니다(`sl_wiring`: 2/8).
- 자세한 Transformer 구조·학습은 `docs/transformer.md`.
- 큰 P&ID 한 장(장비 40여 개 + 계기 50여 개)은 계기까지 노드로 잡아 **과검출**이 생깁니다.
- 표(table)가 섞인 사진은 표 칸을 상자로 봅니다.
- 사진이 2° 이상 기울면 상자 검출이 약해집니다(기울기 보정은 다음 과제).
