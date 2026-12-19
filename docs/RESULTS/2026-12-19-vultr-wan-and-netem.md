# 2026-12-19 — First real WAN runs on Vultr, partial netem campaign

Status: measurement record. Aspera was not measured; nothing here is a comparison with it.

## Setup

| | |
| --- | --- |
| Provider | Vultr Cloud Compute, servers created per run and deleted after it |
| Sender | Frankfurt, `vc2-2c-4gb` (2 vCPU, 4 GB) |
| Receivers | Johannesburg `vhp-2c-4gb-amd` (2 vCPU, 4 GB); New Jersey `vc2-2c-4gb` |
| OS | Ubuntu 24.04 LTS, kernel 6.8.0-155-generic |
| Harness | `infra/vultr/run.sh` → `infra/bench/bench.py`, sizes 100 and 1000 MB, 3 repeats |
| sct | release binary built once on the GitHub runner; `sct send --compression none --quiet`, default parallelism |
| Commits | fra → jnb `46da57b`; campaign `b320a21`; fra → ewr `c2e7f61` |

## WAN: Frankfurt → Johannesburg

[Actions run 50479876929](https://github.com/SynapticFour/sc-transport/actions/runs/50479876929). UDP loss at 300 Mbit/s offered: 0.02 %. ICMP ping is blocked on the path.

| Tool | Size | Mbit/s (median) | min–max | Runs ok |
| --- | --- | --- | --- | --- |
| sct | 100 MB | 151 | 150–156 | 3/3 |
| rsync over SSH | 100 MB | 60 | 59–60 | 3/3 |
| sct | 1000 MB | 288 | 284–298 | 3/3 |
| rsync over SSH | 1000 MB | 25 | 20–82 | 3/3 |
| TCP cubic, 1 stream (iperf3) | memory | 403 | 400–788 | 3/3 |
| TCP BBR, 1 stream (iperf3) | memory | 784 | 780–791 | 3/3 |
| TCP cubic, 8 streams (iperf3) | memory | 4984 | 4214–5787 | 3/3 |

## WAN: Frankfurt → New Jersey

[Actions run 50513002117](https://github.com/SynapticFour/sc-transport/actions/runs/50513002117). UDP loss at 300 Mbit/s offered: 0 %.

| Tool | Size | Mbit/s (median) | min–max | Runs ok |
| --- | --- | --- | --- | --- |
| sct | 100 MB | 214 | 208–226 | 3/3 |
| rsync over SSH | 100 MB | 132 | 131–134 | 3/3 |
| sct | 1000 MB | 359 | 351–360 | 3/3 |
| rsync over SSH | 1000 MB | 187 | 187–188 | 3/3 |
| TCP cubic, 1 stream (iperf3) | memory | 1906 | 1895–2045 | 3/3 |
| TCP BBR, 1 stream (iperf3) | memory | 2025 | 1966–2084 | 3/3 |
| TCP cubic, 8 streams (iperf3) | memory | 4223 | 4161–4666 | 3/3 |

## What the WAN numbers do and do not show

- sct finished every transfer and beat rsync over SSH on both paths: about 11× at 1 GB to Johannesburg, about 1.9× to New Jersey.
- sct stayed far below a single TCP stream: about 37 % of BBR to Johannesburg and about 18 % to New Jersey.
- sct reached a similar absolute rate on both paths (288 and 359 Mbit/s at 1 GB) while TCP more than doubled on the shorter path. That points to a ceiling inside sct or the 2-vCPU hosts rather than the path. Not yet measured: CPU load during transfers.
- The comparison is not like for like. sct and rsync move a file from disk to disk with encryption and include process start, handshake and ramp-up; iperf3 measures 10 s memory to memory without encryption. A like-for-like harness (TCP and TLS file transfers, CPU load per transfer, sct internal metrics) is the next step.

## Netem campaign (partial)

[Actions run 50482075814](https://github.com/SynapticFour/sc-transport/actions/runs/50482075814), one Frankfurt server, `infra/linux/run_campaign.sh` with 3 runs. The job hit the 300-minute limit and was cancelled; the teardown step deleted the server ("no servers left"). Only run 1 got past its first two parts; the raw `campaign.tgz` was not collected, so the numbers below come from the job log.

Netem matrix, run 1 (`sct-bench netem-matrix --interface lo --profile all`):

| Profile | 16 MiB | 256 MiB | 1024 MiB |
| --- | --- | --- | --- |
| good | 603 Mbit/s | 1161 Mbit/s | 1008 Mbit/s |
| bad | 188 Mbit/s | 994 Mbit/s | 634 Mbit/s |
| very-bad | 35 Mbit/s | 601 Mbit/s | 570 Mbit/s |

All nine transfers completed with sent = received bytes.

Loss and fallback tests (`datagram_fallback_trigger` under kernel netem loss), run 1: 5 % PASS, 15 % PASS, 20 % PASS.

Not finished: the latency and throughput benches (`cargo bench --bench latency --bench throughput`) started at 11:50 UTC and did not end before the cancel at 16:32 UTC. Runs 2 and 3 and the regional profiles did not start.

Open questions before ticking any checklist item:

- The three loss tests together took about 3 seconds. Confirm that the shaping on `lo` applied to the test's traffic.
- The very-bad profile still moved 256 MiB and 1 GiB at about 600 Mbit/s. Confirm what the profile shapes (rate cap, delay, loss) and on which interface.
- Find why the benches never finished. A likely place: `throughput_quic_stream_1sub_1000events` waits on `stream.next()` without a timeout.

## Cost

About $0.21 for the day: two failed WAN attempts that were torn down (SSH not reachable; cause unknown, then an sshd restart during first boot, now retried in `bench.py`), two completed WAN runs and the 5-hour campaign.

## Checklist status

No items in `PRODUCTION-READINESS-CHECKLIST.md` section A are ticked by this record. The loss tests passed once, but reproducibility across 3 runs, the benches and the regional profiles are missing.
