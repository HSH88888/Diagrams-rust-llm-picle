# 🧠 Rust LLM Diagram Brain

**순수 Rust(std만, 외부 크레이트 0개)로 읽는 계통도 뇌** — 사진을 넣으면 선을 눅여(누끼) 상자·기호·배선을 뽑아내고,
**Rust LLM Diagram Brain** 이 부품 종류·역할·흐름 방향을 판단해 **깨끗한 계통도로 다시 그립니다.**
사람이 이름·종류·화살표 방향을 고치면 그 자리에서 뇌가 배워(`brain_learn.txt`) 다시 순위를 바꿉니다.

```
사진/샘플 ─ 누끼(cutout) ─ 그래프(graph) ─ Rust LLM Diagram Brain(brain) ─ 자동 재작도(redraw)
              적응 임계값        상자·기호·배선·화살표      Engram 특징 표 · Sparse Attention · MoE      레이어 배치 · 직교 배선 · PNG/SVG
```

## 받기

- **APK**: `diagrams-rust-llm-picle-1.0.0.apk` (arm64-v8a, 서명됨, 약 1.6MB) — 채팅으로 받아 폰에 설치
- **미리보기**: `diagrams-preview-analyze.png`, `diagrams-preview-redraw.png`

## 앱

**탭 1 — 분석 · 편집**
- 사진 선택(갤러리) · 카메라 · **샘플 계통도 3종**(① 전기 수배전 ② 설비·배관 P&ID ③ 제품·로직 블록도)
- 보기 전환: `원본` / `누끼` / `AI 분석 오버레이` (들여다보기: 두 손가락 확대·이동)
- 노드를 누르면: **부품 이름** 고치기 · **부품 종류** 바꾸기 · **삭제** · **다른 노드와 연결**
- 연결(선)을 누르면: **방향 뒤집기**(학습) 
- 영역 힌트: `자동` / `전기` / `배관` / `로직` — 자동이 애매하면 사람이 알려 줄 수 있습니다

**탭 2 — 자동 재작도**
- Rust 가 계산한 **깨끗한 재작도**(좌→우 레이어 배치, 직교 배선, 화살표, 한글 라벨)
- **흐름 요약 리포트**: 단계별 부품 · 연결 수 · 화살표로 확인한 방향 · 평균 신뢰도 · 전문가(MoE) 선택
- **PNG 저장**(갤러리 `Pictures/DiagramBrain`), **SVG 내보내기/공유**

## 엔진 (rust/engine, std만)

| 파일 | 하는 일 |
|---|---|
| `png.rs` | 순수 Rust PNG 코덱 (inflate + fixed-Huffman deflate, 8/16bit, 팔레트) |
| `cutout.rs` | Sauvola 지역 임계값 · 색 잉크 · 격자/잡점 제거 · 1~2px 끊김 메우기 · 투명 배경 누끼 |
| `graph.rs` | 글자 영역 분리 · 긴 선분 짝으로 상자 · **닫힌 내부(flood fill)** 로 상자/원/탱크 · 색 채움 핵 · 선에 꿴 작은 기호 · 골격 + **방향 Dijkstra** 로 배선·화살표 추적 |
| `brain.rs` | **Engram 특징 해시 표**(모양·비율·크기·차수·글자수·위치) · 이웃 3개만 읽는 **Sparse Attention** · 전기/배관/로직 **MoE 전문가** · 위상(단계) 기반 역할 · 사람 교정 학습 |
| `redraw.rs` | 레이어(SuGIyama식) 배치 · barycentre 정렬 · 직교 배선 · display list · SVG · 래스터(ASCII) |
| `ffi.rs` + `jni_shim.c` | 얇은 C/JNI 다리 (`dg_analyze`, `dg_cutout`, `dg_redraw_png/svg`, `dg_sample`, `dg_learn`) |

**설계 원칙**
- 판단은 전부 폰 안에서. 인터넷 권한 없음.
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

- `cargo test` — 9개: PNG 왕복, 누끼(격자 제거·잉크 보존), 상자/연결 추출, 뇌(역할·단계·신뢰), **사람 교정 학습·재적용**, **화살표 뒤집기 학습**, 재작도 레이어/화살촉, 샘플 3종, 외부 크레이트 0개 검사
- `./gradlew :app:testDebugUnitTest` — 10개 (Robolectric): JNI 로드·자체시험, display list 렌더, 분석 JSON, 노드 삭제/추가/연결, SVG 한글, 교정 학습, 화면 사진 2장

## 실제 계통도 10장 벤치마크 (2026-12-13)

Wikimedia Commons 의 실제 도면(스캔·사진·CAD 출력)으로 누끼→그래프→뇌→재작도를 돌려
**1차 엔진 → 개선 엔진** 을 같은 조건에서 비교했습니다. 자세한 표는 `docs/benchmark.md`.

핵심 변화: 닫힌 내부 검출·채움 핵·글자 영역 분리·방향 Dijkstra 로 **노드 재현율 0.53 → 0.92**,
**연결 재현율 0.09 → 0.52**, **연결 정밀도 0.33 → 0.85**. 조밀한 도면(대형 P&ID·사진+표)에서는
과검출이 남아 있습니다(노드 정밀도 0.76 → 0.58).

## 한계 (솔직하게)

- **글자 인식(OCR)은 없습니다.** 라벨 "TR-1" 을 읽지 않고, 모양·연결·위치로 종류를 추론한 뒤 한국어 이름을 붙입니다.
- 손으로 그린 단선도처럼 **작은 기호만 늘어선 도면**은 노드가 적게 잡힙니다(`sl_wiring`: 2/8).
- 큰 P&ID 한 장(장비 40여 개 + 계기 50여 개)은 계기까지 노드로 잡아 **과검출**이 생깁니다.
- 표(table)가 섞인 사진은 표 칸을 상자로 봅니다.
- 사진이 2° 이상 기울면 상자 검출이 약해집니다(기울기 보정은 다음 과제).
