#!/bin/sh
# Rust LLM Diagram Brain 엔진(.so) 빌드 — 폰(arm64-v8a)용과 컴퓨터(x86_64)용.
#
#   sh rust/build.sh            # 폰용 libdiagrambrain.so → app/src/main/jniLibs/arm64-v8a
#   sh rust/build.sh --host     # 컴퓨터용 → build/host-lib (Robolectric 시험이 JNI 를 그대로 지난다)
#   sh rust/build.sh --test     # cargo test
#
# 외부 크레이트를 쓰지 않는다. JNI 다리는 C(jni.h)로 쓰고 Rust 는 staticlib 으로 만들어
# NDK clang 으로 직접 잇는다 — Gradle·NDK 빌드 설정 없이 cargo + clang 만 쓴다.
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
API=26
HOST_LINKER=${HOST_LINKER:-}
if [ -z "$HOST_LINKER" ]; then
    if command -v cc >/dev/null 2>&1; then HOST_LINKER=cc
    elif [ -x /workspace/toolchain/cc-gnu.sh ]; then HOST_LINKER=/workspace/toolchain/cc-gnu.sh
    else HOST_LINKER=cc
    fi
fi

# ── 도구 경로 — 이 작업 컨테이너(/workspace/…)와 GitHub 우분투 런처($HOME) 둘 다 ──
# 우분투 런처에는 /workspace 가 없어서 예전 기본값을 그대로 쓰면 권한 오류로 죽는다.
DEF_HOME=${HOME:-/root}
DEF_CARGO=$DEF_HOME/.cargo
DEF_RUSTUP=$DEF_HOME/.rustup
DEF_TARGET=$DEF_HOME/.cargo-target/dg
[ -d /workspace/.cargo ] && DEF_CARGO=/workspace/.cargo
[ -d /workspace/.rustup ] && DEF_RUSTUP=/workspace/.rustup
[ -d /workspace/.cargo-target ] && DEF_TARGET=/workspace/.cargo-target/dg
export CARGO_HOME=${CARGO_HOME:-$DEF_CARGO}
export RUSTUP_HOME=${RUSTUP_HOME:-$DEF_RUSTUP}
export PATH="$CARGO_HOME/bin:$PATH"
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$DEF_TARGET}
WORK="$ROOT/build-tmp"
mkdir -p "$WORK"

if [ "${1:-}" = "--test" ]; then
    CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER="$HOST_LINKER" cargo test -p diagrams-engine
    exit 0
fi

if [ "${1:-}" = "--host" ]; then
    mkdir -p "$ROOT/build/host-lib"
    # JDK: JAVA_HOME → 이 컨테이너의 toolchain → javac 이 있는 곳 순서로 찾는다
    JDK=${JAVA_HOME:-}
    if [ -z "$JDK" ]; then
        for d in /workspace/toolchain/jdk-*; do
            [ -d "$d" ] && JDK=$d
        done
    fi
    if [ -z "$JDK" ] && command -v javac >/dev/null 2>&1; then
        JDK=$(dirname "$(dirname "$(readlink -f "$(command -v javac)")")")
    fi
    [ -n "$JDK" ] || { echo "!! JDK(JAVA_HOME)를 찾지 못했습니다" >&2; exit 1; }
    JNI_INC="$JDK/include"
    WRAP="$WORK/host-clang.sh"
    printf '#!/bin/sh\nexec %s "$@"\n' "$HOST_LINKER" > "$WRAP"
    chmod +x "$WRAP"
    "$WRAP" -O2 -fPIC -c engine/jni_shim.c -o "$WORK/jni_shim_host.o" \
        -I engine/include -I "$JNI_INC" -I "$JNI_INC/linux"
    CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER="$HOST_LINKER" \
        cargo build -p diagrams-engine --release
    "$WRAP" -shared -o "$ROOT/build/host-lib/libdiagrambrain.so" \
        "$WORK/jni_shim_host.o" "$CARGO_TARGET_DIR/release/libdiagrams_engine.a" \
        -Wl,--gc-sections -Wl,--version-script=engine/exports.map -s -lunwind \
    || "$WRAP" -shared -o "$ROOT/build/host-lib/libdiagrambrain.so" \
        "$WORK/jni_shim_host.o" "$CARGO_TARGET_DIR/release/libdiagrams_engine.a" \
        -Wl,--gc-sections -Wl,--version-script=engine/exports.map -s
    echo "==> 컴퓨터용: $ROOT/build/host-lib/libdiagrambrain.so"
    exit 0
fi

# ── 폰(arm64-v8a) ───────────────────────────────────────────────────────
if [ -z "$NDK" ] || [ ! -d "$NDK" ]; then
    echo "!! NDK 를 찾지 못했습니다. ANDROID_NDK_HOME 을 지정하세요" >&2
    exit 1
fi
NDK_BIN="$NDK/toolchains/llvm/prebuilt/linux-x86_64"
SYSROOT="$NDK_BIN/sysroot"
ABIS=${DG_ABIS:-arm64-v8a}
for ABI in $ABIS; do
    case "$ABI" in
        arm64-v8a) TRIPLE=aarch64-linux-android ;;
        x86_64)    TRIPLE=x86_64-linux-android ;;
        *) echo "!! 모르는 ABI: $ABI"; exit 1 ;;
    esac
    OUT="$ROOT/app/src/main/jniLibs/$ABI"
    mkdir -p "$OUT"
    CC_WRAP="$WORK/$TRIPLE-clang.sh"
    printf '#!/bin/sh\nexec "%s" --target=%s%s --sysroot="%s" "$@"\n' \
        "$NDK_BIN/bin/clang" "$TRIPLE" "$API" "$SYSROOT" > "$CC_WRAP"
    chmod +x "$CC_WRAP"

    echo "==> [$ABI] 1/3 C 다리 (jni_shim.c)"
    "$CC_WRAP" -O2 -fPIC -c engine/jni_shim.c -o "$WORK/jni_shim-$ABI.o" -I engine/include

    echo "==> [$ABI] 2/3 Rust 엔진 (staticlib, $TRIPLE)"
    UPPER=$(echo "$TRIPLE" | tr 'a-z-' 'A-Z_')
    export "CARGO_TARGET_${UPPER}_LINKER=$CC_WRAP"
    cargo build -p diagrams-engine --release --target "$TRIPLE"
    AR="$CARGO_TARGET_DIR/$TRIPLE/release/libdiagrams_engine.a"
    [ -f "$AR" ] || { echo "!! $AR 가 없습니다"; exit 1; }

    echo "==> [$ABI] 3/3 .so 로 잇기"
    "$CC_WRAP" -shared -o "$OUT/libdiagrambrain.so" "$WORK/jni_shim-$ABI.o" "$AR" \
        -Wl,--no-undefined -Wl,-z,max-page-size=16384 \
        -Wl,--gc-sections -Wl,--version-script=engine/exports.map \
        -llog -ldl -lm -s
    echo "==> [$ABI] 완료: $OUT/libdiagrambrain.so ($(wc -c < "$OUT/libdiagrambrain.so") bytes)"
done
