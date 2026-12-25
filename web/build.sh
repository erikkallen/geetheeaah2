#!/usr/bin/env bash
# Builds the web version into web/pkg/. Options go to cargo.
set -euo pipefail
cd "$(dirname "$0")/.."
SDK="${WASI_SDK_PATH:-$HOME/.local/opt/wasi-sdk}"
LIB="$SDK/share/wasi-sysroot/lib/wasm32-wasip1"
T=wasm32_unknown_unknown
export "CC_$T=$SDK/bin/clang" "CXX_$T=$SDK/bin/clang++" "AR_$T=$SDK/bin/llvm-ar" "CXXSTDLIB_$T=c++"
export "CFLAGS_$T=--target=wasm32-wasip1"
export LUAU_CXXFLAGS="--target=wasm32-wasip1 -fexceptions -fwasm-exceptions -mllvm -wasm-use-legacy-eh=false"
export CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUSTFLAGS="-Lnative=$LIB/eh -Lnative=$LIB -lstatic=c++abi -lstatic=unwind -lstatic=wasi-emulated-process-clocks -lstatic=c"
cargo build --target wasm32-unknown-unknown --profile web --no-default-features "$@"
"${WASM_BINDGEN:-$HOME/.local/opt/wasm-bindgen/bin/wasm-bindgen}" --target web --remove-name-section --out-dir web/pkg \
    "${CARGO_TARGET_DIR:-target}/wasm32-unknown-unknown/web/geetheeaah2.wasm"
