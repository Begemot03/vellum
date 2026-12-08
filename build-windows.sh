#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"

target=x86_64-pc-windows-gnullvm
linker=x86_64-w64-mingw32-clang
if [[ -n ${LLVM_MINGW:-} ]]; then
    export PATH="$LLVM_MINGW/bin:$PATH"
elif ! command -v "$linker" >/dev/null; then
    for toolchain in "$HOME"/toolchains/llvm-mingw-*; do
        if [[ -x $toolchain/bin/$linker ]]; then
            export PATH="$toolchain/bin:$PATH"
            break
        fi
    done
fi
if ! command -v "$linker" >/dev/null || ! command -v x86_64-w64-mingw32-windres >/dev/null; then
    echo 'Укажите каталог llvm-mingw через LLVM_MINGW.' >&2
    exit 1
fi

rustup target add "$target"
export CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_LINKER="$linker"
cargo build --locked --release --target "$target" --target-dir target
mkdir -p dist
cp "target/$target/release/vellum.exe" dist/vellum.exe
echo 'Готово · dist/vellum.exe'
