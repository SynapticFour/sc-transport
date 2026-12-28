#!/usr/bin/env bash
# Sends a 1 GiB file over loopback with the release binary. Guards two regressions that small
# test files cannot show: a hang at the end of large transfers, and memory growing with file size.
set -euo pipefail
cd "$(dirname "$0")/.."

SIZE_MIB="${SIZE_MIB:-1024}"
LIMIT_S="${LIMIT_S:-240}"
LIMIT_RSS_MB="${LIMIT_RSS_MB:-600}"

cargo build --release --quiet -p sct-cli
target_dir="$(cargo metadata --format-version=1 --no-deps | sed -n 's/.*"target_directory":"\([^"]*\)".*/\1/p')"

python3 - "$target_dir/release/sct" "$SIZE_MIB" "$LIMIT_S" "$LIMIT_RSS_MB" <<'PY'
import filecmp, os, socket, subprocess, sys, tempfile, time

sct, size, limit_s, limit_rss = sys.argv[1], int(sys.argv[2]), float(sys.argv[3]), int(sys.argv[4])


def rss_mb(proc):
    # Anonymous memory only (heap, buffers). Since the whole-file hash uses mmap (#97), total RSS
    # also counts the file's page-cache pages while hashing: ~1 GB for a 1 GiB file, reclaimable,
    # and caught or missed depending on when the 0.1 s sample lands.
    try:
        with open(f"/proc/{proc.pid}/status") as f:
            for line in f:
                if line.startswith("RssAnon:"):
                    return int(line.split()[1]) // 1024
    except OSError:
        pass
    return 0


with tempfile.TemporaryDirectory() as tmp:
    src, out = f"{tmp}/large.bin", f"{tmp}/out"
    os.mkdir(out)
    with open(src, "wb") as f:
        for _ in range(size):
            f.write(os.urandom(1 << 20))
    with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as s:
        s.bind(("127.0.0.1", 0))
        port = s.getsockname()[1]
    env = dict(os.environ, HOME=tmp)
    recv = subprocess.Popen([sct, "recv", "--port", str(port), "--output-dir", out, "--once"], env=env)
    time.sleep(1)
    start = time.time()
    send = subprocess.Popen(
        [sct, "send", src, f"sct://127.0.0.1:{port}", "--compression", "none", "--quiet"], env=env
    )
    peak = {"send": 0, "recv": 0}
    try:
        while send.poll() is None or recv.poll() is None:
            if time.time() - start > limit_s:
                sys.exit(f"FAIL: not finished after {limit_s:.0f}s")
            peak["send"] = max(peak["send"], rss_mb(send))
            peak["recv"] = max(peak["recv"], rss_mb(recv))
            time.sleep(0.1)
    finally:
        send.kill()
        recv.kill()
    elapsed = time.time() - start
    if send.returncode or recv.returncode or not filecmp.cmp(src, f"{out}/large.bin", shallow=False):
        sys.exit(f"FAIL: send={send.returncode} recv={recv.returncode} or content differs")
    print(f"{size} MiB in {elapsed:.1f}s, {size * 8.388608 / elapsed:.0f} Mbit/s, peak anonymous RSS MB {peak}")
    if max(peak.values()) > limit_rss:
        sys.exit(f"FAIL: peak memory above {limit_rss} MB")
PY
