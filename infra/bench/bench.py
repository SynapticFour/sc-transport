#!/usr/bin/env python3
"""Compare sct with rsync, TCP and TLS file transfers and plain TCP between two Linux hosts over SSH.

Runs on your machine or a CI runner and drives both hosts. Needs only Python 3.9+ and ssh/scp.

  python3 infra/bench/bench.py --sender root@A --receiver root@B --build main
  python3 infra/bench/bench.py --sender root@A --receiver root@B --binary target/release/sct

The hosts need Debian/Ubuntu and root or passwordless sudo. Data flows sender -> receiver on
UDP 9410 (sct), TCP 22 (rsync), TCP 9411 (tcp-file, tls-file) and TCP+UDP 5201 (iperf3).

Like for like: every file tool moves the same random file from disk to disk, and its clock
stops only when the receiver has the whole file (sct waits for the receiver's final ack,
rsync for the remote side, socat for the receiver to close). Checksums are compared after
the clock stops. CPU use on both hosts is recorded per transfer, and sct's QUIC counters
(RTT, losses, congestion window, datagrams per send call) come from `sct send --json`. If ufw is active, rules for the peer
are added and removed again; a provider firewall you must open yourself.
Results: results.csv, summary.md and environment.json in --out. They contain no IP addresses.
"""
from __future__ import annotations

import argparse
import csv
import datetime
import json
import os
import shlex
import statistics
import re
import subprocess
import sys
import tempfile
import time

SCT_PORT = 9410
FILE_PORT = 9411
IPERF_PORT = 5201
DIR = "sct-bench"  # in the SSH user's home on both hosts
KEY_MARK = "sct-bench-temporary"
FILE_TOOLS = ["sct", "tls-file", "tcp-file", "rsync"]
TOOLS = FILE_TOOLS + ["tcp-cubic-1", "tcp-cubic-8", "tcp-bbr-1"]
# Extra sct runs with another congestion controller or other SciBBR gains (--sct-variants):
# tool name -> environment for `sct send` (see congestion_factory_from_env in sct-core).
SCT_VARIANTS = {}
NETEM_DEV = "dev=$(ip -o route get 1.1.1.1 | awk '{for (i = 1; i < NF; i++) if ($i == \"dev\") print $(i + 1)}')"
GAIN_ENV = {"cwnd": "SCT_CC_CWND_GAIN", "startup": "SCT_CC_STARTUP_GAIN", "drain": "SCT_CC_DRAIN_GAIN",
            "loss": "SCT_CC_LOSS_THRESH", "beta": "SCT_CC_LOSS_BETA"}


def parse_variants(spec):
    """'bbr cubic sci/cwnd=1.0 sci/nogso sci/lanes=4' -> {'sct-bbr': 'SCT_CC=bbr', ...,
    'sct-sci-cwnd1.0': 'SCT_CC=sci SCT_CC_CWND_GAIN=1.0', 'sct-sci-nogso': 'SCT_CC=sci SCT_GSO=0'}"""
    out = {}
    for token in spec.split():
        cc, *gains = token.split("/")
        if cc not in ("sci", "bbr", "cubic", "newreno"):
            raise SystemExit(f"--sct-variants: unknown controller {cc!r}")
        env = [f"SCT_CC={cc}"]
        name = f"sct-{cc}"
        for g in gains:
            if g.startswith(("par=", "chunk=")):
                # Streams in flight per lane (SCT_PARALLEL) / chunk size in MiB (SCT_CHUNK_MB).
                key, _, val = g.partition("=")
                n = int(val)
                if not 1 <= n <= (1024 if key == "par" else 64):
                    raise SystemExit(f"--sct-variants: {g!r} out of range")
                env.append(f"{'SCT_PARALLEL' if key == 'par' else 'SCT_CHUNK_MB'}={n}")
                name += f"-{key}{n}"
                continue
            if g.startswith("lanes="):
                # Spread the chunks over N QUIC connections, each its own UDP flow (SCT_LANES).
                n = int(g.split("=", 1)[1])
                if not 1 <= n <= 64:
                    raise SystemExit(f"--sct-variants: {g!r} (lanes 1-64)")
                env.append(f"SCT_LANES={n}")
                name += f"-lanes{n}"
                continue
            if g.startswith("ack="):
                # Ask the receiver to ACK every N packets (QUIC ACK frequency, SCT_ACK_FREQ).
                n = int(g.split("=", 1)[1])
                if not 1 <= n <= 1000:
                    raise SystemExit(f"--sct-variants: {g!r} out of range")
                env.append(f"SCT_ACK_FREQ={n}")
                name += f"-ack{n}"
                continue
            if g.startswith(("win=", "swin=")):
                # Sender-side flow-control windows in MiB (SCT_CONN_WINDOW_MB / SCT_STREAM_WINDOW_MB).
                key, _, val = g.partition("=")
                n = int(val)
                if not 1 <= n <= 2048:
                    raise SystemExit(f"--sct-variants: {g!r} out of range")
                env.append(f"{'SCT_CONN_WINDOW_MB' if key == 'win' else 'SCT_STREAM_WINDOW_MB'}={n}")
                name += f"-{key}{n}"
                continue
            if g.startswith("mtu="):
                # Largest UDP payload (SCT_MAX_UDP_PAYLOAD). The receiver must allow it too:
                # --receiver-env SCT_MAX_UDP_PAYLOAD=N.
                n = int(g.split("=", 1)[1])
                if not 1200 <= n <= 65527:
                    raise SystemExit(f"--sct-variants: {g!r} (mtu 1200-65527)")
                env.append(f"SCT_MAX_UDP_PAYLOAD={n}")
                name += f"-mtu{n}"
                continue
            if g == "coupled":
                # One loss-aware window bound shared by all lanes (SCT_CC_COUPLED=1; needs loss=).
                env.append("SCT_CC_COUPLED=1")
                name += "-coupled"
                continue
            if g == "nogso":
                # One datagram per send call instead of GSO batches (SCT_GSO=0).
                env.append("SCT_GSO=0")
                name += "-nogso"
                continue
            key, _, val = g.partition("=")
            if key not in GAIN_ENV or not val or cc != "sci":
                raise SystemExit(f"--sct-variants: {g!r} (gains: {', '.join(GAIN_ENV)}; only for sci)")
            float(val)
            env.append(f"{GAIN_ENV[key]}={val}")
            name += f"-{key}{val}"
        out[name] = " ".join(env)
    return out
# What each tool does, so the report never compares unlike things without saying so.
KIND = {
    "sct": "file, encrypted (QUIC/TLS 1.3)", "tls-file": "file, encrypted (TCP/TLS)",
    "tcp-file": "file, plain TCP", "rsync": "file, encrypted (SSH)",
    "tcp-cubic-1": "memory, plain TCP", "tcp-cubic-8": "memory, plain TCP, 8 streams",
    "tcp-bbr-1": "memory, plain TCP",
}


def kind(tool):
    if tool in SCT_VARIANTS:
        return f"file, encrypted (QUIC/TLS 1.3), {SCT_VARIANTS[tool]}"
    if parallel_file_tool(tool):
        base, n = parallel_file_tool(tool)
        return f"{KIND[base]}, {n} connections"
    return KIND[tool]


def parallel_file_tool(tool):
    """'tls-file-x8' -> ('tls-file', 8): one file over N TCP connections, one byte range each."""
    for base in ("tcp-file", "tls-file"):
        if tool.startswith(base + "-x") and tool[len(base) + 2:].isdigit():
            return base, int(tool[len(base) + 2:])
    return None


def log(msg):
    print(time.strftime("%H:%M:%S"), msg, flush=True)


class Host:
    def __init__(self, target, key, known_hosts):
        if "@" not in target:
            sys.exit(f"{target!r} must be user@address")
        self.target = target
        self.user, self.addr = target.split("@", 1)
        # Address the other host uses for test traffic; differs from the SSH address where the
        # hosts talk over a private network (Google Cloud VPC with jumbo frames).
        self.data_addr = self.addr
        self.opts = [
            "-o", "StrictHostKeyChecking=accept-new", "-o", f"UserKnownHostsFile={known_hosts}",
            "-o", "ConnectTimeout=15", "-o", "ServerAliveInterval=20", "-o", "BatchMode=yes",
            "-o", "LogLevel=ERROR",
        ]
        if key:
            self.opts += ["-i", key, "-o", "IdentitiesOnly=yes"]

    # ssh exit 255 with one of these means the connection was never set up, so the script did
    # not run and repeating it is safe. Fresh servers restart sshd once during first boot.
    SETUP_ERRORS = ("banner exchange", "kex_exchange_identification", "Connection refused",
                    "Connection timed out", "Connection reset", "Connection closed by remote host")

    def run(self, script, check=True, timeout=900, attempts=6):
        """Runs a bash script on the host and returns its stdout."""
        for attempt in range(attempts):
            p = subprocess.run(
                ["ssh", *self.opts, self.target, "bash -s"],
                input="set -euo pipefail\n" + script, text=True, capture_output=True, timeout=timeout,
            )
            if p.returncode == 255 and any(e in p.stderr for e in self.SETUP_ERRORS) and attempt < attempts - 1:
                time.sleep(10)
                continue
            break
        if check and p.returncode != 0:
            raise RuntimeError(f"remote command failed ({p.returncode}): {p.stderr.strip()[-800:]}")
        return p.stdout.strip()

    def sudo(self, script, **kw):
        if self.user == "root":
            return self.run(script, **kw)
        return self.run(f"sudo -n bash -c {shlex.quote('set -euo pipefail; ' + script)}", **kw)

    def _scp(self, src, dst, attempts=4):
        # A dropped SSH connection ("scp: Connection closed") ended a rehearsal run in the
        # fourth pass on the same servers; retry like `run` does instead of losing the pass.
        # Logs are public: no addresses in the messages.
        def masked(text):
            return re.sub(r"\d+\.\d+\.\d+\.\d+|[0-9a-fA-F:]{6,}:[0-9a-fA-F:]+", "<addr>", text.strip())
        for attempt in range(attempts):
            p = subprocess.run(["scp", "-q", *self.opts, src, dst], capture_output=True, text=True)
            if p.returncode == 0:
                return
            if attempt < attempts - 1:
                log(f"scp failed ({p.returncode}: {masked(p.stderr)[-200:]}), retrying")
                time.sleep(10)
        raise RuntimeError(f"scp failed ({p.returncode}): {masked(p.stderr)[-800:]}")

    def copy_to(self, local, remote):
        self._scp(local, f"{self.target}:{remote}")

    def copy_from(self, remote, local):
        self._scp(f"{self.target}:{remote}", local)

    def wait_ssh(self, minutes=float(os.environ.get("SCT_BENCH_SSH_WAIT_MIN", "10"))):
        end = time.time() + minutes * 60
        while True:
            try:
                self.run("true", timeout=30)
                return
            except (RuntimeError, subprocess.TimeoutExpired) as err:
                if time.time() > end:
                    raise RuntimeError(f"no SSH access: {err}")
                time.sleep(5)


def prepare(host, peer):
    """Packages, UDP buffers and BBR. The sysctls are gone after a reboot."""
    host.sudo(
        "command -v cloud-init >/dev/null && timeout 600 cloud-init status --wait >/dev/null 2>&1 || true; "
        "export DEBIAN_FRONTEND=noninteractive; "
        "command -v iperf3 >/dev/null && command -v rsync >/dev/null && command -v socat >/dev/null || { "
        "apt-get -o Acquire::Retries=5 -o DPkg::Lock::Timeout=600 update -qq; "
        "apt-get -o Acquire::Retries=5 -o DPkg::Lock::Timeout=600 install -y -qq iperf3 rsync socat openssl iputils-ping >/dev/null; }; "
        "sysctl -qw net.core.rmem_max=33554432 net.core.wmem_max=33554432 || true; "
        "modprobe tcp_bbr 2>/dev/null || true; "
        "if command -v ufw >/dev/null && ufw status | grep -q 'Status: active'; then "
        f"ufw allow from {peer.data_addr} comment {KEY_MARK} >/dev/null; fi"
    )
    host.sudo(f"mountpoint -q ~{host.user}/{DIR} && umount ~{host.user}/{DIR} || true")
    host.run(f"rm -rf ~/{DIR}; mkdir -p ~/{DIR}/in")
    if TMPFS_GB:
        # Files in memory: a cloud VM's small boot disk writes ~1 Gbit/s and would be the limit.
        host.sudo(f"mount -t tmpfs -o size={TMPFS_GB}G,mode=0755 sct-bench ~{host.user}/{DIR} && "
                  f"mkdir -p ~{host.user}/{DIR}/in && chown -R {host.user}: ~{host.user}/{DIR}")


def build_on(host, ref):
    log(f"building sct at {ref} on the sender (about 10 minutes)")
    host.sudo(
        "export DEBIAN_FRONTEND=noninteractive; apt-get -o Acquire::Retries=5 -o DPkg::Lock::Timeout=600 update -qq; "
        "apt-get -o Acquire::Retries=5 -o DPkg::Lock::Timeout=600 install -y -qq build-essential git curl pkg-config >/dev/null"
    )
    host.run(
        "command -v ~/.cargo/bin/cargo >/dev/null || "
        "curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal >/dev/null 2>&1\n"
        "[ -d ~/sct-src ] || git clone -q https://github.com/SynapticFour/sc-transport ~/sct-src\n"
        f"cd ~/sct-src && git fetch -q origin && git checkout -q --detach {shlex.quote(ref)} 2>/dev/null "
        f"|| git checkout -q --detach origin/{shlex.quote(ref)}\n"
        "~/.cargo/bin/cargo build --release -q -p sct-cli",
        timeout=3600,
    )
    commit = host.run("git -C ~/sct-src rev-parse HEAD")
    local = os.path.join(tempfile.mkdtemp(), "sct")
    host.copy_from("sct-src/target/release/sct", local)
    return local, commit


def timed(sender, command, timeout):
    """Wall time in seconds of a command, measured on the sender."""
    out = sender.run(
        f"cd ~/{DIR}; s=$(date +%s%N); timeout {timeout} {command} >cmd.log 2>&1 "
        "|| { echo \"exit $?: $(tail -c 300 cmd.log)\" >&2; exit 1; }; "
        "echo $(( $(date +%s%N) - s ))",
        timeout=timeout + 60,
    )
    return int(out.splitlines()[-1]) / 1e9


def iperf(sender, receiver, extra):
    out = sender.run(
        f"timeout 60 iperf3 -J -c {receiver.data_addr} -p {IPERF_PORT} {extra}", check=False, timeout=90
    )
    try:
        data = json.loads(out)
    except ValueError:
        raise RuntimeError("iperf3 gave no result")
    if "error" in data:
        raise RuntimeError(f"iperf3: {data['error']}")
    return data["end"]


TMPFS_GB = 0  # --tmpfs-gb: work directory in memory
SCT_ENV = ""  # --sct-env: environment for every sct on both hosts
RECEIVER_ENV = ""  # --receiver-env: environment for `sct recv` (e.g. SCT_CONN_WINDOW_MB=256)


def start_receiver(receiver):
    both = " ".join(e for e in (SCT_ENV, RECEIVER_ENV) if e)
    env = f"env {both} " if both else ""
    receiver.run(
        f"cd ~/{DIR}; pkill -f '[s]ct-bench/sct recv' || true; pkill -f '[i]perf3 -s -p {IPERF_PORT}' || true; sleep 0.3\n"
        f"nohup {env}~/{DIR}/sct recv --port {SCT_PORT} --output-dir in --daemon >recv.log 2>&1 </dev/null &\n"
        f"nohup iperf3 -s -p {IPERF_PORT} >iperf.log 2>&1 </dev/null &\n"
        "[ -f tls.pem ] || { openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:prime256v1 -nodes "
        "-subj /CN=sct-bench -days 2 -keyout tls.key -out tls.crt 2>/dev/null && cat tls.key tls.crt > tls.pem; }\n"
        "sleep 1; pgrep -f '[s]ct-bench/sct recv' >/dev/null || { cat recv.log >&2; exit 1; }"
    )


# Kernel counters read before and after each transfer, from /proc/net/snmp. UDP RcvbufErrors
# are datagrams the receiver's kernel dropped because the socket buffer was full: loss the
# sender sees, caused on the host, not in the network. TCP RetransSegs show the TCP tools' loss.
SNMP = (("Udp", "InDatagrams"), ("Udp", "RcvbufErrors"), ("Udp", "SndbufErrors"), ("Udp", "InErrors"),
        ("Udp", "OutDatagrams"), ("Tcp", "RetransSegs"), ("Tcp", "OutSegs"),
        ("Dev", "QdiscDrops"), ("Dev", "TxDropped"), ("Dev", "RxDropped"))
# Drops before the wire: packets the sender's qdisc dropped (`tc -s qdisc`, all qdiscs of the
# default-route device) and the NIC's tx/rx drop counters. A burst larger than the queue is lost
# here, not in the network.
# Optional: hosts without iproute2 (the CI selftest container) report no device counters.
DEV_COUNTERS = (
    "if command -v ip >/dev/null && command -v tc >/dev/null; then "
    f"{NETEM_DEV}; "
    "q=$(tc -s qdisc show dev \"$dev\" | awk '/dropped/ {for (i = 1; i < NF; i++) if ($i == \"dropped\") {v = $(i + 1); sub(\",\", \"\", v); s += v}} END {print s + 0}'); "
    "echo \"Dev: $q $(cat /sys/class/net/$dev/statistics/tx_dropped) $(cat /sys/class/net/$dev/statistics/rx_dropped)\"; "
    "else echo NoDev; fi"
)


def percpu_snapshot(host):
    """{cpu: (busy jiffies, total jiffies, softirq jiffies)} from /proc/stat."""
    out = {}
    for line in host.run("grep -E '^cpu[0-9]+ ' /proc/stat", check=False).splitlines():
        f = line.split()
        v = [int(x) for x in f[1:]]
        idle = v[3] + (v[4] if len(v) > 4 else 0)
        out[f[0]] = (sum(v) - idle, sum(v), v[6] if len(v) > 6 else 0)
    return out


def busiest_cpu(before, after):
    """(highest busy share of one CPU, highest softirq share of one CPU) between two snapshots."""
    busy, soft = [], []
    for cpu, (b1, t1, s1) in after.items():
        b0, t0, s0 = before.get(cpu, (b1, t1, s1))
        if t1 > t0:
            busy.append((b1 - b0) / (t1 - t0))
            soft.append((s1 - s0) / (t1 - t0))
    return (round(max(busy), 2), round(max(soft), 2)) if busy else (None, None)


def cpu_snapshot(host):
    """(busy jiffies, total jiffies, cpus, {snmp counter: value})."""
    lines = host.run("head -1 /proc/stat; nproc; grep -E '^(Udp|Tcp):' /proc/net/snmp; " + DEV_COUNTERS).splitlines()
    first, cpus, snmp, dev = lines[0], lines[1], lines[2:-1], lines[-1]
    v = [int(x) for x in first.split()[1:]]
    idle = v[3] + (v[4] if len(v) > 4 else 0)
    counters = {}
    for head, vals in zip(snmp[0::2], snmp[1::2]):
        proto = head.split(":")[0]
        for k, x in zip(head.split()[1:], vals.split()[1:]):
            counters[(proto, k)] = int(x)
    if dev.startswith("Dev:"):
        for k, x in zip(("QdiscDrops", "TxDropped", "RxDropped"), dev.split()[1:]):
            counters[("Dev", k)] = int(x)
    return sum(v) - idle, sum(v), int(cpus), counters


# Per-thread CPU of the long-running `sct recv` on the receiver: one line "uptime_s", then
# "tid comm jiffies" per thread (utime + stime; comm may hold spaces, so it is cut at ") ").
RECV_THREADS = (
    "p=$(pgrep -of '[s]ct-bench/sct recv' || true); awk '{print $1}' /proc/uptime; "
    "[ -n \"$p\" ] || exit 0; for t in /proc/$p/task/*; do "
    "[ -r \"$t/stat\" ] || continue; s=$(cat \"$t/stat\" 2>/dev/null) || continue; "
    "c=$(cat \"$t/comm\" 2>/dev/null | tr ' ' _); r=${s##*) }; set -- $r; "
    "echo \"${t##*/} $c $((${12} + ${13}))\"; done"
)


def thread_snapshot(host):
    """(uptime seconds, {(tid, comm): jiffies}) for the receiver's sct threads."""
    lines = host.run(RECV_THREADS, check=False).splitlines()
    if not lines:
        return None
    threads = {}
    for line in lines[1:]:
        parts = line.split()
        if len(parts) == 3:
            threads[(parts[0], parts[1])] = int(parts[2])
    return float(lines[0]), threads


def busiest_thread(before, after, clk_tck=100):
    """(share of one core used by the busiest receiver thread, its name, threads > 5 %)."""
    if not before or not after or after[0] <= before[0]:
        return None, "", 0
    wall = (after[0] - before[0]) * clk_tck
    use = {k: (v - before[1].get(k, 0)) / wall for k, v in after[1].items()}
    if not use:
        return None, "", 0
    (tid, comm), top = max(use.items(), key=lambda kv: kv[1])
    return round(top, 2), comm, sum(1 for v in use.values() if v > 0.05)


def snmp_delta(before, after):
    return {f"{proto.lower()}_{key}": after[3].get((proto, key), 0) - before[3].get((proto, key), 0)
            for proto, key in SNMP}


def cores_used(before, after):
    busy, total = after[0] - before[0], after[1] - before[1]
    return round(busy / total * after[2], 2) if total > 0 else None


def start_file_listener(receiver, tool, name, timeout):
    """One-shot socat listener that writes the stream to in/<name> and closes when it ends."""
    addr = f"TCP-LISTEN:{FILE_PORT},reuseaddr"
    if tool == "tls-file":
        addr = f"OPENSSL-LISTEN:{FILE_PORT},reuseaddr,cert=tls.pem,verify=0"
    receiver.run(
        f"cd ~/{DIR}; pkill -f '[s]ocat .*{FILE_PORT}' || true; "
        # -t: after the stream ends, wait for `cat` to finish before closing (default 0.5 s would
        # kill it and add a fixed delay). -b: 256 KiB blocks, not socat's 8 KiB default.
        f"nohup socat -b 262144 -t {timeout} -T {timeout} {addr} SYSTEM:'cat > in/{name}' "
        ">socat.log 2>&1 </dev/null &\n"
        # Listening check from /proc (no iproute2 needed); connecting would use up the listener.
        f"for _ in $(seq 50); do {{ cat /proc/net/tcp; cat /proc/net/tcp6 2>/dev/null || true; }} | "
        f"awk '$2 ~ /:{FILE_PORT:04X}$/ && $4 == \"0A\" {{f=1}} END {{exit !f}}' && exit 0; sleep 0.1; done; "
        "cat socat.log >&2; exit 1"
    )


def ranges(size, n):
    """n contiguous (offset, length) byte ranges covering size, 4 MiB aligned."""
    step = -(-size // n)
    step = -(-step // (4 << 20)) * (4 << 20)
    return [(o, min(step, size - o)) for o in range(0, size, step)]


def start_parallel_listeners(receiver, base, name, size, n, timeout):
    """One socat listener per range; each writes its bytes at the range's offset."""
    script = [f"cd ~/{DIR}; pkill -f '[s]ocat .*LISTEN:94' || true",
              f"rm -f in/{name}; truncate -s {size} in/{name}"]
    for i, (off, _) in enumerate(ranges(size, n)):
        port = FILE_PORT + 1 + i
        addr = f"TCP-LISTEN:{port},reuseaddr"
        if base == "tls-file":
            addr = f"OPENSSL-LISTEN:{port},reuseaddr,cert=tls.pem,verify=0"
        script.append(
            f"nohup socat -b 262144 -t {timeout} -T {timeout} {addr} "
            f"SYSTEM:'dd of=in/{name} bs=4M oflag=seek_bytes seek={off} conv=notrunc status=none' "
            f">socat{i}.log 2>&1 </dev/null &")
    ports = " ".join(f"{FILE_PORT + 1 + i:04X}" for i in range(len(ranges(size, n))))
    script.append(
        f"for _ in $(seq 80); do ok=1; for p in {ports}; do {{ cat /proc/net/tcp; cat /proc/net/tcp6 2>/dev/null || true; }} | "
        "awk -v p=\":$p$\" '$2 ~ p && $4 == \"0A\" {f=1} END {exit !f}' || ok=0; done; "
        "[ $ok = 1 ] && exit 0; sleep 0.1; done; cat socat*.log >&2; exit 1")
    receiver.run("\n".join(script))


def parallel_send_script(sender, receiver, base, name, size, n, timeout):
    """Writes par_send.sh on the sender: one socat per range, all at once, fails if any fails."""
    lines = ["pids=()"]
    for i, (off, length) in enumerate(ranges(size, n)):
        port = FILE_PORT + 1 + i
        peer = f"TCP:{receiver.data_addr}:{port}"
        if base == "tls-file":
            peer = f"OPENSSL:{receiver.data_addr}:{port},verify=0"
        lines.append(
            f"socat -b 262144 -t {timeout} "
            f"SYSTEM:'dd if={name} bs=4M iflag=skip_bytes iflag=count_bytes skip={off} count={length} status=none'!!STDOUT "
            f"{peer} & pids+=($!)")
    lines.append('rc=0; for p in "${pids[@]}"; do wait "$p" || rc=1; done; exit $rc')
    body = "\n".join(lines)
    sender.run(f"cd ~/{DIR}; cat > par_send.sh <<'PAREOF'\n{body}\nPAREOF")


def transfer(tool, sender, receiver, name, size_mb, digest, timeout, extra):
    """Moves one file and returns its goodput in Mbit/s; fills `extra` with CPU and sct counters."""
    if tool.startswith("sct"):
        cmd = f"./sct send {name} sct://{receiver.data_addr}:{SCT_PORT} --compression none --json"
        env = " ".join(e for e in (SCT_ENV, SCT_VARIANTS.get(tool, "")) if e)
        if env:
            cmd = f"env {env} {cmd}"  # timed() runs it under timeout(1)
    elif parallel_file_tool(tool):
        base, n = parallel_file_tool(tool)
        size = int(sender.run(f"cd ~/{DIR}; stat -c %s {name}"))
        start_parallel_listeners(receiver, base, name, size, n, timeout)
        parallel_send_script(sender, receiver, base, name, size, n, timeout)
        cmd = "bash par_send.sh"
    elif tool in ("tcp-file", "tls-file"):
        start_file_listener(receiver, tool, name, timeout)
        peer = f"TCP:{receiver.data_addr}:{FILE_PORT}"
        if tool == "tls-file":
            peer = f"OPENSSL:{receiver.data_addr}:{FILE_PORT},verify=0"
        # Bidirectional, so socat waits until the receiver closes after writing the last byte.
        cmd = f"socat -b 262144 -t {timeout} OPEN:{name},rdonly!!STDOUT {peer}"
    else:
        cmd = (
            "rsync --whole-file --inplace -e 'ssh -i ./key -o StrictHostKeyChecking=accept-new "
            f"-o UserKnownHostsFile=./known -o BatchMode=yes' {name} {receiver.user}@{receiver.data_addr}:{DIR}/in/{name}"
        )
    threads_before = thread_snapshot(receiver)
    percpu_before = percpu_snapshot(receiver)
    before = cpu_snapshot(sender), cpu_snapshot(receiver)
    seconds = timed(sender, cmd, timeout)
    after = cpu_snapshot(sender), cpu_snapshot(receiver)
    # A single busy CPU (often the one handling the NIC's packets in softirq) caps the host
    # long before the whole-host number shows it.
    extra["recv_max_cpu_busy"], extra["recv_max_cpu_softirq"] = busiest_cpu(percpu_before, percpu_snapshot(receiver))
    if tool.startswith("sct"):
        top, comm, busy = busiest_thread(threads_before, thread_snapshot(receiver))
        if top is not None:
            extra["recv_top_thread_core"], extra["recv_top_thread"], extra["recv_busy_threads"] = top, comm, busy
    extra["cpu_sender_cores"] = cores_used(before[0], after[0])
    extra["cpu_receiver_cores"] = cores_used(before[1], after[1])
    for side, i in (("send", 0), ("recv", 1)):
        extra.update({f"{side}_{k}": v for k, v in snmp_delta(before[i], after[i]).items()})
    if tool.startswith("sct"):
        last = sender.run(f"cd ~/{DIR}; grep '\"final\"' cmd.log | tail -1", check=False)
        try:
            extra.update({f"sct_{k}": v for k, v in json.loads(last).items() if k != "final"})
        except ValueError:
            pass
    got = receiver.run(f"cd ~/{DIR}/in; sha256sum {name} | cut -d' ' -f1; rm -f {name}")
    if got != digest:
        raise RuntimeError("content differs")
    return size_mb * 8 / seconds


def measure(args, sender, receiver, rows):
    digests = {}
    for size in ([] if args.probe_only else args.sizes):
        digests[size] = sender.run(
            f"cd ~/{DIR}; head -c {size}000000 /dev/urandom > {size}mb.bin; "
            f"sha256sum {size}mb.bin | cut -d' ' -f1"
        )

    def record(run, tool, size, fn):
        extra = {}
        try:
            mbps, error = round(fn(extra), 1), ""
        except (RuntimeError, subprocess.TimeoutExpired) as err:
            mbps, error = "", str(err).replace("\n", " ")[-200:]
            for host in (sender, receiver):
                error = error.replace(host.addr, "HOST").replace(host.data_addr, "HOST")
            start_receiver(receiver)
        rows.append({"run": run, "tool": tool, "size_mb": size, "mbit_s": mbps, "error": error, **extra})
        cpu = ""
        if extra.get("cpu_sender_cores") is not None:
            cpu = f"  cpu {extra['cpu_sender_cores']}/{extra.get('cpu_receiver_cores')} cores"
        if extra.get("recv_top_thread_core") is not None:
            cpu += f"  recv top thread {extra['recv_top_thread_core']} ({extra['recv_top_thread']})"
        if extra.get("recv_max_cpu_busy") is not None:
            cpu += f"  recv busiest CPU {extra['recv_max_cpu_busy']} (softirq {extra['recv_max_cpu_softirq']})"
        log(f"run {run} {tool:12} {size:>5} MB  {mbps or 'FAILED ' + error}{cpu}")

    # Interleaved, so a change of the path during the test hits every tool alike.
    failed_in_run1 = set()
    for run in range(1, args.repeats + 1):
        if run == 2 and args.skip_failing:
            failed_in_run1 = {(r["tool"], r["size_mb"]) for r in rows if r["run"] == 1 and r["mbit_s"] == ""}
            for tool, size in sorted(failed_in_run1):
                log(f"skipping {tool} {size} MB in later runs: it failed in run 1")
        for size in ([] if args.probe_only else args.sizes):
            for tool in FILE_TOOLS:
                if (tool, size) in failed_in_run1:
                    continue
                record(run, tool, size, lambda extra: transfer(
                    tool, sender, receiver, f"{size}mb.bin", size, digests[size], args.timeout, extra))
        for tool, extra in (("tcp-cubic-1", "-C cubic"), ("tcp-cubic-8", "-C cubic -P 8"),
                            ("tcp-bbr-1", "-C bbr")):
            record(run, tool, 0, lambda _extra: iperf(
                sender, receiver, f"-t {args.seconds} {extra}")["sum_received"]["bits_per_second"] / 1e6)


def parse_ladder_step(spec):
    """'400' -> 400 Mbit/s, 1400-byte datagrams, paced; '400/b32/l600' -> bursts of 32, 600 bytes."""
    parts = spec.split("/")
    step = {"rate": int(parts[0]), "size": 1400, "burst": 0}
    for part in parts[1:]:
        if part[:1] == "b" and part[1:].isdigit():
            step["burst"] = int(part[1:])
        elif part[:1] == "l" and part[1:].isdigit():
            step["size"] = int(part[1:])
        else:
            sys.exit(f"--udp-ladder step {spec!r}: expected RATE[/bBURST][/lBYTES]")
    return step


def path_facts(args, sender, receiver):
    ping = sender.run(f"ping -q -c 20 -i 0.2 {receiver.data_addr} | tail -1", check=False)
    facts = {"ping_avg_ms": ping.split("=")[1].split("/")[1] if "=" in ping else None}
    # Interface MTU, and whether an 8868-byte payload (jumbo frame) crosses the path unfragmented.
    facts["sender_mtu"] = sender.run(f"{NETEM_DEV}; cat /sys/class/net/$dev/mtu", check=False).strip()
    if facts["sender_mtu"].isdigit() and int(facts["sender_mtu"]) > 1500:
        jumbo = sender.run(f"ping -q -M do -s {int(facts['sender_mtu']) - 28} -c 3 -W 2 {receiver.data_addr} "
                           ">/dev/null 2>&1 && echo yes || echo no", check=False).strip()
        facts["jumbo_frames_on_path"] = jumbo == "yes"
    try:
        udp = iperf(sender, receiver, f"-u -b {args.udp_mbit}M -t 5")["sum"]
        facts["udp_offered_mbit_s"] = args.udp_mbit
        facts["udp_loss_percent"] = round(udp["lost_percent"], 2)
    except (RuntimeError, KeyError) as err:
        facts["udp_probe_error"] = str(err).replace(receiver.data_addr, "HOST")
    # UDP ceiling: offer rising rates for 10 s each and see where loss starts. One flow, then
    # four flows at the top rate, to tell a per-flow limit from a per-host one. 1400-byte
    # datagrams, about what QUIC sends.
    # A step may also set a burst ("400/b32": 32 datagrams back to back, then a pause, as GSO
    # batches leave a sender) or a datagram size ("400/l600": a packet-rate limit shows as the
    # same packets per second at any size).
    ladder = []
    steps = [(st, 1) for st in args.udp_ladder]
    if args.udp_ladder:
        steps.append(({**args.udp_ladder[-1], "burst": 0}, 4))
    for st, flows in steps:
        rate, size, burst = st["rate"], st["size"], st["burst"]
        step = {"offered_mbit_s": rate, "flows": flows, "datagram_bytes": size, "burst": burst or 1}
        try:
            shape = f"{rate // flows}M" + (f"/{burst}" if burst else "")
            end = iperf(sender, receiver, f"-u -l {size} -b {shape} -P {flows} -t 10")
            total = end["sum"]
            step["sent_mbit_s"] = round(total["bits_per_second"] / 1e6, 1)
            step["loss_percent"] = round(total["lost_percent"], 2)
            step["received_mbit_s"] = round(step["sent_mbit_s"] * (1 - step["loss_percent"] / 100), 1)
            step["jitter_ms"] = round(total.get("jitter_ms", 0), 3)
            step["kpps_sent"] = round(step["sent_mbit_s"] * 1e6 / 8 / size / 1000, 1)
        except (RuntimeError, KeyError) as err:
            step["error"] = str(err).replace(receiver.data_addr, "HOST")
        log(f"udp ladder {rate} Mbit/s x{flows} {size} B burst {burst or 1}: {step}")
        ladder.append(step)
    if ladder:
        facts["udp_ladder"] = ladder
    # Which UDP offloads the virtual NIC offers (tx-udp-segmentation: GSO done by the host).
    offloads = sender.run(
        f"{NETEM_DEV}; command -v ethtool >/dev/null && ethtool -k \"$dev\" | "
        "grep -E '^(tx-udp-segmentation|rx-gro-list|rx-udp-gro-forwarding|generic-receive-offload|tcp-segmentation-offload):' "
        "| tr -s ' ' | tr '\\n' ';' || true", check=False).strip()
    if offloads:
        facts["sender_offloads"] = offloads
    return facts


def summarize(rows, env):
    cells = {}
    for r in rows:
        cells.setdefault((r["tool"], r["size_mb"]), []).append(r)
    med = {
        k: statistics.median([r["mbit_s"] for r in v if r["mbit_s"] != ""])
        for k, v in cells.items() if any(r["mbit_s"] != "" for r in v)
    }
    lines = [
        f"# sct benchmark: {env['sender_location']} -> {env['receiver_location']}", "",
        f"{env['date_utc']}, commit `{env['commit'][:10]}`, {env['provider']}, "
        f"ping {env['path'].get('ping_avg_ms') or '?'} ms, "
        f"UDP loss at {env['path'].get('udp_offered_mbit_s', '?')} Mbit/s: "
        f"{env['path'].get('udp_loss_percent', '?')} %", "",
        *([f"CPUs: sender {env['sender'].get('cpus')} x {env['sender'].get('cpu_model') or '?'}, "
           f"receiver {env['receiver'].get('cpus')} x {env['receiver'].get('cpu_model') or '?'}", ""]
          if isinstance(env.get("sender"), dict) and isinstance(env.get("receiver"), dict) else []),
        *([f"**netem on the sender for all transfers: `{env['netem_on_sender']}`** (on top of the real path).", ""]
          if env.get("netem_on_sender") else []),
        *([f"**sender qdisc for all transfers: `{env['sender_qdisc']}`**", ""] if env.get("sender_qdisc") else []),
        *([f"Receiver disk write (dd, 2 GB, fdatasync): {env['receiver_disk_write']}", ""]
          if env.get("receiver_disk_write") else []),
        *([f"Receiver NIC rx queues: {env.get('receiver_rx_queues', '?')}"
           + (f", **RPS on {env['receiver_rps']}**" if env.get("receiver_rps") else ", RPS off"), ""]),
        "Median goodput. File rows: same random file, disk to disk, clock stops when the receiver "
        "has it all. Memory rows: iperf3, 10 s, what the path gives plain TCP. "
        "CPU: cores busy on sender/receiver during the transfer (whole host).", "",
    ]
    ladder = env["path"].get("udp_ladder") or []
    if ladder:
        lines += [
            "UDP ladder: iperf3, 10 s per step. Loss that starts at one rate and grows with it, while TCP "
            "gets more, points at a UDP limit on the path. Loss that grows with the burst points at a "
            "shallow buffer or policer; the same packets per second at every datagram size, at a packet-rate limit.", "",
            "| Offered Mbit/s | Flows | Datagram B | Burst | Sent Mbit/s | kpps | Received Mbit/s | Loss | Jitter ms |",
            "|---|---|---|---|---|---|---|---|---|",
        ]
        for st in ladder:
            head = (f"| {st['offered_mbit_s']} | {st['flows']} | {st.get('datagram_bytes', 1400)} | "
                    f"{st.get('burst', 1)} |")
            if "error" in st:
                lines.append(f"{head} failed: {st['error'][:80]} | | | | |")
            else:
                lines.append(f"{head} {st['sent_mbit_s']} | {st.get('kpps_sent', '')} | "
                             f"{st['received_mbit_s']} | {st['loss_percent']} % | {st['jitter_ms']} |")
        if env["path"].get("sender_offloads"):
            lines += ["", f"Sender NIC offloads: `{env['path']['sender_offloads']}`"]
        lines.append("")
    if not rows:
        return "\n".join(lines) + "\n"
    lines += [
        "| Tool | Kind | Size | Mbit/s | min-max | runs ok | CPU send/recv (cores) | recv busiest thread | recv busiest CPU (softirq) |",
        "|---|---|---|---|---|---|---|---|---|",
    ]
    for (tool, size), v in sorted(cells.items(), key=lambda kv: (kv[0][1] == 0, kv[0][1], TOOLS.index(kv[0][0]))):
        ok = [r["mbit_s"] for r in v if r["mbit_s"] != ""]
        shown = f"{med[(tool, size)]:.0f} | {min(ok):.0f}-{max(ok):.0f}" if ok else "failed | -"
        cs = [r.get("cpu_sender_cores") for r in v if r.get("cpu_sender_cores") is not None]
        cr = [r.get("cpu_receiver_cores") for r in v if r.get("cpu_receiver_cores") is not None]
        cpu = f"{statistics.median(cs):.2f} / {statistics.median(cr):.2f}" if cs and cr else "-"
        tt = [r["recv_top_thread_core"] for r in v if r.get("recv_top_thread_core") not in (None, "")]
        top = f"{statistics.median(tt):.2f} core" if tt else "-"
        bc = [r["recv_max_cpu_busy"] for r in v if r.get("recv_max_cpu_busy") not in (None, "")]
        bs = [r["recv_max_cpu_softirq"] for r in v if r.get("recv_max_cpu_softirq") not in (None, "")]
        top += f" | {statistics.median(bc):.2f} ({statistics.median(bs):.2f})" if bc and bs else " | -"
        lines.append(f"| {tool} | {kind(tool)} | {f'{size} MB' if size else 'stream'} | {shown} | "
                     f"{len(ok)}/{len(v)} | {cpu} | {top} |")
    lines.append("")
    for sct_tool in [t for t in TOOLS if t.startswith("sct")]:
        stats = [r for r in rows if r["tool"] == sct_tool and r.get("sct_sent_packets")]
        if not stats:
            continue
        lines += [f"{sct_tool} QUIC counters (median over its transfers):", ""]
        def m(key):
            vals = [r[key] for r in stats if isinstance(r.get(key), (int, float))]
            return statistics.median(vals) if vals else None
        sent, lost = m("sct_sent_packets"), m("sct_lost_packets")
        dg, ios = m("sct_udp_tx_datagrams"), m("sct_udp_tx_ios")
        lines += [
            f"- RTT {m('sct_rtt_ms'):.1f} ms, congestion window {m('sct_cwnd_bytes') / 1e6:.1f} MB, "
            f"MTU {m('sct_mtu'):.0f} B, parallel streams {m('sct_parallel'):.0f}",
            f"- lost packets {lost:.0f} of {sent:.0f} ({100 * lost / sent:.2f} %), "
            f"congestion events {m('sct_congestion_events'):.0f}",
            f"- UDP datagrams per send call {dg / ios:.1f} (1.0 = no GSO batching)" if ios else "- no UDP send counts",
        ]
        rb, ind = m("recv_udp_RcvbufErrors"), m("recv_udp_InDatagrams")
        sb = m("send_udp_SndbufErrors")
        if rb is not None and ind is not None:
            lines.append(
                f"- receiver kernel: {ind:.0f} UDP datagrams in (GRO may merge several), {rb:.0f} dropped for a full socket buffer "
                f"({100 * rb / max(1, ind + rb):.2f} %); sender SndbufErrors {sb:.0f}. "
                "Drops here are loss made on the host, not in the network.")
        qd, txd, rxd = m("send_dev_QdiscDrops"), m("send_dev_TxDropped"), m("recv_dev_RxDropped")
        if qd is not None:
            lines.append(
                f"- sender qdisc dropped {qd:.0f} packets, sender NIC tx_dropped {txd:.0f}, receiver NIC rx_dropped "
                f"{rxd:.0f} (loss before the wire, compare with lost packets above).")
        lines.append("")
    tcp = [r for r in rows if r["tool"] in ("tcp-file", "tls-file") and r.get("send_tcp_OutSegs")]
    if tcp:
        rs = sorted(100 * r["send_tcp_RetransSegs"] / max(1, r["send_tcp_OutSegs"]) for r in tcp)
        lines += [f"TCP file transfers: median retransmitted segments {rs[len(rs) // 2]:.2f} % "
                  "(compare with sct's loss above).", ""]
    for size in sorted({s for _, s in cells if s}):
        a = med.get(("sct", size))
        for other, label in (("tls-file", "TLS over TCP"), ("tcp-file", "plain TCP"), ("rsync", "rsync over SSH")):
            b = med.get((other, size))
            if a and b:
                lines.append(f"- {size} MB: sct reached {a / b:.2f}x the goodput of {label} (same file, disk to disk).")
    lines += ["", "Aspera was not measured. Do not quote these numbers as a comparison with it."]
    return "\n".join(lines) + "\n"


def cleanup(sender, receiver):
    for host, peer in ((sender, receiver), (receiver, sender)):
        try:
            host.run(
                f"pkill -f '[s]ct-bench/sct' || true; pkill -f '[i]perf3 -s -p {IPERF_PORT}' || true; "
                f"pkill -f '[s]ocat .*{FILE_PORT}' || true; "
                f"rm -rf ~/{DIR}/* 2>/dev/null || true; rm -rf ~/{DIR} 2>/dev/null || true; "
                f"if [ -f ~/.ssh/authorized_keys ]; then sed -i '/{KEY_MARK}$/d' ~/.ssh/authorized_keys; fi",
                check=False, timeout=60)
            host.sudo(f"mountpoint -q ~{host.user}/{DIR} && umount ~{host.user}/{DIR} && rmdir ~{host.user}/{DIR}; "
                      "true", check=False, timeout=60)
            host.sudo(f"if command -v ufw >/dev/null; then ufw delete allow from {peer.data_addr} >/dev/null 2>&1; fi",
                      check=False, timeout=60)
        except subprocess.TimeoutExpired:
            log("cleanup on a host timed out")


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--sender", required=True, help="user@address")
    p.add_argument("--receiver", required=True, help="user@address")
    p.add_argument("--key", help="SSH private key (default: your SSH agent)")
    src = p.add_mutually_exclusive_group(required=True)
    src.add_argument("--binary", help="Linux sct binary to install on both hosts")
    src.add_argument("--build", metavar="REF", help="build this git ref on the sender instead")
    p.add_argument("--commit", default="unknown", help="commit of --binary, for the report")
    p.add_argument("--sizes", default="100,1000", help="file sizes in MB (default 100,1000)")
    p.add_argument("--repeats", type=int, default=3)
    p.add_argument("--seconds", type=int, default=10, help="length of each TCP test")
    p.add_argument("--udp-mbit", type=int, default=300, help="rate of the 5 s UDP loss probe")
    p.add_argument("--timeout", type=int, default=900, help="seconds per transfer")
    p.add_argument("--udp-ladder", default="",
                   help="UDP steps for a 10 s loss ladder, RATE[/bBURST][/lBYTES], e.g. 300,500,400/b32,400/l600 (default: none)")
    p.add_argument("--receiver-env", default="",
                   help="environment for sct recv, e.g. 'SCT_CONN_WINDOW_MB=256 SCT_STREAM_WINDOW_MB=32'")
    p.add_argument("--tcp-parallel", default="",
                   help="also send each file over N TCP and N TLS connections, e.g. 8 or 4,8")
    p.add_argument("--receiver-rps", action="store_true",
                   help="enable Receive Packet Steering over all CPUs on the receiver's NIC")
    p.add_argument("--sender-qdisc", default="",
                   help="tc qdisc on the sender's default-route device for all transfers, e.g. fq (ignored with --netem)")
    p.add_argument("--skip-failing", action="store_true",
                   help="after a tool fails in run 1, skip it in later runs (saves the transfer timeouts)")
    p.add_argument("--probe-only", action="store_true",
                   help="measure the path (ping, UDP probes) and TCP in memory, but no file transfers")
    p.add_argument("--sender-data-addr", help="address the receiver uses for the sender (default: its SSH address)")
    p.add_argument("--receiver-data-addr", help="address the sender sends test traffic to (default: its SSH address)")
    p.add_argument("--sct-env", default="",
                   help="environment for sct on both hosts, e.g. 'SCT_MAX_UDP_PAYLOAD=8868'")
    p.add_argument("--tmpfs-gb", type=int, default=0,
                   help="put the work directory in a tmpfs of this size (files in memory, not on disk)")
    p.add_argument("--out", default=None)
    p.add_argument("--provider", default="own hosts")
    p.add_argument("--sender-location", default="sender")
    p.add_argument("--receiver-location", default="receiver")
    p.add_argument("--sct-variants", default="",
                   help="extra sct runs, space separated: bbr cubic newreno sci/cwnd=1.0/startup=1.5")
    p.add_argument("--netem", default="",
                   help="tc netem spec applied to the sender's outgoing interface during all transfers, "
                        "e.g. 'loss 1%%' (random loss on top of the real path)")
    args = p.parse_args()
    args.sizes = [int(s) for s in args.sizes.split(",")]
    args.udp_ladder = [parse_ladder_step(st) for st in args.udp_ladder.replace(" ", "").split(",") if st]
    args.tcp_parallel = sorted({int(n) for n in args.tcp_parallel.replace(" ", "").split(",") if n})
    if any(not 2 <= n <= 64 for n in args.tcp_parallel):
        sys.exit("--tcp-parallel: 2-64 connections")
    global RECEIVER_ENV
    if any(not re.fullmatch(r"SCT_[A-Z0-9_]+=[A-Za-z0-9._-]+", kv) for kv in args.receiver_env.split()):
        sys.exit("--receiver-env: space separated SCT_NAME=value")
    RECEIVER_ENV = args.receiver_env
    global SCT_ENV, TMPFS_GB
    if any(not re.fullmatch(r"SCT_[A-Z0-9_]+=[A-Za-z0-9._-]+", kv) for kv in args.sct_env.split()):
        sys.exit("--sct-env: space separated SCT_NAME=value")
    SCT_ENV, TMPFS_GB = args.sct_env, args.tmpfs_gb
    SCT_VARIANTS.update(parse_variants(args.sct_variants))
    FILE_TOOLS[1:1] = list(SCT_VARIANTS)
    # Fair comparison for multi-lane sct: the same file over N TCP (and TLS) connections.
    for n in args.tcp_parallel:
        FILE_TOOLS[FILE_TOOLS.index("tcp-file") + 1:FILE_TOOLS.index("tcp-file") + 1] = [f"tcp-file-x{n}"]
        FILE_TOOLS[FILE_TOOLS.index("tls-file") + 1:FILE_TOOLS.index("tls-file") + 1] = [f"tls-file-x{n}"]
    TOOLS[:] = FILE_TOOLS + [t for t in TOOLS if t not in FILE_TOOLS and not t.startswith("sct")]
    out = args.out or f"wan-results/{time.strftime('%Y%m%dT%H%M%SZ', time.gmtime())}"
    os.makedirs(out, exist_ok=True)

    with tempfile.TemporaryDirectory() as tmp:
        sender = Host(args.sender, args.key, f"{tmp}/known_hosts")
        receiver = Host(args.receiver, args.key, f"{tmp}/known_hosts")
        sender.data_addr = args.sender_data_addr or sender.addr
        receiver.data_addr = args.receiver_data_addr or receiver.addr
        rows = []
        try:
            for host, peer in ((sender, receiver), (receiver, sender)):
                host.wait_ssh()
                prepare(host, peer)
            binary, commit = (args.binary, args.commit) if args.binary else build_on(sender, args.build)
            for host in (sender, receiver):
                host.copy_to(binary, f"{DIR}/sct")
                host.run(f"chmod +x ~/{DIR}/sct && ~/{DIR}/sct --help >/dev/null")
            # rsync needs sender -> receiver SSH: a key that exists only for this run.
            pub = sender.run(f"cd ~/{DIR}; ssh-keygen -q -t ed25519 -N '' -C {KEY_MARK} -f key; cat key.pub")
            receiver.run(
                "mkdir -p ~/.ssh; chmod 700 ~/.ssh; touch ~/.ssh/authorized_keys; chmod 600 ~/.ssh/authorized_keys; "
                f"echo {shlex.quote(pub)} >> ~/.ssh/authorized_keys")
            start_receiver(receiver)
            # Disk write speed of the receiver's target directory (2 GB, flushed), so a slow disk
            # is not mistaken for a network limit.
            disk = receiver.run(
                # 2 GB on disk; 256 MB in a tmpfs, which would otherwise fill up. `|| true`: a failed
                # dd must not leave its file behind.
                f"cd ~/{DIR}/in && {{ dd if=/dev/zero of=ddtest bs=4M count={64 if TMPFS_GB else 500} "
                "conv=fdatasync 2>&1 | tail -1; } || true; rm -f ddtest",
                check=False, timeout=600).strip()
            log(f"receiver disk write: {disk}")
            facts = "uname -r; nproc; awk '/MemTotal/{print int($2/1024)}' /proc/meminfo"
            hosts = [dict(zip(("kernel", "cpus", "ram_mb"), h.run(facts).split())) for h in (sender, receiver)]
            model = "awk -F: '/^model name/ {sub(/^ +/, \"\", $2); print $2; exit}' /proc/cpuinfo"
            for h, facts_h in zip((sender, receiver), hosts):
                facts_h["cpu_model"] = h.run(model, check=False).strip()
            env = {
                "date_utc": datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%d %H:%M UTC"),
                "commit": commit, "provider": args.provider, "sender": hosts[0], "receiver": hosts[1],
                "sender_location": args.sender_location, "receiver_location": args.receiver_location,
                "sizes_mb": args.sizes, "repeats": args.repeats,
                "path": path_facts(args, sender, receiver),
                "receiver_disk_write": disk,
                "workdir": f"tmpfs {TMPFS_GB} GB" if TMPFS_GB else "disk",
                "sct_env": SCT_ENV, "private_data_path": receiver.data_addr != receiver.addr,
            }
            log(f"path: {env['path']}")
            # Receive queues of the receiver's NIC, and optionally Receive Packet Steering: the
            # kernel then spreads packet processing over all CPUs instead of the queue's one.
            rxq = receiver.run(f"{NETEM_DEV}; ls -d /sys/class/net/$dev/queues/rx-* | wc -l", check=False).strip()
            env["receiver_rx_queues"] = rxq
            log(f"receiver NIC rx queues: {rxq}")
            if args.receiver_rps:
                receiver.sudo(
                    f"{NETEM_DEV}; mask=$(printf %x $(( (1 << $(nproc)) - 1 ))); "
                    "echo 32768 > /proc/sys/net/core/rps_sock_flow_entries; "
                    "for q in /sys/class/net/$dev/queues/rx-*; do echo $mask > $q/rps_cpus; "
                    "echo 4096 > $q/rps_flow_cnt; done")
                env["receiver_rps"] = "all CPUs"
                log("receiver RPS: all CPUs")
            if args.sender_qdisc and not args.netem:
                # Queue discipline on the sender for every tool alike (e.g. "fq", "pfifo limit 10000").
                sender.run(f"{NETEM_DEV}; sudo tc qdisc replace dev \"$dev\" root {args.sender_qdisc}")
                env["sender_qdisc"] = args.sender_qdisc
                log(f"sender qdisc: {args.sender_qdisc}")
            if args.netem:
                # Random impairment on top of the real path, for every tool alike. limit: netem's
                # default queue of 1000 packets would itself drop at high rates.
                sender.run(f"{NETEM_DEV}; sudo tc qdisc replace dev \"$dev\" root netem limit 100000 {args.netem}")
                env["netem_on_sender"] = args.netem
                log(f"netem on sender: {args.netem}")
            measure(args, sender, receiver, rows)
        finally:
            if args.netem or args.sender_qdisc:
                sender.run(f"{NETEM_DEV}; sudo tc qdisc del dev \"$dev\" root", check=False)
            cleanup(sender, receiver)

    with open(f"{out}/results.csv", "w", newline="") as f:
        fields = ["run", "tool", "size_mb", "mbit_s", "error"]
        fields += sorted({k for r in rows for k in r} - set(fields))
        w = csv.DictWriter(f, fieldnames=fields)
        w.writeheader()
        w.writerows(rows)
    with open(f"{out}/environment.json", "w") as f:
        json.dump(env, f, indent=2)
    text = summarize(rows, env)
    with open(f"{out}/summary.md", "w") as f:
        f.write(text)
    print("\n" + text)
    log(f"results in {out}")
    if not any(r["tool"] == "sct" and r["mbit_s"] != "" for r in rows):
        sys.exit("no sct transfer succeeded")


if __name__ == "__main__":
    main()
