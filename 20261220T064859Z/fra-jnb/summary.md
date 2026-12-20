# sct benchmark: Frankfurt, DE -> Johannesburg, ZA

2026-12-20 08:17 UTC, commit `438cd423fd`, Vultr vc2-2c-4gb, ping ? ms, UDP loss at 300 Mbit/s: 0 %

Median goodput. File rows: same random file, disk to disk, clock stops when the receiver has it all. Memory rows: iperf3, 10 s, what the path gives plain TCP. CPU: cores busy on sender/receiver during the transfer (whole host).

| Tool | Kind | Size | Mbit/s | min-max | runs ok | CPU send/recv (cores) |
|---|---|---|---|---|---|---|
| sct | file, encrypted (QUIC/TLS 1.3) | 1000 MB | 265 | 259-276 | 3/3 | 0.34 / 0.61 |
| sct-bbr | file, encrypted (QUIC/TLS 1.3), SCT_CC=bbr | 1000 MB | 251 | 246-257 | 3/3 | 0.42 / 0.62 |
| sct-cubic | file, encrypted (QUIC/TLS 1.3), SCT_CC=cubic | 1000 MB | 10 | 10-10 | 1/3 | 0.04 / 0.03 |
| sct-sci-cwnd1.0 | file, encrypted (QUIC/TLS 1.3), SCT_CC=sci SCT_CC_CWND_GAIN=1.0 | 1000 MB | 236 | 233-240 | 3/3 | 0.29 / 0.51 |
| sct-sci-cwnd0.8 | file, encrypted (QUIC/TLS 1.3), SCT_CC=sci SCT_CC_CWND_GAIN=0.8 | 1000 MB | failed | - | 0/3 | - |
| tls-file | file, encrypted (TCP/TLS) | 1000 MB | 723 | 722-797 | 3/3 | 0.13 / 0.20 |
| tcp-file | file, plain TCP | 1000 MB | 818 | 810-819 | 3/3 | 0.08 / 0.16 |
| rsync | file, encrypted (SSH) | 1000 MB | 89 | 88-89 | 3/3 | 0.07 / 0.06 |
| tcp-cubic-1 | memory, plain TCP | stream | 850 | 842-863 | 3/3 | - |
| tcp-cubic-8 | memory, plain TCP, 8 streams | stream | 5072 | 4720-5092 | 3/3 | - |
| tcp-bbr-1 | memory, plain TCP | stream | 857 | 832-857 | 3/3 | - |

sct QUIC counters (median over its transfers):

- RTT 170.4 ms, congestion window 10.0 MB, MTU 1452 B, parallel streams 16
- lost packets 224540 of 930493 (24.13 %), congestion events 10303
- UDP datagrams per send call 9.0 (1.0 = no GSO batching)
- receiver kernel: 808454 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.

sct-bbr QUIC counters (median over its transfers):

- RTT 174.8 ms, congestion window 75.2 MB, MTU 1452 B, parallel streams 16
- lost packets 723094 of 1429297 (50.59 %), congestion events 14028
- UDP datagrams per send call 9.7 (1.0 = no GSO batching)
- receiver kernel: 1144534 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.

sct-cubic QUIC counters (median over its transfers):

- RTT 169.9 ms, congestion window 0.2 MB, MTU 1452 B, parallel streams 16
- lost packets 357 of 705652 (0.05 %), congestion events 199
- UDP datagrams per send call 4.7 (1.0 = no GSO batching)
- receiver kernel: 585703 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.

sct-sci-cwnd1.0 QUIC counters (median over its transfers):

- RTT 170.1 ms, congestion window 8.3 MB, MTU 1452 B, parallel streams 16
- lost packets 58957 of 764396 (7.71 %), congestion events 4832
- UDP datagrams per send call 7.3 (1.0 = no GSO batching)
- receiver kernel: 580975 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.

TCP file transfers: median retransmitted segments 0.00 % (compare with sct's loss above).

- 1000 MB: sct reached 0.37x the goodput of TLS over TCP (same file, disk to disk).
- 1000 MB: sct reached 0.32x the goodput of plain TCP (same file, disk to disk).
- 1000 MB: sct reached 2.98x the goodput of rsync over SSH (same file, disk to disk).

Aspera was not measured. Do not quote these numbers as a comparison with it.
