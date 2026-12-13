#!/bin/sh
# Diagram Brain v2.0.0 — 2단계(비전) 런타임 .so 빌드 (arm64-v8a, CPU)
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
NDK=${ANDROID_NDK_HOME:-}
if [ -z "$NDK" ]; then
    for d in "$SDK"/ndk/*; do
        [ -d "$d" ] && NDK=$d
    done
fi
[ -n "$NDK" ] || { echo "NDK 를 찾지 못했습니다 (ANDROID_NDK_HOME)"; exit 1; }
TC="$NDK/toolchains/llvm/prebuilt/linux-x86_64/bin"
API=26
TARGET=aarch64-linux-android

export CC_aarch64_linux_android="$TC/aarch64-linux-android$API-clang"
export CXX_aarch64_linux_android="$TC/aarch64-linux-android$API-clang++"
export AR_aarch64_linux_android="$TC/llvm-ar"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$CC_aarch64_linux_android"
# arm64 폰은 fp16 산술을 갖는다 — gemm-f16 이 요구한다
export RUSTFLAGS="${RUSTFLAGS:-} -C target-feature=+fullfp16"

echo "==> mistral.rs(Qwen3.5-4B · CPU) 를 $TARGET 로 빌드합니다 (30~60분 걸릴 수 있습니다)"
cargo build --release --target "$TARGET"

JNI_INC="${JAVA_HOME:-$ROOT/../toolchain/jdk-17.0.21.1+2}/include"
OUT="$ROOT/app/src/main/jniLibs/arm64-v8a"
mkdir -p "$OUT" build
"$CC_aarch64_linux_android" -O2 -fPIC -c jni_shim.c -o build/jni_shim_vlm.o \
    -I "$JNI_INC" -I "$JNI_INC/linux"
"$CC_aarch64_linux_android" -shared -o "$OUT/libdiagramvlm.so" \
    build/jni_shim_vlm.o "$ROOT/target/$TARGET/release/libdiagrams_vlm.a" \
    -Wl,--gc-sections -Wl,--version-script=vlm_exports.map -s -llog -lm -ldl \
    || "$CC_aarch64_linux_android" -shared -o "$OUT/libdiagramvlm.so" \
       build/jni_shim_vlm.o "$ROOT/target/$TARGET/release/libdiagrams_vlm.a" \
       -Wl,--gc-sections -Wl,--version-script=vlm_exports.map -s
ls -l "$OUT/libdiagramvlm.so"
echo "==> 완료: $OUT/libdiagramvlm.so  (이제 앱에서 4B 런타임이 켜집니다)"
