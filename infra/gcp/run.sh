#!/usr/bin/env bash
# One command: create Google Cloud VMs on a private jumbo-frame network, benchmark sct against
# rsync and TCP over Google's internal network, delete everything again (also on failure and Ctrl-C).
#
#   gcloud auth login && export GCP_PROJECT=sct-bench-...
#   bash infra/gcp/run.sh --dry-run            # cost plan, creates nothing
#   SPENT=12.40 bash infra/gcp/run.sh          # SPENT: already used of CAP_EUR (the workflow reads the ledger)
#   PROBE_ONLY=1 bash infra/gcp/run.sh         # only UDP ladder and TCP in memory, cheapest first look
#
# Env: FROM (europe-west3), TO (us-east4, comma separated), SIZES (1000,4000 MB), REPEATS (2),
#   TTL_HOURS (3), TRAFFIC_GB (200, GiB all VMs may send), CAP_EUR (50), SPENT (0),
#   TYPES (machine types by preference, default in gcp.py), SECONDS_PER_TEST (3, length of TCP memory tests),
#   SCT_VARIANTS (default "sci/mtu=8868/win=256 sci/mtu=8868/lanes=4/win=256"), UDP_LADDER (default 1000,3000,6000/l8000),
#   TCP_PARALLEL (8), RECEIVER_ENV (extra environment for sct recv), PROBE_ONLY (1 = no file transfers),
#   SCT_BINARY (Linux binary; without it the sender builds SCT_REF), SCT_REF (main), OUT, RUN_TAG
# Needs python3, ssh and an authenticated gcloud.
set -euo pipefail
cd "$(dirname "$0")/../.."

FROM="${FROM:-europe-west3}" TO="${TO:-us-east4}"
out="${OUT:-wan-results/$(date -u +%Y%m%dT%H%M%SZ)}"
common=(--from "$FROM" --to "$TO" --ttl "${TTL_HOURS:-3}" --traffic-gb "${TRAFFIC_GB:-200}"
        --spent "${SPENT:-0}" --cap "${CAP_EUR:-50}")
[ -n "${TYPES:-}" ] && common+=(--types "$TYPES")
if [ "${1:-}" = "--dry-run" ]; then
  python3 infra/gcp/gcp.py plan "${common[@]}"
  exit 0
fi
mkdir -p "$out"
python3 infra/gcp/gcp.py plan "${common[@]}" --plan-out "$out/gcp-plan.json"

work="$(mktemp -d)"
state="$work/state.json"
run_tag="${RUN_TAG:-run-$(date -u +%s)}"
user=sctbench
field() { python3 -c 'import json,sys; s=json.load(open(sys.argv[1]))["servers"]; print(eval(sys.argv[2],{"s":s}))' "$state" "$1"; }

# Bytes each VM has sent, from its watchdog; a VM that does not answer is counted at its limit.
collect_cost() {
  [ -f "$state" ] || return 0
  [ -f "$out/gcp-cost.json" ] && return 0
  python3 - "$state" "$work/tx.json" "$work/key" "$work/known_hosts" "$user" <<'PY' || true
import json, subprocess, sys
state, out, key, known, user = sys.argv[1:]
tx = {}
for s in json.load(open(state))["servers"]:
    if not s.get("ip"):
        continue
    p = subprocess.run(["ssh", "-i", key, "-o", "IdentitiesOnly=yes", "-o", "StrictHostKeyChecking=accept-new",
                        "-o", f"UserKnownHostsFile={known}", "-o", "BatchMode=yes", "-o", "ConnectTimeout=10",
                        "-o", "LogLevel=ERROR", f"{user}@{s['ip']}", "cat /run/sct-bench-tx"],
                       capture_output=True, text=True, timeout=60)
    if p.returncode == 0 and p.stdout.strip().isdigit():
        tx[s["role"]] = int(p.stdout.strip())
json.dump(tx, open(out, "w"))
PY
  python3 infra/gcp/gcp.py cost --state "$state" --tx "$work/tx.json" --out "$out/gcp-cost.json" || true
}

finish() {
  local rc=$?
  trap - EXIT INT TERM
  collect_cost
  python3 infra/gcp/gcp.py down --run "$run_tag" || {
    echo "VMs may still be running. Google deletes them after TTL_HOURS; check the console." >&2; rc=1; }
  rm -rf "$work"
  exit "$rc"
}
trap finish EXIT
trap 'exit 130' INT TERM

ssh-keygen -q -t ed25519 -N "" -C sct-bench -f "$work/key"
# SSH only from this machine where its public address is known (GitHub runners change it).
me="$(curl -fsS --max-time 5 https://checkip.amazonaws.com 2>/dev/null | tr -d '[:space:]' || true)"
ssh_source=0.0.0.0/0
[[ "$me" =~ ^[0-9]+\.[0-9]+\.[0-9]+\.[0-9]+$ ]] && ssh_source="$me/32"
python3 infra/gcp/gcp.py up "${common[@]}" --key "$work/key.pub" --state "$state" --run "$run_tag" \
  --user "$user" --ssh-source "$ssh_source"

if [ -n "${SCT_BINARY:-}" ]; then
  source_args=(--binary "$SCT_BINARY" --commit "${SCT_REF:-unknown}")
else
  source_args=(--build "${SCT_REF:-main}")
fi
payload="$(python3 -c 'import sys; sys.path.insert(0, "infra/gcp"); import gcp; print(gcp.MAX_UDP_PAYLOAD)')"
# The receiver accepts jumbo packets in every run; the sender uses them only in the mtu= variants,
# so plain "sct" shows the default (1452-byte packets) on the same path.
# 256 MiB flow-control window per connection: the default 64 MiB caps one lane near 6 Gbit/s at
# 85 ms. The receiver's window applies to every sender variant; the sender's own only to win=.
recv_env="SCT_MAX_UDP_PAYLOAD=$payload SCT_CONN_WINDOW_MB=256${RECEIVER_ENV:+ $RECEIVER_ENV}"
failed=0
n="$(field 'len(s)')"
for i in $(seq 1 $((n - 1))); do
  region="$(field "s[$i]['region']")"
  echo "== $FROM -> $region over the private network"
  python3 infra/bench/bench.py --key "$work/key" "${source_args[@]}" \
    --sender "$user@$(field "s[0]['ip']")" --receiver "$user@$(field "s[$i]['ip']")" \
    --sender-data-addr "$(field "s[0]['internal_ip']")" --receiver-data-addr "$(field "s[$i]['internal_ip']")" \
    --tmpfs-gb "${TMPFS_GB:-10}" --receiver-env "$recv_env" \
    --sct-variants "${SCT_VARIANTS:-sci/mtu=$payload/win=256 sci/mtu=$payload/lanes=4/win=256}" \
    --udp-ladder "${UDP_LADDER:-1000,3000,6000/l8000}" --udp-mbit 1000 \
    --tcp-parallel "${TCP_PARALLEL:-8}" --seconds "${SECONDS_PER_TEST:-3}" \
    --sizes "${SIZES:-1000,4000}" --repeats "${REPEATS:-2}" --skip-failing \
    ${PROBE_ONLY:+--probe-only} \
    --out "$out/$FROM-$region" \
    --provider "Google Cloud $(field "s[0]['machine_type']"), internal network MTU 8896" \
    --sender-location "$FROM ($(field "s[0]['zone']"))" \
    --receiver-location "$region ($(field "s[$i]['zone']"))" || failed=1
done
collect_cost
exit "$failed"
