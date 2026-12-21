# sct benchmark: Frankfurt, DE -> New Jersey, US

2026-12-21 19:43 UTC, commit `458e631bd7`, Vultr vhp-4c-8gb-amd, ping ? ms, UDP loss at 300 Mbit/s: 2.83 %

CPUs: sender 4 x AMD EPYC-Rome Processor, receiver 4 x AMD EPYC-Milan Processor

Receiver disk write (dd, 2 GB, fdatasync): 2097152000 bytes (2.1 GB, 2.0 GiB) copied, 29.6493 s, 70.7 MB/s

Receiver NIC rx queues: 4, RPS off

Median goodput. File rows: same random file, disk to disk, clock stops when the receiver has it all. Memory rows: iperf3, 10 s, what the path gives plain TCP. CPU: cores busy on sender/receiver during the transfer (whole host).

| Tool | Kind | Size | Mbit/s | min-max | runs ok | CPU send/recv (cores) | recv busiest thread | recv busiest CPU (softirq) |
|---|---|---|---|---|---|---|---|---|
| sct | file, encrypted (QUIC/TLS 1.3) | 4000 MB | 305 | 291-305 | 3/3 | 0.43 / 0.86 | 0.15 core | 0.22 (0.06) |
| sct-sci-lanes4 | file, encrypted (QUIC/TLS 1.3), SCT_CC=sci SCT_LANES=4 | 4000 MB | 914 | 761-985 | 3/3 | 0.87 / 1.81 | 0.25 core | 0.43 (0.09) |
| sct-sci-lanes8 | file, encrypted (QUIC/TLS 1.3), SCT_CC=sci SCT_LANES=8 | 4000 MB | 1211 | 1078-1244 | 3/3 | 0.99 / 1.91 | 0.27 core | 0.43 (0.09) |
| sct-sci-lanes16 | file, encrypted (QUIC/TLS 1.3), SCT_CC=sci SCT_LANES=16 | 4000 MB | 1132 | 972-1142 | 3/3 | 1.07 / 1.82 | 0.28 core | 0.43 (0.09) |
| sct-sci-lanes4-loss0.02 | file, encrypted (QUIC/TLS 1.3), SCT_CC=sci SCT_LANES=4 SCT_CC_LOSS_THRESH=0.02 | 4000 MB | 154 | 128-164 | 3/3 | 0.28 / 0.59 | 0.10 core | 0.15 (0.04) |
| sct-sci-lanes8-loss0.02 | file, encrypted (QUIC/TLS 1.3), SCT_CC=sci SCT_LANES=8 SCT_CC_LOSS_THRESH=0.02 | 4000 MB | 206 | 199-225 | 3/3 | 0.41 / 0.81 | 0.14 core | 0.21 (0.05) |
| sct-sci-lanes16-loss0.02 | file, encrypted (QUIC/TLS 1.3), SCT_CC=sci SCT_LANES=16 SCT_CC_LOSS_THRESH=0.02 | 4000 MB | 260 | 215-262 | 3/3 | 0.48 / 1.01 | 0.16 core | 0.25 (0.06) |
| sct-sci-lanes4-loss0.02-coupled | file, encrypted (QUIC/TLS 1.3), SCT_CC=sci SCT_LANES=4 SCT_CC_LOSS_THRESH=0.02 SCT_CC_COUPLED=1 | 4000 MB | 121 | 90-176 | 3/3 | 0.23 / 0.56 | 0.09 core | 0.14 (0.04) |
| sct-sci-lanes8-loss0.02-coupled | file, encrypted (QUIC/TLS 1.3), SCT_CC=sci SCT_LANES=8 SCT_CC_LOSS_THRESH=0.02 SCT_CC_COUPLED=1 | 4000 MB | 184 | 120-202 | 3/3 | 0.33 / 0.75 | 0.13 core | 0.19 (0.05) |
| sct-sci-lanes16-loss0.02-coupled | file, encrypted (QUIC/TLS 1.3), SCT_CC=sci SCT_LANES=16 SCT_CC_LOSS_THRESH=0.02 SCT_CC_COUPLED=1 | 4000 MB | 160 | 155-172 | 3/3 | 0.33 / 0.70 | 0.12 core | 0.18 (0.05) |
| tls-file | file, encrypted (TCP/TLS) | 4000 MB | 1859 | 1688-1900 | 3/3 | 0.40 / 0.78 | - | 0.21 (0.03) |
| tcp-file | file, plain TCP | 4000 MB | 1876 | 1814-1925 | 3/3 | 0.15 / 0.49 | - | 0.12 (0.02) |
| rsync | file, encrypted (SSH) | 4000 MB | 187 | 186-192 | 3/3 | 0.09 / 0.18 | - | 0.05 (0.01) |
| tcp-cubic-1 | memory, plain TCP | stream | 1954 | 1912-2012 | 3/3 | - | - | - |
| tcp-cubic-8 | memory, plain TCP, 8 streams | stream | 5736 | 5270-6355 | 3/3 | - | - | - |
| tcp-bbr-1 | memory, plain TCP | stream | 1954 | 1912-1981 | 3/3 | - | - | - |

sct QUIC counters (median over its transfers):

- RTT 96.5 ms, congestion window 3.4 MB, MTU 1452 B, parallel streams 16
- lost packets 32726 of 2854304 (1.15 %), congestion events 5232
- UDP datagrams per send call 4.3 (1.0 = no GSO batching)
- receiver kernel: 2096953 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.
- sender qdisc dropped 0 packets, sender NIC tx_dropped 0, receiver NIC rx_dropped 0 (loss before the wire, compare with lost packets above).

sct-sci-lanes4 QUIC counters (median over its transfers):

- RTT 84.5 ms, congestion window 18.0 MB, MTU 1452 B, parallel streams 16
- lost packets 284029 of 3105538 (9.15 %), congestion events 32825
- UDP datagrams per send call 7.4 (1.0 = no GSO batching)
- receiver kernel: 1433683 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.
- sender qdisc dropped 0 packets, sender NIC tx_dropped 0, receiver NIC rx_dropped 0 (loss before the wire, compare with lost packets above).

sct-sci-lanes8 QUIC counters (median over its transfers):

- RTT 87.8 ms, congestion window 32.7 MB, MTU 1452 B, parallel streams 16
- lost packets 647618 of 3468988 (18.67 %), congestion events 35679
- UDP datagrams per send call 8.2 (1.0 = no GSO batching)
- receiver kernel: 1338442 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.
- sender qdisc dropped 0 packets, sender NIC tx_dropped 0, receiver NIC rx_dropped 0 (loss before the wire, compare with lost packets above).

sct-sci-lanes16 QUIC counters (median over its transfers):

- RTT 94.7 ms, congestion window 42.4 MB, MTU 1452 B, parallel streams 16
- lost packets 740779 of 3562066 (20.80 %), congestion events 35761
- UDP datagrams per send call 7.5 (1.0 = no GSO batching)
- receiver kernel: 1160068 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.
- sender qdisc dropped 0 packets, sender NIC tx_dropped 0, receiver NIC rx_dropped 0 (loss before the wire, compare with lost packets above).

sct-sci-lanes4-loss0.02 QUIC counters (median over its transfers):

- RTT 82.3 ms, congestion window 2.2 MB, MTU 1452 B, parallel streams 16
- lost packets 19246 of 2840705 (0.68 %), congestion events 7319
- UDP datagrams per send call 4.1 (1.0 = no GSO batching)
- receiver kernel: 1962456 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.
- sender qdisc dropped 0 packets, sender NIC tx_dropped 0, receiver NIC rx_dropped 0 (loss before the wire, compare with lost packets above).

sct-sci-lanes8-loss0.02 QUIC counters (median over its transfers):

- RTT 81.4 ms, congestion window 3.1 MB, MTU 1452 B, parallel streams 16
- lost packets 19240 of 2840530 (0.68 %), congestion events 7135
- UDP datagrams per send call 4.0 (1.0 = no GSO batching)
- receiver kernel: 1917147 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.
- sender qdisc dropped 0 packets, sender NIC tx_dropped 0, receiver NIC rx_dropped 0 (loss before the wire, compare with lost packets above).

sct-sci-lanes16-loss0.02 QUIC counters (median over its transfers):

- RTT 81.1 ms, congestion window 4.2 MB, MTU 1452 B, parallel streams 16
- lost packets 18985 of 2839668 (0.67 %), congestion events 6740
- UDP datagrams per send call 4.1 (1.0 = no GSO batching)
- receiver kernel: 1752508 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.
- sender qdisc dropped 0 packets, sender NIC tx_dropped 0, receiver NIC rx_dropped 0 (loss before the wire, compare with lost packets above).

sct-sci-lanes4-loss0.02-coupled QUIC counters (median over its transfers):

- RTT 80.2 ms, congestion window 0.8 MB, MTU 1452 B, parallel streams 16
- lost packets 16774 of 2838259 (0.59 %), congestion events 6809
- UDP datagrams per send call 4.0 (1.0 = no GSO batching)
- receiver kernel: 1881008 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.
- sender qdisc dropped 0 packets, sender NIC tx_dropped 0, receiver NIC rx_dropped 0 (loss before the wire, compare with lost packets above).

sct-sci-lanes8-loss0.02-coupled QUIC counters (median over its transfers):

- RTT 80.7 ms, congestion window 1.4 MB, MTU 1452 B, parallel streams 16
- lost packets 20079 of 2841452 (0.71 %), congestion events 7327
- UDP datagrams per send call 3.9 (1.0 = no GSO batching)
- receiver kernel: 1903374 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.
- sender qdisc dropped 0 packets, sender NIC tx_dropped 0, receiver NIC rx_dropped 0 (loss before the wire, compare with lost packets above).

sct-sci-lanes16-loss0.02-coupled QUIC counters (median over its transfers):

- RTT 81.7 ms, congestion window 2.3 MB, MTU 1452 B, parallel streams 16
- lost packets 11000 of 2830858 (0.39 %), congestion events 5204
- UDP datagrams per send call 3.7 (1.0 = no GSO batching)
- receiver kernel: 1835431 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.
- sender qdisc dropped 0 packets, sender NIC tx_dropped 0, receiver NIC rx_dropped 0 (loss before the wire, compare with lost packets above).

TCP file transfers: median retransmitted segments 0.00 % (compare with sct's loss above).

- 4000 MB: sct reached 0.16x the goodput of TLS over TCP (same file, disk to disk).
- 4000 MB: sct reached 0.16x the goodput of plain TCP (same file, disk to disk).
- 4000 MB: sct reached 1.63x the goodput of rsync over SSH (same file, disk to disk).

Aspera was not measured. Do not quote these numbers as a comparison with it.
