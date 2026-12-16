#!/usr/bin/env bash
# One sct transfer over an emulated path on this machine: delay, rate, buffer and random loss.
# Needs no root and no tc; prints goodput and the packet loss at the bottleneck.
# Usage: link.sh SCT_BINARY MIB ONE_WAY_DELAY_MS RATE_MBIT BUFFER_KB LOSS_PERCENT [sct send args]
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
sct="$(realpath "$1")" mib="$2" delay="$3" rate="$4" buffer="$5" loss="$6"; shift 6
dir="$(mktemp -d)"
trap 'kill $(jobs -p) 2>/dev/null || true; rm -rf "$dir"' EXIT
gcc -O2 -o "$dir/link" "$here/link.c"
mkdir "$dir/in"; head -c $((mib * 1048576)) /dev/urandom > "$dir/p.bin"
export HOME="$dir"
"$sct" recv --port 9601 --output-dir "$dir/in" --once > "$dir/recv.log" 2>&1 &
"$dir/link" 9600 9601 "$delay" "$rate" "$buffer" "$loss" 2> "$dir/link.log" & link=$!
sleep 0.5
start=$(date +%s%N)
timeout "${LIMIT_S:-120}" "$sct" send "$dir/p.bin" sct://127.0.0.1:9600 --compression none --quiet "$@"
ms=$(( ($(date +%s%N) - start) / 1000000 ))
cmp "$dir/p.bin" "$dir/in/p.bin"
kill -TERM "$link"; wait "$link" 2>/dev/null || true
echo "rtt=$((delay * 2))ms rate=${rate}Mbit buffer=${buffer}kB loss=$loss% $((mib * 8389 / ms)) Mbit/s $(cat "$dir/link.log")"
