# sct benchmark: Frankfurt, DE -> New Jersey, US

2026-12-21 17:50 UTC, commit `0a8b66d5a1`, Vultr vhp-4c-8gb-amd, ping ? ms, UDP loss at 300 Mbit/s: 6.75 %

CPUs: sender 4 x AMD EPYC-Genoa Processor, receiver 4 x AMD EPYC-Milan Processor

Receiver NIC rx queues: 4, **RPS on all CPUs**

Median goodput. File rows: same random file, disk to disk, clock stops when the receiver has it all. Memory rows: iperf3, 10 s, what the path gives plain TCP. CPU: cores busy on sender/receiver during the transfer (whole host).

| Tool | Kind | Size | Mbit/s | min-max | runs ok | CPU send/recv (cores) | recv busiest thread | recv busiest CPU (softirq) |
|---|---|---|---|---|---|---|---|---|
| sct | file, encrypted (QUIC/TLS 1.3) | 4000 MB | 238 | 231-240 | 3/3 | 0.22 / 1.13 | 0.17 core | 0.40 (0.10) |
| sct-sci-lanes8 | file, encrypted (QUIC/TLS 1.3), SCT_CC=sci SCT_LANES=8 | 4000 MB | 937 | 864-1024 | 3/3 | 0.72 / 1.99 | 0.28 core | 0.49 (0.14) |
| sct-sci-lanes8-cwnd1.0 | file, encrypted (QUIC/TLS 1.3), SCT_CC=sci SCT_LANES=8 SCT_CC_CWND_GAIN=1.0 | 4000 MB | 676 | 671-742 | 3/3 | 0.55 / 1.76 | 0.23 core | 0.44 (0.13) |
| sct-sci-lanes16-cwnd1.0 | file, encrypted (QUIC/TLS 1.3), SCT_CC=sci SCT_LANES=16 SCT_CC_CWND_GAIN=1.0 | 4000 MB | 665 | 662-686 | 3/3 | 0.59 / 1.75 | 0.24 core | 0.44 (0.11) |
| tls-file | file, encrypted (TCP/TLS) | 4000 MB | 1646 | 1573-1870 | 3/3 | 0.15 / 1.00 | - | 0.27 (0.02) |
| tcp-file | file, plain TCP | 4000 MB | 1860 | 1783-1923 | 3/3 | 0.09 / 0.80 | - | 0.23 (0.02) |
| rsync | file, encrypted (SSH) | 4000 MB | 187 | 186-193 | 3/3 | 0.07 / 0.30 | - | 0.08 (0.01) |
| tcp-cubic-1 | memory, plain TCP | stream | 1977 | 1893-2031 | 3/3 | - | - | - |
| tcp-cubic-8 | memory, plain TCP, 8 streams | stream | 10386 | 9786-11020 | 3/3 | - | - | - |
| tcp-bbr-1 | memory, plain TCP | stream | 1917 | 1893-1999 | 3/3 | - | - | - |

sct QUIC counters (median over its transfers):

- RTT 90.8 ms, congestion window 4.0 MB, MTU 1452 B, parallel streams 16
- lost packets 67955 of 2889271 (2.35 %), congestion events 6637
- UDP datagrams per send call 5.7 (1.0 = no GSO batching)
- receiver kernel: 1495213 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.
- sender qdisc dropped 0 packets, sender NIC tx_dropped 0, receiver NIC rx_dropped 0 (loss before the wire, compare with lost packets above).

sct-sci-lanes8 QUIC counters (median over its transfers):

- RTT 90.9 ms, congestion window 25.2 MB, MTU 1452 B, parallel streams 16
- lost packets 499801 of 3321035 (15.05 %), congestion events 29018
- UDP datagrams per send call 7.8 (1.0 = no GSO batching)
- receiver kernel: 1188633 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.
- sender qdisc dropped 0 packets, sender NIC tx_dropped 0, receiver NIC rx_dropped 24 (loss before the wire, compare with lost packets above).

sct-sci-lanes8-cwnd1.0 QUIC counters (median over its transfers):

- RTT 83.4 ms, congestion window 10.8 MB, MTU 1452 B, parallel streams 16
- lost packets 331205 of 3152299 (10.51 %), congestion events 25742
- UDP datagrams per send call 7.0 (1.0 = no GSO batching)
- receiver kernel: 1034318 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.
- sender qdisc dropped 0 packets, sender NIC tx_dropped 0, receiver NIC rx_dropped 0 (loss before the wire, compare with lost packets above).

sct-sci-lanes16-cwnd1.0 QUIC counters (median over its transfers):

- RTT 85.8 ms, congestion window 11.5 MB, MTU 1452 B, parallel streams 16
- lost packets 314027 of 3135034 (10.02 %), congestion events 24122
- UDP datagrams per send call 6.5 (1.0 = no GSO batching)
- receiver kernel: 954400 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.
- sender qdisc dropped 0 packets, sender NIC tx_dropped 0, receiver NIC rx_dropped 0 (loss before the wire, compare with lost packets above).

TCP file transfers: median retransmitted segments 0.00 % (compare with sct's loss above).

- 4000 MB: sct reached 0.14x the goodput of TLS over TCP (same file, disk to disk).
- 4000 MB: sct reached 0.13x the goodput of plain TCP (same file, disk to disk).
- 4000 MB: sct reached 1.28x the goodput of rsync over SSH (same file, disk to disk).

Aspera was not measured. Do not quote these numbers as a comparison with it.
