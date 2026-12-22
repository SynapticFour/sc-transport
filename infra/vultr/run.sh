#!/usr/bin/env bash
# One command: create servers at Vultr, benchmark sct against rsync and TCP, delete the servers.
# The servers are deleted on success, on failure and on Ctrl-C.
#
#   export VULTR_API_KEY=...
#   bash infra/vultr/run.sh --dry-run            # prices and availability, creates nothing
#   FROM=fra TO=jnb,sgp bash infra/vultr/run.sh
#   MODE=campaign TTL_HOURS=5 bash infra/vultr/run.sh   # netem campaign, one server, 1-3 h
#
# Env: FROM (fra), TO (jnb, comma separated), SIZES (100,1000 MB), REPEATS (3), TTL_HOURS (3),
#   SCT_VARIANTS (extra sct congestion controllers, e.g. "bbr cubic sci/cwnd=1.0"),
#   NETEM (tc netem spec on the sender during all transfers, e.g. "loss 1%"),
#   NETEM_SET (several netem conditions, ';' separated, each a full pass over all receivers on
#      the same servers, e.g. "none;loss 0.1%;loss 1%"; "none" = no netem; overrides NETEM),
#   RECEIVER_ENV (environment for sct recv, e.g. SCT_CONN_WINDOW_MB=256),
#   TCP_PARALLEL (also send each file over N TCP and N TLS connections, e.g. 8 or 4,8),
#   UDP_LADDER (UDP rates in Mbit/s for a loss ladder, e.g. 300,500,700,900),
#   PROBE_ONLY (1 = path probes and TCP in memory only, no file transfers),
#   SENDER_QDISC (tc qdisc on the sender for all transfers, e.g. fq),
#   RECEIVER_RPS (1 = Receive Packet Steering over all CPUs on the receiver),
#   METAL (1 = bare metal servers, no hypervisor; set PLANS to bare metal plans),
#   PLANS (Vultr plans in order of preference, e.g. vhf-4c-16gb; default in vultr.py),
#   SKIP_FAILING (1 by default: a tool that fails in run 1 is skipped later; 0 to keep trying),
#      MAX_USD (1), SCT_BINARY (Linux binary; without it the sender builds SCT_REF), SCT_REF (main),
#      OUT (wan-results/<time>)
# Needs python3 and ssh. Region codes: https://api.vultr.com/v2/regions
set -euo pipefail
cd "$(dirname "$0")/../.."

MODE="${MODE:-wan}" FROM="${FROM:-fra}" TO="${TO:-jnb}" SIZES="${SIZES:-100,1000}" REPEATS="${REPEATS:-3}"
case "$MODE" in
  wan) ;;
  campaign) TO="" ;;
  *) echo "MODE must be wan or campaign" >&2; exit 2 ;;
esac
common=(--from "$FROM" --to "$TO" --ttl "${TTL_HOURS:-3}" --max-usd "${MAX_USD:-1}")
# PLANS: Vultr plans in order of preference for all servers (default in vultr.py), e.g. vhf-4c-16gb.
[ -n "${PLANS:-}" ] && common+=(--plans "$PLANS")
# METAL=1: bare metal servers (PLANS then names bare metal plans, e.g. vbm-4c-32gb).
[ -n "${METAL:-}" ] && common+=(--metal)
python3 infra/vultr/vultr.py plan "${common[@]}"
[ "${1:-}" = "--dry-run" ] && exit 0

work="$(mktemp -d)"
state="$work/state.json"
out="${OUT:-wan-results/$(date -u +%Y%m%dT%H%M%SZ)}"
finish() {
  local rc=$?
  trap - EXIT INT TERM
  if [ "$rc" -ne 0 ] && [ -f "$state" ]; then
    echo "== diagnostics before teardown (exit $rc)"
    python3 infra/vultr/vultr.py inspect --state "$state" || true
    for ip in $(python3 -c 'import json,sys; print(" ".join(s.get("ip","") for s in json.load(open(sys.argv[1]))["servers"]))' "$state"); do
      if timeout 8 bash -c "exec 3<>/dev/tcp/$ip/22" 2>/dev/null; then echo "tcp/22 open on a server"
      else echo "tcp/22 not reachable on a server"; fi
    done
  fi
  if [ -f "$state" ]; then
    python3 infra/vultr/vultr.py down --state "$state" || {
      echo "Servers may still be running and cost money. State: $state" >&2; exit 1; }
  fi
  rm -rf "$work"
}
trap finish EXIT
trap 'exit 130' INT TERM

ssh-keygen -q -t ed25519 -N "" -C sct-bench -f "$work/key"
run_tag="${RUN_TAG:-run-$(date -u +%s)}"

field() { python3 -c 'import json,sys; s=json.load(open(sys.argv[1]))["servers"]; print(eval(sys.argv[2],{"s":s}))' "$state" "$1"; }

# True when TCP 22 answers on every server within $1 seconds.
all_reachable() {
  local deadline=$((SECONDS + $1)) ip
  for ip in $(field '" ".join(x["ip"] for x in s)'); do
    until timeout 5 bash -c "exec 3<>/dev/tcp/$ip/22" 2>/dev/null; do
      [ "$SECONDS" -lt "$deadline" ] || return 1
      sleep 5
    done
  done
}

# About 1 in 3 fresh Vultr servers so far (2026-12-19/20) never answered on port 22,
# although status, power, firewall rule and OS were fine. Replace the set once.
for attempt in 1 2; do
  python3 infra/vultr/vultr.py up "${common[@]}" --key "$work/key.pub" --state "$state" \
    --run "$run_tag-$attempt"
  if all_reachable 420; then
    break
  fi
  echo "== port 22 not reachable on a server after 7 minutes (attempt $attempt)"
  python3 infra/vultr/vultr.py inspect --state "$state" || true
  python3 infra/vultr/vultr.py down --state "$state"
  rm -f "$state"
  [ "$attempt" -lt 2 ] || { echo "giving up: no SSH on fresh servers twice" >&2; exit 1; }
done

if [ "$MODE" = campaign ]; then
  export SCT_STATE="$work/wan.env" SCT_SSH_KEY="$work/key" PROVIDER=vultr SENDER_LOCATION="$FROM"
  sender="$(field "s[0]['ip']")"
  for _ in $(seq 60); do
    ssh -i "$work/key" -o StrictHostKeyChecking=accept-new -o UserKnownHostsFile=/tmp/sct-wan-known-hosts \
      -o BatchMode=yes -o ConnectTimeout=10 "root@$sender" true 2>/dev/null && break
    sleep 5
  done
  bash infra/linux/hosts.sh "root@$sender"
  bash infra/linux/run_test.sh --campaign-only
  exit
fi

if [ -n "${SCT_BINARY:-}" ]; then
  source_args=(--binary "$SCT_BINARY" --commit "${SCT_REF:-unknown}")
else
  source_args=(--build "${SCT_REF:-main}")
fi
failed=0
skip_args=()
[ "${SKIP_FAILING:-1}" = 1 ] && skip_args=(--skip-failing)
n="$(field 'len(s)')"
IFS=';' read -r -a conditions <<< "${NETEM_SET:-${NETEM:-none}}"
for cond in "${conditions[@]}"; do
  cond="$(echo "$cond" | xargs)"
  netem="$cond"; [ "$cond" = none ] && netem=""
  tag=""; [ -n "$netem" ] && tag="-$(echo "$netem" | tr -c 'A-Za-z0-9.' '_' | sed 's/_*$//')"
  for i in $(seq 1 $((n - 1))); do
    region="$(field "s[$i]['region']")"
    echo "== condition: ${cond} -> $region"
    python3 infra/bench/bench.py --key "$work/key" "${source_args[@]}" \
      --sender "root@$(field "s[0]['ip']")" --receiver "root@$(field "s[$i]['ip']")" \
      --sizes "$SIZES" --repeats "$REPEATS" --out "$out/$FROM-$region$tag" \
      --sct-variants "${SCT_VARIANTS:-}" --netem "$netem" --udp-ladder "${UDP_LADDER:-}" \
      --tcp-parallel "${TCP_PARALLEL:-}" \
      --receiver-env "${RECEIVER_ENV:-}" \
      ${PROBE_ONLY:+--probe-only} ${RECEIVER_RPS:+--receiver-rps} --sender-qdisc "${SENDER_QDISC:-}" \
      "${skip_args[@]}" \
      --provider "Vultr $(field "s[0]['plan']")" \
      --sender-location "$(field "s[0]['city']")" --receiver-location "$(field "s[$i]['city']")" || failed=1
  done
done
exit "$failed"
