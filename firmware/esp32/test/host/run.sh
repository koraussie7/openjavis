#!/usr/bin/env bash
# Host tests for the firmware's pure logic (no board required).
#
#   ./test/host/run.sh
#   CXX=g++ ./test/host/run.sh        # use another compiler
#   ./test/host/run.sh test_wav       # run only some tests
#
# Compiles wav.cpp directly and the I2S framing logic against a fake bus, with ASan+UBSan
# so an out-of-bounds read fails loudly instead of silently passing.
set -euo pipefail
cd "$(dirname "$0")/../.."          # firmware/esp32

CXX=${CXX:-clang++}
FLAGS="-std=c++17 -g -O1 -Wall -Wextra -fsanitize=address,undefined -fno-omit-frame-pointer -Iinclude"

# Temp dir + cleanup. The trap is registered before the first command that can fail
# (the compiler), so every exit path cleans up.
OUT=$(mktemp -d)
trap 'rm -rf "$OUT"' EXIT

# Default to every host test; allow choosing a subset on the command line.
if [ "$#" -gt 0 ]; then
  TESTS=("$@")
else
  TESTS=(test_wav test_audio)
fi

fail=0
for t in "${TESTS[@]}"; do
  src="test/host/${t}.cpp"
  if [ ! -f "$src" ]; then
    echo "=== $t ===" >&2
    echo "FAILED: no such test source: $src" >&2
    fail=1
    continue
  fi

  echo "=== $t ==="
  # A compile failure is a test failure, not a reason to abort silently half-way.
  # shellcheck disable=SC2086
  if ! "$CXX" $FLAGS -o "$OUT/$t" "$src"; then
    echo "FAILED: $t did not compile" >&2
    fail=1
    echo
    continue
  fi
  # `|| fail=1` keeps a crashing/asserting test from aborting the run before the
  # remaining tests have had a chance to report.
  "$OUT/$t" || fail=1
  echo
done

if [ "$fail" -ne 0 ]; then
  echo "HOST TESTS FAILED" >&2
  exit 1
fi
echo "HOST TESTS PASSED"
