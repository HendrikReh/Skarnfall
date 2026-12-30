#!/bin/zsh
# Run one or more complete surveys. SKARN_BIN can point to a frozen source build.
set -eu
cd "$(dirname "$0")/.."
runs=${1:-1}
if [[ "$runs" != <1-20> || $# -gt 1 ]]; then
  echo "Usage: tools/balance.sh [1-20]" >&2
  exit 2
fi
if [[ -z "${SKARN_BIN:-}" ]]; then
  cargo build --release --locked --features developer
fi
bin=${SKARN_BIN:-${CARGO_TARGET_DIR:-target}/release/skarnfall}
[[ -x "$bin" ]] || { echo "Missing developer executable: $bin" >&2; exit 1; }
out=$(mktemp -d)
echo "Survey logs in $out"
for ((trial=1; trial<=runs; trial++)); do
  for d in 0 1 2; do
    pids=()
    for m in 0 1 2; do
      # Keep the caller's other developer settings out of a reference run.
      env -i HOME="$out" PATH="$PATH" SKARN_BOT=$m:$d:5 /usr/bin/time -l "$bin" > "$out/$trial-$m-$d.log" 2>&1 &
      pids+=($!)
    done
    failed=0
    for pid in "${pids[@]}"; do
      wait "$pid" || failed=1
    done
    if ((failed)); then
      echo "Bot failed. See $out for details." >&2
      exit 1
    fi
    for m in 0 1 2; do
      log="$out/$trial-$m-$d.log"
      grep -a "BOT RESULT" "$log" || { echo "Missing result in $log" >&2; exit 1; }
      awk '/BOT wave/ {printf "%s:%s ", $3, $5} END {print ""}' "$log"
    done
  done
done
python3 tools/balance_report.py "$out" "$runs"
