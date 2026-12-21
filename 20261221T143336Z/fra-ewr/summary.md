# sct benchmark: Frankfurt, DE -> New Jersey, US

2026-12-21 14:36 UTC, commit `13c3cebd5d`, Vultr vhp-4c-8gb-amd, ping ? ms, UDP loss at 300 Mbit/s: 0.33 %

CPUs: sender 4 x AMD EPYC-Genoa Processor, receiver 4 x AMD EPYC-Milan Processor

Median goodput. File rows: same random file, disk to disk, clock stops when the receiver has it all. Memory rows: iperf3, 10 s, what the path gives plain TCP. CPU: cores busy on sender/receiver during the transfer (whole host).

UDP ladder: iperf3, 10 s per step. Loss that starts at one rate and grows with it, while TCP gets more, points at a UDP limit on the path. Loss that grows with the burst points at a shallow buffer or policer; the same packets per second at every datagram size, at a packet-rate limit.

| Offered Mbit/s | Flows | Datagram B | Burst | Sent Mbit/s | kpps | Received Mbit/s | Loss | Jitter ms |
|---|---|---|---|---|---|---|---|---|
| 400 | 1 | 1400 | 1 | 400.0 | 35.7 | 371.9 | 7.02 % | 0.032 |
| 400 | 1 | 1400 | 8 | 400.0 | 35.7 | 368.3 | 7.93 % | 0.046 |
| 400 | 1 | 1400 | 32 | 400.0 | 35.7 | 386.6 | 3.34 % | 0.039 |
| 400 | 1 | 1400 | 64 | 400.0 | 35.7 | 375.0 | 6.25 % | 0.058 |
| 400 | 1 | 700 | 1 | 400.0 | 71.4 | 210.4 | 47.39 % | 0.024 |
| 600 | 1 | 1400 | 1 | 599.9 | 53.6 | 381.1 | 36.47 % | 0.021 |
| 600 | 4 | 1400 | 1 | 599.9 | 53.6 | 595.0 | 0.81 % | 0.084 |

Sender NIC offloads: `tcp-segmentation-offload: on;generic-receive-offload: on;tx-udp-segmentation: off;rx-gro-list: off;rx-udp-gro-forwarding: off;`

| Tool | Kind | Size | Mbit/s | min-max | runs ok | CPU send/recv (cores) | recv busiest thread |
|---|---|---|---|---|---|---|---|
| sct | file, encrypted (QUIC/TLS 1.3) | 1000 MB | 316 | 312-326 | 3/3 | 0.30 / 0.72 | 0.13 core |
| tls-file | file, encrypted (TCP/TLS) | 1000 MB | 1669 | 1632-1700 | 3/3 | 0.16 / 0.40 | - |
| tcp-file | file, plain TCP | 1000 MB | 1739 | 1715-1746 | 3/3 | 0.11 / 0.28 | - |
| rsync | file, encrypted (SSH) | 1000 MB | 191 | 189-194 | 3/3 | 0.06 / 0.15 | - |
| tcp-cubic-1 | memory, plain TCP | stream | 2036 | 2034-2039 | 3/3 | - | - |
| tcp-cubic-8 | memory, plain TCP, 8 streams | stream | 5871 | 5664-6214 | 3/3 | - | - |
| tcp-bbr-1 | memory, plain TCP | stream | 2050 | 2048-2054 | 3/3 | - | - |

sct QUIC counters (median over its transfers):

- RTT 114.3 ms, congestion window 4.8 MB, MTU 1452 B, parallel streams 16
- lost packets 6505 of 711903 (0.91 %), congestion events 910
- UDP datagrams per send call 4.2 (1.0 = no GSO batching)
- receiver kernel: 582613 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.
- sender qdisc dropped 0 packets, sender NIC tx_dropped 0, receiver NIC rx_dropped 0 (loss before the wire, compare with lost packets above).

TCP file transfers: median retransmitted segments 0.00 % (compare with sct's loss above).

- 1000 MB: sct reached 0.19x the goodput of TLS over TCP (same file, disk to disk).
- 1000 MB: sct reached 0.18x the goodput of plain TCP (same file, disk to disk).
- 1000 MB: sct reached 1.65x the goodput of rsync over SSH (same file, disk to disk).

Aspera was not measured. Do not quote these numbers as a comparison with it.
