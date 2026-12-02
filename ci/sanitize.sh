#!/usr/bin/env bash
# Build and run the C/C++ kernel tests under AddressSanitizer and
# UndefinedBehaviorSanitizer. Temporary objects live in a fresh directory that
# is removed on exit; nothing is written into the repository.
set -euo pipefail

cd "$(dirname "$0")/.."

CC=${CC:-clang}
CXX=${CXX:-clang++}
BUILD=$(mktemp -d "${TMPDIR:-/tmp}/swingtune-ci.XXXXXX")
trap 'rm -rf "$BUILD"' EXIT

FLAGS=(-O1 -g -Wall -Wextra -Wpedantic -fno-omit-frame-pointer
       -fsanitize=address,undefined -fno-sanitize-recover=all)

"$CC" -std=c99 "${FLAGS[@]}" -Icore -c core/swingtune_core.c -o "$BUILD/core.o"
"$CXX" -std=c++17 "${FLAGS[@]}" -Icore -Iml -c ml/swingtune_ml.cpp -o "$BUILD/ml.o"
"$CXX" -std=c++17 "${FLAGS[@]}" -Icore -Iml tests/kernel_test.cpp \
    "$BUILD/core.o" "$BUILD/ml.o" -o "$BUILD/kernel_test"

ASAN_OPTIONS=detect_leaks=1 "$BUILD/kernel_test"
