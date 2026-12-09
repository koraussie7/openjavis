#!/bin/zsh
# Qwen3-TTS sweep: ONE config per subprocess (interop-threads + memory isolation).
# Usage: ./tmp_bench_sweep.sh [outfile]
# Requires: swap headroom (otherwise timings are dominated by thrashing, not compute).
set -u
cd "$(dirname "$0")"
OUT="${1:-tmp_bench_final.out}"
PY=.venv-qwen-tts/bin/python

# --- guard: refuse to run while the box is swapping hard ---
SWAP_PCT=$($PY -c "import psutil;print(psutil.swap_memory().percent)")
echo "swap in use: ${SWAP_PCT}%"
if [ "${SWAP_PCT%.*}" -gt 50 ]; then
  echo "ABORT: swap ${SWAP_PCT}% > 50%. Stop the live server / free memory first." >&2
  exit 2
fi

: > "$OUT"
run() { # label model dtype threads repeat quant
  local label="$1" model="$2" dtype="$3" threads="$4" repeat="$5" quant="$6"
  echo ">>> $label" | tee -a "$OUT" >&2
  $PY tmp_bench_one.py --label "$label" --model "$model" \
      --dtype "$dtype" --threads "$threads" --repeat "$repeat" \
      ${quant:+--quant "$quant"} 2>&1 | tee -a "$OUT"
  echo | tee -a "$OUT" >/dev/null
}

B17="Qwen/Qwen3-TTS-12Hz-1.7B-CustomVoice"
B06="Qwen/Qwen3-TTS-12Hz-0.6B-Base"

# 0.6B was the last thing that went unmeasured correctly — start there.
run "0.6B fp32 t8"  "$B06" fp32  8  3 ""
run "0.6B fp32 t12" "$B06" fp32 12  3 ""
run "0.6B bf16 t12" "$B06" bf16 12  3 ""
run "1.7B fp32 t8"  "$B17" fp32  8  3 ""
run "1.7B fp32 t12" "$B17" fp32 12  3 ""

echo "=== summary ==="
grep '"rtf"' "$OUT" | sed -E 's/.*"label": "([^"]+)".*"gen_s_med": ([0-9.]+).*"rtf": ([0-9.]+).*/\1  gen=\2s  rtf=\3/'
