# Bare metal benchmark plan

Goal: honest numbers for sct against TCP, measured where the hypervisor no longer limits UDP. Every claim
names the TCP it was compared with (connections, congestion control, encryption) and the conditions
(path, RTT, loss).

## What we know from VMs (Vultr, December 2026)

| Finding | Evidence |
|---|---|
| One UDP flow is capped at ~35k packets/s (~380 Mbit/s at 1400 B) | iperf3 ladder: 700 B datagrams give ~210 Mbit/s at the same packet rate; 4 flows carry 595 of 600 Mbit/s (PR #90) |
| A VM-wide cap for UDP is likely near ~1.2–1.4 Gbit/s | sct stops scaling at 8 lanes; loss rises to 15–20 % beyond (runs 50846194992, 50882736815) |
| TCP is not affected | TSO hands 64 KB segments to the host; `tx-udp-segmentation: off` on the VM NIC |
| Receiver CPU is not the limit on VMs | busiest receiver CPU ≤ 0.49, busiest sct thread ≤ 0.35 core, no socket/qdisc/NIC drops |
| Loss-reactive window bounds fail on these paths | background loss ~1 % at any rate; loss=0.02 cut goodput to 120–260 Mbit/s |
| ACK frequency 8–12 helps a lot on loopback | 975 → 1447–2234 Mbit/s (PR #95); ≥16 stalls (open bug) |

A cheaper first look without the hypervisor's UDP packet limit: two Google Cloud VMs on a private network with
jumbo frames (MTU 8896, `SCT_MAX_UDP_PAYLOAD=8868`), see [`infra/gcp`](../../infra/gcp/README.md). Its numbers are
Google's backbone, not the internet, and are reported as such.

## Candidate bottlenecks (complete list, with status)

Status: **measured** (we have numbers), **excluded** (shown not to limit), **open** (not yet measured),
**risk at 10 Gbit/s** (fine today, likely to bite on bare metal).

### Network and host

| # | Candidate | Status | How the plan covers it |
|---|---|---|---|
| N1 | Per-flow UDP packet rate on the path | measured (VM) | UDP ladder single flow vs 4/16 flows |
| N2 | VM/host-wide UDP packet rate | open (inferred) | ladder with 16 flows at 2–5 Gbit/s; lanes 1–32 |
| N3 | UDP segmentation offload (USO) / GRO | measured: off on VM | `ethtool -k` in every run; GSO on/off variant |
| N4 | Path capacity / ISP shaping | measured: ≥ 5.7 Gbit/s TCP x8 fra→ewr | TCP x1/x8 memory tests every run |
| N5 | Path loss and RTT | measured per run | ping, UDP loss, netem conditions, three receiver regions |
| N6 | NIC rx queues / softirq on one CPU | excluded on VM (4 queues, softirq ≤ 0.14) | busiest CPU + softirq column; RPS option |
| N7 | Socket buffers (rmem/wmem) | excluded (32 MiB, RcvbufErrors 0) | `/proc/net/snmp` deltas every transfer |
| N8 | qdisc / NIC tx drops | excluded (0) | device counters every transfer |
| N9 | Disk read (sender) / write (receiver) | open | dd write probe in summary; TCP-file vs memory gap |
| N10 | Page cache vs cold read | open | same file reused across tools: document; drop caches between tools is a possible variant |

### sct software path

| # | Candidate | Status | How the plan covers it |
|---|---|---|---|
| S1 | Whole-file BLAKE3 before sending and after receiving | measured: ~0.4–0.8 s per GB each on one core | **fixed (PR #97)**: mmap + all cores (BLAKE3 tree mode, same digest, protocol unchanged); the time stays in the wall clock, so it is part of every sct result |
| S2 | Per-chunk BLAKE3 + framing on one sender task | **risk at 10 Gbit/s** (~1–3 GB/s per core) | sender busiest-thread CPU; chunk size variant |
| S3 | Receiver ingest: hash + seek + write in one loop | **risk at 10 Gbit/s** | receiver busiest thread; per-lane parallel ingest if it saturates |
| S4 | quinn: one connection = one driver task (crypto, ACKs) | measured: ≤ 0.35 core at 1.2 Gbit/s | lanes spread it; busiest thread column |
| S5 | ACK processing / ACK rate | measured: large on loopback | **≥16 stall fixed (PR #97)**: window fell to 4 packets and the peer acked only on its delay timer; with `SCT_ACK_FREQ=N` the window floor is 2N+2 packets. Loopback 1 GB: ack=64 2541 vs 1775 Mbit/s. Variants ack=8/16/32 |
| S6 | Connection flow control: 64 MiB window per lane | **risk**: one lane max 64 MiB/RTT (≈6.4 Gbit/s at 80 ms, 1.8 Gbit/s at 280 ms) | `SCT_CONN_WINDOW_MB` / `SCT_STREAM_WINDOW_MB` (PR #97): bench `win=`/`swin=` for the sender and `receiver_env` for the receiver (the receiver's window is the one that limits) |
| S7 | Stream window 8 MiB, 16 streams × 4 MiB per lane | fine so far | par=64, chunk=16 variants |
| S8 | Congestion control: SciBBR overshoot, 15–20 % loss with many lanes | measured | sci vs bbr vs cubic; loss-bound variant `loss=0.02`. A FASP-style delay-based mode is deferred: the losses we measured come from policers (drops without queueing delay), which a delay signal does not see; it becomes worth building only if bare metal shows queue-driven loss |
| S9 | Lanes connect one after another (1–2 RTT each) | **fixed (PR #97)**: lanes connect concurrently, ~1 handshake for all | startup included in wall time |
| S10 | MTU 1452 (PMTU discovery), GSO batch size | open | `sct_mtu`, datagrams per send call in counters |
| S11 | Lane balancing | fixed (PR #94) | per-lane counters in `--json` |
| S12 | Small files / many files | open, not in scope of this run | separate run later |

### Measurement honesty

| # | Point | Handling |
|---|---|---|
| H1 | Same encryption | sct (QUIC/TLS 1.3) vs TLS-file over TCP; plain TCP shown separately |
| H2 | Same parallelism | sct lanes=N vs TCP/TLS over N connections (`--tcp-parallel`) |
| H3 | End to end | disk to disk, wall time of the whole command incl. connection setup and checksums; SHA-256 checked after every transfer |
| H4 | Same conditions | all tools interleaved in the same run on the same servers; medians with min–max and run count |
| H5 | No cherry-picking | every scenario of the plan reported, also where sct loses |

## Code work before the bare metal run

| # | Item | Status |
|---|---|---|
| 1 | S1 whole-file hashes | done (PR #97): parallel mmap hashing instead of a protocol change |
| 2 | S5 ACK-frequency stall ≥ 16 | done (PR #97) |
| 3 | S6 window | done as opt-in overrides (PR #97); defaults unchanged |
| 4 | S9 concurrent lane connect | done (PR #97) |
| 5 | S8 delay-based mode | deferred, see S8 |
| 6 | Rehearsal on cheap VMs with small sizes (≈ $0.10) | see "Rehearsal" below |
| 7 | S2/S3 per-chunk hashing on one task | open: watch busiest-thread CPU in stage A; parallelise only if it is the limit |

## Scenario catalogue

Servers: sender Frankfurt, receivers New Jersey (~80 ms), Singapore (~160 ms), Sydney (~280 ms), bare metal
where offered (`vbm-6c-32gb` in fra/ewr at $0.275/h each; check the others with a dry run).

Axes:

| Axis | Values | Count |
|---|---|---|
| Path (RTT) | ewr, sgp, syd | 3 |
| netem on sender | none, loss 0.1 %, loss 1 %, delay +50 ms (ewr only) | 3–4 |
| Tool | sct lanes 1/2/4/8/16/32; sct 8 lanes with bbr, cubic, ack=16, ack=32, nogso, par=64, chunk=16; sct lanes=1 win=512 (syd); TCP x1, TCP x8, TLS x1, TLS x8; rsync | 21 |
| Size | 1 GB, 10 GB | 2 |
| Path probes | UDP ladder 1/2/3/5 Gbit/s, 700 B, 16 flows; TCP x1/x8 memory, BBR | per path |

That is 3 paths × 3 conditions × 20 tools × 2 sizes = 360 cells (× 3 repeats). Too long for one run at
10 GB; the run is split into stages, each a workflow dispatch on the same plan:

| Stage | Paths | Conditions | Tools | Sizes | Estimate |
|---|---|---|---|---|---|
| A: capacity | ewr | none | all 20 + probes | 1, 10 GB | ~1.5 h |
| B: distance | sgp, syd | none | sct lanes 1/8/16, best sct variant, TCP x1/x8, TLS x1/x8 | 10 GB | ~1.5 h |
| C: loss | ewr | loss 0.1 %, 1 % | same as B | 1, 10 GB | ~1.5 h |
| D: long + loss | syd | loss 1 % | same as B | 10 GB | ~1 h |

At ~$0.55/h for two bare metal servers (more with a second receiver), the four stages cost roughly
$3–5 plus traffic. Stage A decides which sct variant goes into B–D.

## Rehearsal (22 December 2026, VMs)

Run 51019371968: three `vc2` VMs (fra → ewr, sgp), 50 MB, one repeat, `netem_set "none;loss 1%"`,
`tcp_parallel 8`, UDP ladder 300/700, `receiver_env SCT_CONN_WINDOW_MB=512` and the ten sct variants
of the catalogue. Three of four passes ran every tool (sct variants, TCP/TLS ×1 and ×8, rsync, TCP
memory tests, UDP ladder, receiver disk probe) and wrote complete results. The fourth pass lost its
SSH connection while copying the binary (`scp: Connection closed`); `scp` had no retry, unlike
remote commands. Fixed: scp retries 4×, errors without addresses. Cost: a few cents.

50 MB numbers are dominated by startup and are not results; they only show the scripts work.

## Dispatch inputs per stage

Common: `mode=wan`, `metal=true`, `plans=vbm-6c-32gb` (check the dry run first), `from=fra`,
`repeats=3`, `tcp_parallel=8`, `max_usd` = estimate + 20 %.

| Stage | to | sizes | netem_set | sct_variants | other |
|---|---|---|---|---|---|
| A | ewr | 1000,10000 | none | `sci/lanes=1 sci/lanes=2 sci/lanes=4 sci/lanes=8 sci/lanes=16 sci/lanes=32 bbr/lanes=8 cubic/lanes=8 sci/lanes=8/ack=16 sci/lanes=8/ack=32 sci/lanes=8/nogso sci/lanes=8/par=64 sci/lanes=8/chunk=16` | `udp_ladder=1000,2000,3000,5000` (each step with 1 and 4 flows), `receiver_rps=true` once as a separate pass if CPU is the limit |
| B | sgp,syd | 10000 | none | lanes 1/8/16 + best of A + `sci/lanes=1/win=512` | `receiver_env=SCT_CONN_WINDOW_MB=512` |
| C | ewr | 1000,10000 | `loss 0.1%;loss 1%` | as B | |
| D | syd | 10000 | `loss 1%` | as B | `receiver_env=SCT_CONN_WINDOW_MB=512` |

