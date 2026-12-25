#!/bin/zsh
# Bot-plays every map on every difficulty and prints one line each. Needs a release build.
cd "$(dirname "$0")/.."
out=$(mktemp -d)
for d in 0 1 2; do
  for m in 0 1 2; do SKARN_BOT=$m:$d:5 ./target/release/skarnfall > "$out/$m$d.log" 2>&1 & done
  wait
done
for d in 0 1 2; do for m in 0 1 2; do
  grep -a "BOT RESULT" "$out/$m$d.log" || echo "map $m difficulty $d: no result, see $out/$m$d.log"
  grep -a "BOT wave" "$out/$m$d.log" | awk '{printf "%s:%s ", $3, $5} END {print ""}'
done; done
