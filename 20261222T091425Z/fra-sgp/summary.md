# sct benchmark: Frankfurt, DE -> Singapore, SG

2026-12-22 09:26 UTC, commit `a1e8fb280a`, Vultr vc2-2c-4gb, ping ? ms, UDP loss at 300 Mbit/s: 2.02 %

CPUs: sender 2 x Intel Xeon Processor (Skylake, IBRS), receiver 2 x Intel Xeon Processor (Skylake, IBRS)

Receiver disk write (dd, 2 GB, fdatasync): 2097152000 bytes (2.1 GB, 2.0 GiB) copied, 5.72457 s, 366 MB/s

Receiver NIC rx queues: 2, RPS off

Median goodput. File rows: same random file, disk to disk, clock stops when the receiver has it all. Memory rows: iperf3, 10 s, what the path gives plain TCP. CPU: cores busy on sender/receiver during the transfer (whole host).

UDP ladder: iperf3, 10 s per step. Loss that starts at one rate and grows with it, while TCP gets more, points at a UDP limit on the path. Loss that grows with the burst points at a shallow buffer or policer; the same packets per second at every datagram size, at a packet-rate limit.

| Offered Mbit/s | Flows | Datagram B | Burst | Sent Mbit/s | kpps | Received Mbit/s | Loss | Jitter ms |
|---|---|---|---|---|---|---|---|---|
| 300 | 1 | 1400 | 1 | 300.0 | 26.8 | 290.6 | 3.12 % | 0.017 |
| 700 | 1 | 1400 | 1 | 686.4 | 61.3 | 549.9 | 19.88 % | 0.012 |
| 700 | 4 | 1400 | 1 | 699.6 | 62.5 | 685.3 | 2.05 % | 0.136 |

Sender NIC offloads: `tcp-segmentation-offload: on;generic-receive-offload: on;tx-udp-segmentation: off [fixed];rx-gro-list: off;rx-udp-gro-forwarding: off;`

| Tool | Kind | Size | Mbit/s | min-max | runs ok | CPU send/recv (cores) | recv busiest thread | recv busiest CPU (softirq) |
|---|---|---|---|---|---|---|---|---|
| sct | file, encrypted (QUIC/TLS 1.3) | 50 MB | 114 | 114-114 | 1/1 | 0.20 / 0.13 | 0.02 core | 0.05 (0.01) |
| sct-sci-lanes1 | file, encrypted (QUIC/TLS 1.3), SCT_CC=sci SCT_LANES=1 | 50 MB | 110 | 110-110 | 1/1 | 0.12 / 0.14 | 0.02 core | 0.06 (0.01) |
| sct-sci-lanes8 | file, encrypted (QUIC/TLS 1.3), SCT_CC=sci SCT_LANES=8 | 50 MB | 139 | 139-139 | 1/1 | 0.19 / 0.11 | 0.02 core | 0.05 (0.01) |
| sct-bbr-lanes8 | file, encrypted (QUIC/TLS 1.3), SCT_CC=bbr SCT_LANES=8 | 50 MB | 173 | 173-173 | 1/1 | 0.14 / 0.15 | 0.02 core | 0.06 (0.01) |
| sct-cubic-lanes8 | file, encrypted (QUIC/TLS 1.3), SCT_CC=cubic SCT_LANES=8 | 50 MB | 40 | 40-40 | 1/1 | 0.13 / 0.11 | 0.02 core | 0.05 (0.01) |
| sct-sci-lanes8-ack16 | file, encrypted (QUIC/TLS 1.3), SCT_CC=sci SCT_LANES=8 SCT_ACK_FREQ=16 | 50 MB | 148 | 148-148 | 1/1 | 0.11 / 0.18 | 0.01 core | 0.08 (0.01) |
| sct-sci-lanes8-ack32 | file, encrypted (QUIC/TLS 1.3), SCT_CC=sci SCT_LANES=8 SCT_ACK_FREQ=32 | 50 MB | 154 | 154-154 | 1/1 | 0.21 / 0.11 | 0.01 core | 0.04 (0.01) |
| sct-sci-lanes8-nogso | file, encrypted (QUIC/TLS 1.3), SCT_CC=sci SCT_LANES=8 SCT_GSO=0 | 50 MB | 143 | 143-143 | 1/1 | 0.17 / 0.17 | 0.02 core | 0.08 (0.01) |
| sct-sci-lanes8-par64 | file, encrypted (QUIC/TLS 1.3), SCT_CC=sci SCT_LANES=8 SCT_PARALLEL=64 | 50 MB | 140 | 140-140 | 1/1 | 0.20 / 0.10 | 0.02 core | 0.04 (0.01) |
| sct-sci-lanes8-chunk16 | file, encrypted (QUIC/TLS 1.3), SCT_CC=sci SCT_LANES=8 SCT_CHUNK_MB=16 | 50 MB | 128 | 128-128 | 1/1 | 0.13 / 0.16 | 0.02 core | 0.07 (0.01) |
| sct-sci-lanes1-win512 | file, encrypted (QUIC/TLS 1.3), SCT_CC=sci SCT_LANES=1 SCT_CONN_WINDOW_MB=512 | 50 MB | 116 | 116-116 | 1/1 | 0.19 / 0.12 | 0.02 core | 0.05 (0.01) |
| tls-file | file, encrypted (TCP/TLS) | 50 MB | 150 | 150-150 | 1/1 | 0.07 / 0.13 | - | 0.07 (0.00) |
| tls-file-x8 | file, encrypted (TCP/TLS), 8 connections | 50 MB | 180 | 180-180 | 1/1 | 0.21 / 0.09 | - | 0.04 (0.01) |
| tcp-file | file, plain TCP | 50 MB | 181 | 181-181 | 1/1 | 0.06 / 0.12 | - | 0.06 (0.00) |
| tcp-file-x8 | file, plain TCP, 8 connections | 50 MB | 222 | 222-222 | 1/1 | 0.16 / 0.09 | - | 0.04 (0.01) |
| rsync | file, encrypted (SSH) | 50 MB | 52 | 52-52 | 1/1 | 0.08 / 0.10 | - | 0.06 (0.00) |
| tcp-cubic-1 | memory, plain TCP | stream | 973 | 973-973 | 1/1 | - | - | - |
| tcp-cubic-8 | memory, plain TCP, 8 streams | stream | 4347 | 4347-4347 | 1/1 | - | - | - |
| tcp-bbr-1 | memory, plain TCP | stream | 968 | 968-968 | 1/1 | - | - | - |

sct QUIC counters (median over its transfers):

- RTT 159.3 ms, congestion window 11.9 MB, MTU 1452 B, parallel streams 16
- lost packets 9406 of 44678 (21.05 %), congestion events 273
- UDP datagrams per send call 9.0 (1.0 = no GSO batching)
- receiver kernel: 28854 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.
- sender qdisc dropped 0 packets, sender NIC tx_dropped 0, receiver NIC rx_dropped 0 (loss before the wire, compare with lost packets above).

sct-sci-lanes1 QUIC counters (median over its transfers):

- RTT 158.9 ms, congestion window 11.2 MB, MTU 1452 B, parallel streams 16
- lost packets 12541 of 47826 (26.22 %), congestion events 394
- UDP datagrams per send call 9.0 (1.0 = no GSO batching)
- receiver kernel: 26170 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.
- sender qdisc dropped 0 packets, sender NIC tx_dropped 0, receiver NIC rx_dropped 0 (loss before the wire, compare with lost packets above).

sct-sci-lanes8 QUIC counters (median over its transfers):

- RTT 160.5 ms, congestion window 25.9 MB, MTU 1452 B, parallel streams 16
- lost packets 548 of 35948 (1.52 %), congestion events 112
- UDP datagrams per send call 6.7 (1.0 = no GSO batching)
- receiver kernel: 19471 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.
- sender qdisc dropped 0 packets, sender NIC tx_dropped 0, receiver NIC rx_dropped 0 (loss before the wire, compare with lost packets above).

sct-bbr-lanes8 QUIC counters (median over its transfers):

- RTT 161.9 ms, congestion window 49.3 MB, MTU 1452 B, parallel streams 16
- lost packets 2622 of 38306 (6.84 %), congestion events 144
- UDP datagrams per send call 7.0 (1.0 = no GSO batching)
- receiver kernel: 24114 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.
- sender qdisc dropped 0 packets, sender NIC tx_dropped 0, receiver NIC rx_dropped 0 (loss before the wire, compare with lost packets above).

sct-cubic-lanes8 QUIC counters (median over its transfers):

- RTT 153.5 ms, congestion window 4.0 MB, MTU 1452 B, parallel streams 16
- lost packets 209 of 35570 (0.59 %), congestion events 42
- UDP datagrams per send call 5.8 (1.0 = no GSO batching)
- receiver kernel: 16937 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.
- sender qdisc dropped 0 packets, sender NIC tx_dropped 0, receiver NIC rx_dropped 0 (loss before the wire, compare with lost packets above).

sct-sci-lanes8-ack16 QUIC counters (median over its transfers):

- RTT 156.2 ms, congestion window 24.6 MB, MTU 1452 B, parallel streams 16
- lost packets 521 of 35939 (1.45 %), congestion events 54
- UDP datagrams per send call 7.8 (1.0 = no GSO batching)
- receiver kernel: 16641 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.
- sender qdisc dropped 0 packets, sender NIC tx_dropped 0, receiver NIC rx_dropped 0 (loss before the wire, compare with lost packets above).

sct-sci-lanes8-ack32 QUIC counters (median over its transfers):

- RTT 153.9 ms, congestion window 24.6 MB, MTU 1452 B, parallel streams 16
- lost packets 252 of 35684 (0.71 %), congestion events 28
- UDP datagrams per send call 7.9 (1.0 = no GSO batching)
- receiver kernel: 19805 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.
- sender qdisc dropped 0 packets, sender NIC tx_dropped 0, receiver NIC rx_dropped 0 (loss before the wire, compare with lost packets above).

sct-sci-lanes8-nogso QUIC counters (median over its transfers):

- RTT 154.1 ms, congestion window 25.4 MB, MTU 1452 B, parallel streams 16
- lost packets 489 of 35872 (1.36 %), congestion events 99
- UDP datagrams per send call 1.0 (1.0 = no GSO batching)
- receiver kernel: 19656 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.
- sender qdisc dropped 0 packets, sender NIC tx_dropped 0, receiver NIC rx_dropped 0 (loss before the wire, compare with lost packets above).

sct-sci-lanes8-par64 QUIC counters (median over its transfers):

- RTT 154.8 ms, congestion window 25.4 MB, MTU 1452 B, parallel streams 64
- lost packets 535 of 35939 (1.49 %), congestion events 103
- UDP datagrams per send call 6.6 (1.0 = no GSO batching)
- receiver kernel: 23442 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.
- sender qdisc dropped 0 packets, sender NIC tx_dropped 0, receiver NIC rx_dropped 0 (loss before the wire, compare with lost packets above).

sct-sci-lanes8-chunk16 QUIC counters (median over its transfers):

- RTT 156.5 ms, congestion window 24.6 MB, MTU 1452 B, parallel streams 16
- lost packets 1445 of 36849 (3.92 %), congestion events 134
- UDP datagrams per send call 7.5 (1.0 = no GSO batching)
- receiver kernel: 22006 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.
- sender qdisc dropped 0 packets, sender NIC tx_dropped 0, receiver NIC rx_dropped 0 (loss before the wire, compare with lost packets above).

sct-sci-lanes1-win512 QUIC counters (median over its transfers):

- RTT 154.2 ms, congestion window 12.2 MB, MTU 1452 B, parallel streams 16
- lost packets 10015 of 45282 (22.12 %), congestion events 306
- UDP datagrams per send call 8.9 (1.0 = no GSO batching)
- receiver kernel: 25651 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.
- sender qdisc dropped 0 packets, sender NIC tx_dropped 0, receiver NIC rx_dropped 0 (loss before the wire, compare with lost packets above).

TCP file transfers: median retransmitted segments 0.00 % (compare with sct's loss above).

- 50 MB: sct reached 0.76x the goodput of TLS over TCP (same file, disk to disk).
- 50 MB: sct reached 0.63x the goodput of plain TCP (same file, disk to disk).
- 50 MB: sct reached 2.20x the goodput of rsync over SSH (same file, disk to disk).

Aspera was not measured. Do not quote these numbers as a comparison with it.
