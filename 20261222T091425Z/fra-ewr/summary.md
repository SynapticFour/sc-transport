# sct benchmark: Frankfurt, DE -> New Jersey, US

2026-12-22 09:17 UTC, commit `a1e8fb280a`, Vultr vc2-2c-4gb, ping ? ms, UDP loss at 300 Mbit/s: 0 %

CPUs: sender 2 x Intel Xeon Processor (Skylake, IBRS), receiver 2 x Intel Xeon Processor (Skylake, IBRS)

Receiver disk write (dd, 2 GB, fdatasync): 2097152000 bytes (2.1 GB, 2.0 GiB) copied, 6.27222 s, 334 MB/s

Receiver NIC rx queues: 2, RPS off

Median goodput. File rows: same random file, disk to disk, clock stops when the receiver has it all. Memory rows: iperf3, 10 s, what the path gives plain TCP. CPU: cores busy on sender/receiver during the transfer (whole host).

UDP ladder: iperf3, 10 s per step. Loss that starts at one rate and grows with it, while TCP gets more, points at a UDP limit on the path. Loss that grows with the burst points at a shallow buffer or policer; the same packets per second at every datagram size, at a packet-rate limit.

| Offered Mbit/s | Flows | Datagram B | Burst | Sent Mbit/s | kpps | Received Mbit/s | Loss | Jitter ms |
|---|---|---|---|---|---|---|---|---|
| 300 | 1 | 1400 | 1 | 300.0 | 26.8 | 300.0 | 0.01 % | 0.023 |
| 700 | 1 | 1400 | 1 | 676.3 | 60.4 | 659.1 | 2.54 % | 0.012 |
| 700 | 4 | 1400 | 1 | 699.9 | 62.5 | 698.6 | 0.19 % | 0.022 |

Sender NIC offloads: `tcp-segmentation-offload: on;generic-receive-offload: on;tx-udp-segmentation: off [fixed];rx-gro-list: off;rx-udp-gro-forwarding: off;`

| Tool | Kind | Size | Mbit/s | min-max | runs ok | CPU send/recv (cores) | recv busiest thread | recv busiest CPU (softirq) |
|---|---|---|---|---|---|---|---|---|
| sct | file, encrypted (QUIC/TLS 1.3) | 50 MB | 190 | 190-190 | 1/1 | 0.16 / 0.15 | 0.03 core | 0.06 (0.01) |
| sct-sci-lanes1 | file, encrypted (QUIC/TLS 1.3), SCT_CC=sci SCT_LANES=1 | 50 MB | 198 | 198-198 | 1/1 | 0.24 / 0.11 | 0.02 core | 0.05 (0.01) |
| sct-sci-lanes8 | file, encrypted (QUIC/TLS 1.3), SCT_CC=sci SCT_LANES=8 | 50 MB | 232 | 232-232 | 1/1 | 0.16 / 0.13 | 0.02 core | 0.05 (0.01) |
| sct-bbr-lanes8 | file, encrypted (QUIC/TLS 1.3), SCT_CC=bbr SCT_LANES=8 | 50 MB | 270 | 270-270 | 1/1 | 0.17 / 0.11 | 0.02 core | 0.05 (0.01) |
| sct-cubic-lanes8 | file, encrypted (QUIC/TLS 1.3), SCT_CC=cubic SCT_LANES=8 | 50 MB | 104 | 104-104 | 1/1 | 0.23 / 0.10 | 0.02 core | 0.05 (0.01) |
| sct-sci-lanes8-ack16 | file, encrypted (QUIC/TLS 1.3), SCT_CC=sci SCT_LANES=8 SCT_ACK_FREQ=16 | 50 MB | 260 | 260-260 | 1/1 | 0.15 / 0.11 | 0.02 core | 0.05 (0.01) |
| sct-sci-lanes8-ack32 | file, encrypted (QUIC/TLS 1.3), SCT_CC=sci SCT_LANES=8 SCT_ACK_FREQ=32 | 50 MB | 259 | 259-259 | 1/1 | 0.15 / 0.10 | 0.02 core | 0.04 (0.01) |
| sct-sci-lanes8-nogso | file, encrypted (QUIC/TLS 1.3), SCT_CC=sci SCT_LANES=8 SCT_GSO=0 | 50 MB | 224 | 224-224 | 1/1 | 0.23 / 0.13 | 0.02 core | 0.05 (0.01) |
| sct-sci-lanes8-par64 | file, encrypted (QUIC/TLS 1.3), SCT_CC=sci SCT_LANES=8 SCT_PARALLEL=64 | 50 MB | 238 | 238-238 | 1/1 | 0.17 / 0.12 | 0.02 core | 0.05 (0.01) |
| sct-sci-lanes8-chunk16 | file, encrypted (QUIC/TLS 1.3), SCT_CC=sci SCT_LANES=8 SCT_CHUNK_MB=16 | 50 MB | 205 | 205-205 | 1/1 | 1.15 / 0.11 | 0.02 core | 0.05 (0.01) |
| sct-sci-lanes1-win512 | file, encrypted (QUIC/TLS 1.3), SCT_CC=sci SCT_LANES=1 SCT_CONN_WINDOW_MB=512 | 50 MB | 186 | 186-186 | 1/1 | 0.96 / 0.13 | 0.03 core | 0.05 (0.01) |
| tls-file | file, encrypted (TCP/TLS) | 50 MB | 286 | 286-286 | 1/1 | 1.08 / 0.06 | - | 0.03 (0.00) |
| tls-file-x8 | file, encrypted (TCP/TLS), 8 connections | 50 MB | 240 | 240-240 | 1/1 | 1.17 / 0.07 | - | 0.04 (0.01) |
| tcp-file | file, plain TCP | 50 MB | 337 | 337-337 | 1/1 | 0.08 / 0.06 | - | 0.03 (0.00) |
| tcp-file-x8 | file, plain TCP, 8 connections | 50 MB | 397 | 397-397 | 1/1 | 0.10 / 0.09 | - | 0.04 (0.01) |
| rsync | file, encrypted (SSH) | 50 MB | 82 | 82-82 | 1/1 | 0.11 / 0.10 | - | 0.07 (0.00) |
| tcp-cubic-1 | memory, plain TCP | stream | 1972 | 1972-1972 | 1/1 | - | - | - |
| tcp-cubic-8 | memory, plain TCP, 8 streams | stream | 6254 | 6254-6254 | 1/1 | - | - | - |
| tcp-bbr-1 | memory, plain TCP | stream | 1967 | 1967-1967 | 1/1 | - | - | - |

sct QUIC counters (median over its transfers):

- RTT 84.7 ms, congestion window 8.5 MB, MTU 1452 B, parallel streams 16
- lost packets 3003 of 38270 (7.85 %), congestion events 153
- UDP datagrams per send call 9.1 (1.0 = no GSO batching)
- receiver kernel: 26080 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.
- sender qdisc dropped 0 packets, sender NIC tx_dropped 0, receiver NIC rx_dropped 0 (loss before the wire, compare with lost packets above).

sct-sci-lanes1 QUIC counters (median over its transfers):

- RTT 83.2 ms, congestion window 9.6 MB, MTU 1452 B, parallel streams 16
- lost packets 2824 of 38091 (7.41 %), congestion events 179
- UDP datagrams per send call 9.1 (1.0 = no GSO batching)
- receiver kernel: 27689 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.
- sender qdisc dropped 0 packets, sender NIC tx_dropped 0, receiver NIC rx_dropped 0 (loss before the wire, compare with lost packets above).

sct-sci-lanes8 QUIC counters (median over its transfers):

- RTT 83.7 ms, congestion window 17.2 MB, MTU 1452 B, parallel streams 16
- lost packets 4413 of 39825 (11.08 %), congestion events 232
- UDP datagrams per send call 7.6 (1.0 = no GSO batching)
- receiver kernel: 25046 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.
- sender qdisc dropped 0 packets, sender NIC tx_dropped 0, receiver NIC rx_dropped 0 (loss before the wire, compare with lost packets above).

sct-bbr-lanes8 QUIC counters (median over its transfers):

- RTT 82.4 ms, congestion window 38.8 MB, MTU 1452 B, parallel streams 16
- lost packets 887 of 36334 (2.44 %), congestion events 125
- UDP datagrams per send call 7.4 (1.0 = no GSO batching)
- receiver kernel: 22650 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.
- sender qdisc dropped 0 packets, sender NIC tx_dropped 0, receiver NIC rx_dropped 0 (loss before the wire, compare with lost packets above).

sct-cubic-lanes8 QUIC counters (median over its transfers):

- RTT 82.2 ms, congestion window 4.1 MB, MTU 1452 B, parallel streams 16
- lost packets 670 of 36035 (1.86 %), congestion events 124
- UDP datagrams per send call 5.6 (1.0 = no GSO batching)
- receiver kernel: 23419 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.
- sender qdisc dropped 0 packets, sender NIC tx_dropped 0, receiver NIC rx_dropped 0 (loss before the wire, compare with lost packets above).

sct-sci-lanes8-ack16 QUIC counters (median over its transfers):

- RTT 83.3 ms, congestion window 20.9 MB, MTU 1452 B, parallel streams 16
- lost packets 624 of 36029 (1.73 %), congestion events 49
- UDP datagrams per send call 8.1 (1.0 = no GSO batching)
- receiver kernel: 21522 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.
- sender qdisc dropped 0 packets, sender NIC tx_dropped 0, receiver NIC rx_dropped 0 (loss before the wire, compare with lost packets above).

sct-sci-lanes8-ack32 QUIC counters (median over its transfers):

- RTT 83.5 ms, congestion window 15.7 MB, MTU 1452 B, parallel streams 16
- lost packets 1488 of 36926 (4.03 %), congestion events 81
- UDP datagrams per send call 8.3 (1.0 = no GSO batching)
- receiver kernel: 24699 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.
- sender qdisc dropped 0 packets, sender NIC tx_dropped 0, receiver NIC rx_dropped 0 (loss before the wire, compare with lost packets above).

sct-sci-lanes8-nogso QUIC counters (median over its transfers):

- RTT 81.8 ms, congestion window 14.3 MB, MTU 1452 B, parallel streams 16
- lost packets 5999 of 41379 (14.50 %), congestion events 183
- UDP datagrams per send call 1.0 (1.0 = no GSO batching)
- receiver kernel: 22249 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.
- sender qdisc dropped 0 packets, sender NIC tx_dropped 0, receiver NIC rx_dropped 0 (loss before the wire, compare with lost packets above).

sct-sci-lanes8-par64 QUIC counters (median over its transfers):

- RTT 83.0 ms, congestion window 18.4 MB, MTU 1452 B, parallel streams 64
- lost packets 2949 of 38344 (7.69 %), congestion events 169
- UDP datagrams per send call 7.5 (1.0 = no GSO batching)
- receiver kernel: 21669 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.
- sender qdisc dropped 0 packets, sender NIC tx_dropped 0, receiver NIC rx_dropped 0 (loss before the wire, compare with lost packets above).

sct-sci-lanes8-chunk16 QUIC counters (median over its transfers):

- RTT 155.4 ms, congestion window 16.7 MB, MTU 1452 B, parallel streams 16
- lost packets 93 of 35465 (0.26 %), congestion events 54
- UDP datagrams per send call 8.7 (1.0 = no GSO batching)
- receiver kernel: 20977 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.
- sender qdisc dropped 0 packets, sender NIC tx_dropped 0, receiver NIC rx_dropped 0 (loss before the wire, compare with lost packets above).

sct-sci-lanes1-win512 QUIC counters (median over its transfers):

- RTT 96.6 ms, congestion window 8.9 MB, MTU 1452 B, parallel streams 16
- lost packets 11016 of 46275 (23.81 %), congestion events 192
- UDP datagrams per send call 9.2 (1.0 = no GSO batching)
- receiver kernel: 30889 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.
- sender qdisc dropped 0 packets, sender NIC tx_dropped 0, receiver NIC rx_dropped 0 (loss before the wire, compare with lost packets above).

TCP file transfers: median retransmitted segments 0.00 % (compare with sct's loss above).

- 50 MB: sct reached 0.67x the goodput of TLS over TCP (same file, disk to disk).
- 50 MB: sct reached 0.57x the goodput of plain TCP (same file, disk to disk).
- 50 MB: sct reached 2.33x the goodput of rsync over SSH (same file, disk to disk).

Aspera was not measured. Do not quote these numbers as a comparison with it.
