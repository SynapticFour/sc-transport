# sct benchmark: Frankfurt, DE -> New Jersey, US

2026-12-20 14:10 UTC, commit `26186e5177`, Vultr vc2-2c-4gb, ping ? ms, UDP loss at 300 Mbit/s: 0.27 %

Median goodput. File rows: same random file, disk to disk, clock stops when the receiver has it all. Memory rows: iperf3, 10 s, what the path gives plain TCP. CPU: cores busy on sender/receiver during the transfer (whole host).

| Tool | Kind | Size | Mbit/s | min-max | runs ok | CPU send/recv (cores) |
|---|---|---|---|---|---|---|
| sct | file, encrypted (QUIC/TLS 1.3) | 1000 MB | 315 | 301-318 | 3/3 | 0.37 / 0.93 |
| sct-sci-cwnd1.0 | file, encrypted (QUIC/TLS 1.3), SCT_CC=sci SCT_CC_CWND_GAIN=1.0 | 1000 MB | 265 | 256-277 | 3/3 | 0.30 / 0.78 |
| tls-file | file, encrypted (TCP/TLS) | 1000 MB | 1560 | 1557-1583 | 3/3 | 0.26 / 0.65 |
| tcp-file | file, plain TCP | 1000 MB | 1632 | 1617-1713 | 3/3 | 0.16 / 0.47 |
| rsync | file, encrypted (SSH) | 1000 MB | 187 | 185-187 | 3/3 | 0.13 / 0.21 |
| tcp-cubic-1 | memory, plain TCP | stream | 1984 | 1946-2017 | 3/3 | - |
| tcp-cubic-8 | memory, plain TCP, 8 streams | stream | 5560 | 5194-5819 | 3/3 | - |
| tcp-bbr-1 | memory, plain TCP | stream | 2025 | 2010-2029 | 3/3 | - |

sct QUIC counters (median over its transfers):

- RTT 82.5 ms, congestion window 6.1 MB, MTU 1452 B, parallel streams 16
- lost packets 241987 of 947390 (25.54 %), congestion events 7515
- UDP datagrams per send call 9.4 (1.0 = no GSO batching)
- receiver kernel: 709612 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.
- sender qdisc dropped 0 packets, sender NIC tx_dropped 0, receiver NIC rx_dropped 0 (loss before the wire, compare with lost packets above).

sct-sci-cwnd1.0 QUIC counters (median over its transfers):

- RTT 81.0 ms, congestion window 3.7 MB, MTU 1452 B, parallel streams 16
- lost packets 71919 of 777236 (9.25 %), congestion events 5270
- UDP datagrams per send call 8.7 (1.0 = no GSO batching)
- receiver kernel: 480290 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.
- sender qdisc dropped 0 packets, sender NIC tx_dropped 0, receiver NIC rx_dropped 0 (loss before the wire, compare with lost packets above).

TCP file transfers: median retransmitted segments 0.02 % (compare with sct's loss above).

- 1000 MB: sct reached 0.20x the goodput of TLS over TCP (same file, disk to disk).
- 1000 MB: sct reached 0.19x the goodput of plain TCP (same file, disk to disk).
- 1000 MB: sct reached 1.69x the goodput of rsync over SSH (same file, disk to disk).

Aspera was not measured. Do not quote these numbers as a comparison with it.
