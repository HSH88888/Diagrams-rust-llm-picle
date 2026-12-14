#!/bin/sh
# Diagram Brain v2.0.2 — 2단계(비전) 런타임 .so 빌드 (arm64-v8a, CPU)
#
#   sh vlm/build-android.sh
#
# 만든 결과: app/src/main/jniLibs/arm64-v8a/libdiagramvlm.so
# 앱은 이 파일이 있을 때만 "4B 온디바이스 런타임"을 켠다(없으면 1단계만).
#
# ── 이 스크립트가 여기(작업 컨테이너)서 돌지 못하는 이유 ────────────────
# mistralrs-core 한 크레이트를 rustc 가 처리할 때 2GiB 를 넘게 쓰는데,
# 이 환경은 프로세스당 데이터 메모리 상한이 2GiB(RLIMIT_DATA, 하드리밋)라
# `cargo check` 조차 OOM 으로 죽는다. 메모리 8GB 이상 머신에서 돌릴 것.
# (GitHub Actions ubuntu-latest 는 16GB — .github 밖의 docs/build-apk.yml 이 이 스크립트를 부른다)
#
# ── 필요한 것 ─────────────────────────────────────────────────────────
#  · Rust 1.95+ (aarch64-linux-android 타깃)
#  · Android NDK r27 (clang++) — esaxx-rs(C++) · ring(C/asm) 이 C/C++ 를 쓴다
#  · cmake · make (AWS-LC 빌드) — aws-lc-sys 는 rustls 기본 provider
#  · 디스크 여유 20GB (의존성 + 타깃 산출물)
set -eu
cd "$(dirname "$0")"
ROOT=$(cd .. && pwd)

SDK=${ANDROID_SDK_ROOT:-${ANDROID_HOME:-/workspace/android-sdk}}
NDK=${ANDROID_NDK_HOME:-${ANDROID_NDK_LATEST_HOME:-}}
if [ -z "$NDK" ]; then
    for d in "$SDK"/ndk/*; do
        [ -d "$d" ] && NDK=$d
    done
fi
[ -n "$NDK" ] || { echo "NDK 를 찾지 못했습니다 (ANDROID_NDK_HOME)"; exit 1; }
[ -d "$NDK" ] || { echo "NDK 경로가 없습니다: $NDK"; exit 1; }
TC="$NDK/toolchains/llvm/prebuilt/linux-x86_64/bin"
API=26
TARGET=aarch64-linux-android

# ── 도구 경로 — 이 작업 컨테이너(/workspace/…)와 GitHub 우분투 런처($HOME) 둘 다 ──
# v2.0.2: 예전에는 $ROOT/target 을 봤는데, vlm/ 은 워크스페이스에서 빠져 있어
#         산출물이 vlm/target 에 생긴다 — CARGO_TARGET_DIR 로 한 곳에 모은다.
DEF_HOME=${HOME:-/root}
DEF_CARGO=$DEF_HOME/.cargo
DEF_RUSTUP=$DEF_HOME/.rustup
DEF_TARGET=$ROOT/target/vlm
[ -d /workspace/.cargo ] && DEF_CARGO=/workspace/.cargo
[ -d /workspace/.rustup ] && DEF_RUSTUP=/workspace/.rustup
export CARGO_HOME=${CARGO_HOME:-$DEF_CARGO}
export RUSTUP_HOME=${RUSTUP_HOME:-$DEF_RUSTUP}
export PATH="$CARGO_HOME/bin:$PATH"
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$DEF_TARGET}

export CC_aarch64_linux_android="$TC/aarch64-linux-android$API-clang"
export CXX_aarch64_linux_android="$TC/aarch64-linux-android$API-clang++"
export AR_aarch64_linux_android="$TC/llvm-ar"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$CC_aarch64_linux_android"
# aws-lc-sys 같은 C/asm 의존성이 크로스 컴파일을 알아채도록
export CC="$CC_aarch64_linux_android"
export CXX="$CXX_aarch64_linux_android"
export AR="$AR_aarch64_linux_android"
# arm64 폰은 fp16 산술을 갖는다 — gemm-f16 이 요구한다
# v2.1.2: 이 스크립트는 panic 설정을 **덮어쓰지 않는다**(Cargo.toml 의 panic="unwind" 그대로).
#   바깥 환경에서 `-C panic=abort` 가 들어오면 그 항목만 떼어 낸다 — 그대로 두면
#   abort 빌드가 되어 `4B로 읽기` 에서 앱이 다시 튕긴다(catch_unwind 가 무력해진다).
export RUSTFLAGS="$(printf '%s -C target-feature=+fullfp16' "${RUSTFLAGS:-}" | sed 's/-C[[:space:]]*panic=abort//g')"
echo "    RUSTFLAGS=$RUSTFLAGS"

echo "==> mistral.rs(Qwen3.5-4B · CPU) 를 $TARGET 로 빌드합니다 (30~60분 걸릴 수 있습니다)"
echo "    NDK=$NDK"
echo "    CARGO_TARGET_DIR=$CARGO_TARGET_DIR"
cargo build --release --target "$TARGET"

# JNI 헤더: JAVA_HOME → 이 컨테이너의 toolchain → javac 이 있는 곳
JDK=${JAVA_HOME:-}
if [ -z "$JDK" ]; then
    for d in /workspace/toolchain/jdk-*; do
        [ -d "$d" ] && JDK=$d
    done
fi
if [ -z "$JDK" ] && command -v javac >/dev/null 2>&1; then
    JDK=$(dirname "$(dirname "$(readlink -f "$(command -v javac)")")")
fi
[ -n "$JDK" ] && [ -f "$JDK/include/jni.h" ] || { echo "jni.h 를 찾지 못했습니다 (JAVA_HOME)"; exit 1; }
JNI_INC="$JDK/include"
A="$CARGO_TARGET_DIR/$TARGET/release/libdiagrams_vlm.a"
[ -f "$A" ] || { echo "!! $A 가 없습니다"; exit 1; }

OUT="$ROOT/app/src/main/jniLibs/arm64-v8a"
mkdir -p "$OUT" build
"$CC_aarch64_linux_android" -O2 -fPIC -c jni_shim.c -o build/jni_shim_vlm.o \
    -I "$JNI_INC" -I "$JNI_INC/linux"
"$CC_aarch64_linux_android" -shared -o "$OUT/libdiagramvlm.so" \
    build/jni_shim_vlm.o "$A" \
    -Wl,--gc-sections -Wl,--version-script=vlm_exports.map -s -llog -lm -ldl \
    || "$CC_aarch64_linux_android" -shared -o "$OUT/libdiagramvlm.so" \
       build/jni_shim_vlm.o "$A" \
       -Wl,--gc-sections -Wl,--version-script=vlm_exports.map -s
ls -l "$OUT/libdiagramvlm.so"

# ── v2.1.2 결과 확인 — 새 소스가 정말 들어갔는지 .so 안의 문자열로 본다 ──────
# (스트립(-s)해도 문자열은 남는다: 추적 로그 이름 · 2K 문맥)
if grep -a -q "vlm_last_trace.log" "$OUT/libdiagramvlm.so"; then
    echo "==> 확인: 추적 로그 문자열 있음 (vlm_last_trace.log)"
else
    echo "!! 경고: vlm_last_trace.log 문자열이 없습니다 — 옛 소스로 빌드된 것 같습니다"
    exit 1
fi
if grep -a -q "step 3: builder_start" "$OUT/libdiagramvlm.so"; then
    echo "==> 확인: 단계 표시 있음 (step 3: builder_start)"
else
    echo "!! 경고: 단계 표시가 없습니다 — lib.rs 가 갱신되지 않았습니다"
    exit 1
fi

# ── v2.1.4 결과 확인 — `ring`(ring-allreduce) 기능이 빠진 새 소스인지 문자열로 본다 ──
#   mistralrs 의 `ring` 은 TLS 가 아니라 여러 기기 분산 기능이다. 그 기능이 켜지면
#   모델을 올릴 때 RING_CONFIG 환경변수를 요구하며 panic 한다(폰에는 없는 값).
#   그래서 단계 표시에 runtime v2.1.4 가 박혔는지로 새 소스를 확인한다.
if grep -a -q "runtime v2.1.4" "$OUT/libdiagramvlm.so"; then
    echo "==> 확인: runtime v2.1.4 표시 있음"
else
    echo "!! 경고: runtime v2.1.4 문자열이 없습니다 — 옛 소스로 빌드된 것 같습니다"
    exit 1
fi
if grep -a -q "RING_CONFIG must be set" "$OUT/libdiagramvlm.so"; then
    echo "==> 참고: RING_CONFIG 문장이 .so 안에 남아 있습니다 (mistralrs-quant/src/distributed 는"
    echo "    기능과 상관없이 컴파일되는 모듈입니다 — 남은 것은 링커가 안 지운 문자열일 뿐이고,"
    echo "    feature ring 이 꺼졌으므로 RingConfig::load() 를 부르는 경로는 없습니다."
fi

# ── v2.1.3 결과 확인 — TLS 초기화 문(JNI)이 정말 밖으로 나갔는지 심벌로 본다 ──────
NM="$TC/llvm-nm"
if [ -x "$NM" ] && "$NM" -D --defined-only "$OUT/libdiagramvlm.so" | grep -q "Java_com_hsh_diagrambrain_NativeVlm_initContext"; then
    echo "==> 확인: TLS 초기화 심벌 있음 (NativeVlm_initContext · dgv_init_android)"
else
    echo "!! 경고: NativeVlm_initContext 심벌이 없습니다 — jni_shim.c/lib.rs 를 확인하세요"
    exit 1
fi

echo "==> 완료: $OUT/libdiagramvlm.so  (이제 앱에서 4B 런타임이 켜집니다)"
