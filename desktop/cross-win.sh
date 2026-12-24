#!/bin/sh
# Local Apple Silicon development using the installed GNU Rust target and Zig.
set -eu
cd "$(dirname "$0")/.."
export ABU_TOOLS="$PWD/output/tools"
export PATH="$PWD/desktop/cross:$ABU_TOOLS:$PATH"
export ZIG_GLOBAL_CACHE_DIR="$ABU_TOOLS/cache" ZIG_LOCAL_CACHE_DIR="$ABU_TOOLS/local"
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER="$PWD/desktop/cross/win-link"
export WINDRES="$PWD/desktop/cross/win-resource"
cargo "$@" --target x86_64-pc-windows-gnu --offline --locked --message-format short
