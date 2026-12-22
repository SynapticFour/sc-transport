# sct benchmark: Frankfurt, DE -> New Jersey, US

2026-12-22 09:38 UTC, commit `a1e8fb280a`, Vultr vc2-2c-4gb, ping ? ms, UDP loss at 300 Mbit/s: 0 %

CPUs: sender 2 x Intel Xeon Processor (Skylake, IBRS), receiver 2 x Intel Xeon Processor (Skylake, IBRS)

**netem on the sender for all transfers: `loss 1%`** (on top of the real path).

Receiver disk write (dd, 2 GB, fdatasync): 2097152000 bytes (2.1 GB, 2.0 GiB) copied, 5.84504 s, 359 MB/s

Receiver NIC rx queues: 2, RPS off

Median goodput. File rows: same random file, disk to disk, clock stops when the receiver has it all. Memory rows: iperf3, 10 s, what the path gives plain TCP. CPU: cores busy on sender/receiver during the transfer (whole host).

UDP ladder: iperf3, 10 s per step. Loss that starts at one rate and grows with it, while TCP gets more, points at a UDP limit on the path. Loss that grows with the burst points at a shallow buffer or policer; the same packets per second at every datagram size, at a packet-rate limit.

| Offered Mbit/s | Flows | Datagram B | Burst | Sent Mbit/s | kpps | Received Mbit/s | Loss | Jitter ms |
|---|---|---|---|---|---|---|---|---|
| 300 | 1 | 1400 | 1 | 300.0 | 26.8 | 299.9 | 0.04 % | 0.029 |
| 700 | 1 | 1400 | 1 | 663.9 | 59.3 | 634.8 | 4.38 % | 0.268 |
| 700 | 4 | 1400 | 1 | 699.9 | 62.5 | 698.9 | 0.15 % | 0.072 |

Sender NIC offloads: `tcp-segmentation-offload: on;generic-receive-offload: on;tx-udp-segmentation: off [fixed];rx-gro-list: off;rx-udp-gro-forwarding: off;`

| Tool | Kind | Size | Mbit/s | min-max | runs ok | CPU send/recv (cores) | recv busiest thread | recv busiest CPU (softirq) |
|---|---|---|---|---|---|---|---|---|
| sct | file, encrypted (QUIC/TLS 1.3) | 50 MB | 186 | 186-186 | 1/1 | 0.16 / 0.15 | 0.03 core | 0.06 (0.01) |
| sct-sci-lanes1 | file, encrypted (QUIC/TLS 1.3), SCT_CC=sci SCT_LANES=1 | 50 MB | 176 | 176-176 | 1/1 | 0.17 / 0.14 | 0.03 core | 0.06 (0.01) |
| sct-sci-lanes8 | file, encrypted (QUIC/TLS 1.3), SCT_CC=sci SCT_LANES=8 | 50 MB | 223 | 223-223 | 1/1 | 0.25 / 0.15 | 0.02 core | 0.08 (0.01) |
| sct-bbr-lanes8 | file, encrypted (QUIC/TLS 1.3), SCT_CC=bbr SCT_LANES=8 | 50 MB | 246 | 246-246 | 1/1 | 0.17 / 0.12 | 0.02 core | 0.05 (0.01) |
| sct-cubic-lanes8 | file, encrypted (QUIC/TLS 1.3), SCT_CC=cubic SCT_LANES=8 | 50 MB | 19 | 19-19 | 1/1 | 0.07 / 0.05 | 0.02 core | 0.03 (0.00) |
| sct-sci-lanes8-ack16 | file, encrypted (QUIC/TLS 1.3), SCT_CC=sci SCT_LANES=8 SCT_ACK_FREQ=16 | 50 MB | 240 | 240-240 | 1/1 | 0.17 / 0.11 | 0.02 core | 0.05 (0.01) |
| sct-sci-lanes8-ack32 | file, encrypted (QUIC/TLS 1.3), SCT_CC=sci SCT_LANES=8 SCT_ACK_FREQ=32 | 50 MB | 249 | 249-249 | 1/1 | 0.15 / 0.12 | 0.02 core | 0.05 (0.01) |
| sct-sci-lanes8-nogso | file, encrypted (QUIC/TLS 1.3), SCT_CC=sci SCT_LANES=8 SCT_GSO=0 | 50 MB | 236 | 236-236 | 1/1 | 0.21 / 0.12 | 0.02 core | 0.05 (0.01) |
| sct-sci-lanes8-par64 | file, encrypted (QUIC/TLS 1.3), SCT_CC=sci SCT_LANES=8 SCT_PARALLEL=64 | 50 MB | 202 | 202-202 | 1/1 | 0.96 / 0.12 | 0.02 core | 0.05 (0.01) |
| sct-sci-lanes8-chunk16 | file, encrypted (QUIC/TLS 1.3), SCT_CC=sci SCT_LANES=8 SCT_CHUNK_MB=16 | 50 MB | 208 | 208-208 | 1/1 | 0.16 / 0.11 | 0.02 core | 0.05 (0.01) |
| sct-sci-lanes1-win512 | file, encrypted (QUIC/TLS 1.3), SCT_CC=sci SCT_LANES=1 SCT_CONN_WINDOW_MB=512 | 50 MB | 180 | 180-180 | 1/1 | 0.17 / 0.13 | 0.03 core | 0.05 (0.01) |
| tls-file | file, encrypted (TCP/TLS) | 50 MB | 237 | 237-237 | 1/1 | 0.09 / 0.04 | - | 0.02 (0.00) |
| tls-file-x8 | file, encrypted (TCP/TLS), 8 connections | 50 MB | 220 | 220-220 | 1/1 | 0.18 / 0.07 | - | 0.03 (0.00) |
| tcp-file | file, plain TCP | 50 MB | 235 | 235-235 | 1/1 | 0.08 / 0.03 | - | 0.02 (0.00) |
| tcp-file-x8 | file, plain TCP, 8 connections | 50 MB | 280 | 280-280 | 1/1 | 0.09 / 0.07 | - | 0.03 (0.01) |
| rsync | file, encrypted (SSH) | 50 MB | 79 | 79-79 | 1/1 | 0.11 / 0.06 | - | 0.04 (0.00) |
| tcp-cubic-1 | memory, plain TCP | stream | 2 | 2-2 | 1/1 | - | - | - |
| tcp-cubic-8 | memory, plain TCP, 8 streams | stream | 41 | 41-41 | 1/1 | - | - | - |
| tcp-bbr-1 | memory, plain TCP | stream | 665 | 665-665 | 1/1 | - | - | - |

sct QUIC counters (median over its transfers):

- RTT 83.7 ms, congestion window 9.0 MB, MTU 1452 B, parallel streams 16
- lost packets 5472 of 40748 (13.43 %), congestion events 207
- UDP datagrams per send call 9.2 (1.0 = no GSO batching)
- receiver kernel: 26459 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.
- sender qdisc dropped 0 packets, sender NIC tx_dropped 0, receiver NIC rx_dropped 0 (loss before the wire, compare with lost packets above).

sct-sci-lanes1 QUIC counters (median over its transfers):

- RTT 82.5 ms, congestion window 8.1 MB, MTU 1452 B, parallel streams 16
- lost packets 6336 of 41607 (15.23 %), congestion events 217
- UDP datagrams per send call 9.1 (1.0 = no GSO batching)
- receiver kernel: 31535 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.
- sender qdisc dropped 0 packets, sender NIC tx_dropped 0, receiver NIC rx_dropped 0 (loss before the wire, compare with lost packets above).

sct-sci-lanes8 QUIC counters (median over its transfers):

- RTT 82.2 ms, congestion window 16.9 MB, MTU 1452 B, parallel streams 16
- lost packets 2432 of 37816 (6.43 %), congestion events 240
- UDP datagrams per send call 7.5 (1.0 = no GSO batching)
- receiver kernel: 20787 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.
- sender qdisc dropped 0 packets, sender NIC tx_dropped 0, receiver NIC rx_dropped 0 (loss before the wire, compare with lost packets above).

sct-bbr-lanes8 QUIC counters (median over its transfers):

- RTT 80.9 ms, congestion window 35.1 MB, MTU 1452 B, parallel streams 16
- lost packets 1778 of 37235 (4.78 %), congestion events 233
- UDP datagrams per send call 7.1 (1.0 = no GSO batching)
- receiver kernel: 24529 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.
- sender qdisc dropped 0 packets, sender NIC tx_dropped 0, receiver NIC rx_dropped 0 (loss before the wire, compare with lost packets above).

sct-cubic-lanes8 QUIC counters (median over its transfers):

- RTT 80.7 ms, congestion window 1.2 MB, MTU 1452 B, parallel streams 16
- lost packets 448 of 35803 (1.25 %), congestion events 137
- UDP datagrams per send call 5.3 (1.0 = no GSO batching)
- receiver kernel: 21702 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.
- sender qdisc dropped 0 packets, sender NIC tx_dropped 0, receiver NIC rx_dropped 0 (loss before the wire, compare with lost packets above).

sct-sci-lanes8-ack16 QUIC counters (median over its transfers):

- RTT 84.7 ms, congestion window 18.9 MB, MTU 1452 B, parallel streams 16
- lost packets 1563 of 36959 (4.23 %), congestion events 150
- UDP datagrams per send call 8.1 (1.0 = no GSO batching)
- receiver kernel: 20645 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.
- sender qdisc dropped 0 packets, sender NIC tx_dropped 0, receiver NIC rx_dropped 0 (loss before the wire, compare with lost packets above).

sct-sci-lanes8-ack32 QUIC counters (median over its transfers):

- RTT 82.5 ms, congestion window 19.1 MB, MTU 1452 B, parallel streams 16
- lost packets 1549 of 36967 (4.19 %), congestion events 136
- UDP datagrams per send call 8.3 (1.0 = no GSO batching)
- receiver kernel: 22025 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.
- sender qdisc dropped 0 packets, sender NIC tx_dropped 0, receiver NIC rx_dropped 0 (loss before the wire, compare with lost packets above).

sct-sci-lanes8-nogso QUIC counters (median over its transfers):

- RTT 80.7 ms, congestion window 23.2 MB, MTU 1452 B, parallel streams 16
- lost packets 1648 of 37086 (4.44 %), congestion events 443
- UDP datagrams per send call 1.0 (1.0 = no GSO batching)
- receiver kernel: 19930 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.
- sender qdisc dropped 0 packets, sender NIC tx_dropped 0, receiver NIC rx_dropped 0 (loss before the wire, compare with lost packets above).

sct-sci-lanes8-par64 QUIC counters (median over its transfers):

- RTT 85.1 ms, congestion window 19.7 MB, MTU 1452 B, parallel streams 64
- lost packets 543 of 35924 (1.51 %), congestion events 123
- UDP datagrams per send call 7.8 (1.0 = no GSO batching)
- receiver kernel: 22620 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.
- sender qdisc dropped 0 packets, sender NIC tx_dropped 0, receiver NIC rx_dropped 0 (loss before the wire, compare with lost packets above).

sct-sci-lanes8-chunk16 QUIC counters (median over its transfers):

- RTT 88.4 ms, congestion window 11.3 MB, MTU 1452 B, parallel streams 16
- lost packets 2684 of 38078 (7.05 %), congestion events 187
- UDP datagrams per send call 8.4 (1.0 = no GSO batching)
- receiver kernel: 22524 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.
- sender qdisc dropped 0 packets, sender NIC tx_dropped 0, receiver NIC rx_dropped 0 (loss before the wire, compare with lost packets above).

sct-sci-lanes1-win512 QUIC counters (median over its transfers):

- RTT 82.7 ms, congestion window 9.5 MB, MTU 1452 B, parallel streams 16
- lost packets 5093 of 40374 (12.61 %), congestion events 262
- UDP datagrams per send call 9.0 (1.0 = no GSO batching)
- receiver kernel: 27712 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.
- sender qdisc dropped 0 packets, sender NIC tx_dropped 0, receiver NIC rx_dropped 0 (loss before the wire, compare with lost packets above).

TCP file transfers: median retransmitted segments 1.58 % (compare with sct's loss above).

- 50 MB: sct reached 0.79x the goodput of TLS over TCP (same file, disk to disk).
- 50 MB: sct reached 0.79x the goodput of plain TCP (same file, disk to disk).
- 50 MB: sct reached 2.36x the goodput of rsync over SSH (same file, disk to disk).

Aspera was not measured. Do not quote these numbers as a comparison with it.
