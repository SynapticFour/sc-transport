#!/usr/bin/env bash
# Runs bench.py between two local containers with sshd. Checks the tooling, not performance.
# Usage: selftest.sh <linux sct binary>
set -euo pipefail
cd "$(dirname "$0")/../.."
sct="${1:?path to a Linux sct binary}"
tmp="$(mktemp -d)"
trap 'docker rm -f sct-bench-a sct-bench-b >/dev/null 2>&1 || true; rm -rf "$tmp"' EXIT

ssh-keygen -q -t ed25519 -N "" -f "$tmp/key"
cp "$tmp/key.pub" "$tmp/authorized_keys"
cat > "$tmp/Dockerfile" <<'DOCKER'
FROM ubuntu:24.04
RUN apt-get -o Acquire::Retries=5 update -qq && apt-get -o Acquire::Retries=5 install -y -qq openssh-server procps kmod >/dev/null && mkdir -p /run/sshd /root/.ssh
COPY authorized_keys /root/.ssh/authorized_keys
RUN chmod 700 /root/.ssh && chmod 600 /root/.ssh/authorized_keys
CMD ["/usr/sbin/sshd", "-D"]
DOCKER
docker build --progress=plain -t sct-bench-selftest "$tmp"
# Privileged: the run below mounts its work directory as tmpfs (--tmpfs-gb), as on Google Cloud.
for c in a b; do docker run -d --privileged --name "sct-bench-$c" sct-bench-selftest >/dev/null; done
ip() { docker inspect -f '{{range .NetworkSettings.Networks}}{{.IPAddress}}{{end}}' "sct-bench-$1"; }

python3 infra/bench/bench.py --sender "root@$(ip a)" --receiver "root@$(ip b)" --key "$tmp/key" \
  --binary "$sct" --sizes 5,50 --repeats 1 --seconds 2 --out "$tmp/out" --provider containers \
  --tcp-parallel 3 --sct-variants "sci/lanes=3/win=96/ack=16 sci/mtu=8868" --receiver-env "SCT_CONN_WINDOW_MB=96" \
  --sct-env "SCT_MAX_UDP_PAYLOAD=8868" --tmpfs-gb 1 \
  --sender-data-addr "$(ip a)" --receiver-data-addr "$(ip b)"
python3 - "$tmp/out/results.csv" <<'PY'
import csv, sys
rows = list(csv.DictReader(open(sys.argv[1])))
bad = [r for r in rows if r["error"] and r["tool"] != "tcp-bbr-1"]  # BBR depends on the host kernel
# 2 sizes x (4 file tools + TCP and TLS over 3 connections + 2 sct variants) + 3 TCP memory tests
assert len(rows) == 19 and not bad, (len(rows), bad)
files = [r for r in rows if r["size_mb"] != "0"]
assert all(r["cpu_sender_cores"] and r["cpu_receiver_cores"] for r in files), "CPU not recorded"
assert all(r["sct_sent_packets"] for r in files if r["tool"] == "sct"), "sct counters missing"
PY
python3 -c 'import json, sys; e = json.load(open(sys.argv[1])); assert e["workdir"] == "tmpfs 1 GB", e["workdir"]' \
  "$tmp/out/environment.json"
if grep -rE "$(ip a)|$(ip b)" "$tmp/out"; then echo "results contain an address" >&2; exit 1; fi
for c in a b; do
  if docker exec "sct-bench-$c" sh -c 'ls -d /root/sct-bench 2>/dev/null; grep -c sct-bench-temporary /root/.ssh/authorized_keys' | grep -v '^0$'; then
    echo "left something behind on $c" >&2; exit 1
  fi
done
echo "bench selftest: OK"
