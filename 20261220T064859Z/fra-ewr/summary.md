# sct benchmark: Frankfurt, DE -> New Jersey, US

2026-12-20 06:53 UTC, commit `438cd423fd`, Vultr vc2-2c-4gb, ping ? ms, UDP loss at 300 Mbit/s: 0 %

Median goodput. File rows: same random file, disk to disk, clock stops when the receiver has it all. Memory rows: iperf3, 10 s, what the path gives plain TCP. CPU: cores busy on sender/receiver during the transfer (whole host).

| Tool | Kind | Size | Mbit/s | min-max | runs ok | CPU send/recv (cores) |
|---|---|---|---|---|---|---|
| sct | file, encrypted (QUIC/TLS 1.3) | 1000 MB | 309 | 278-321 | 3/3 | 0.41 / 0.36 |
| sct-bbr | file, encrypted (QUIC/TLS 1.3), SCT_CC=bbr | 1000 MB | 326 | 306-343 | 3/3 | 0.50 / 0.44 |
| sct-cubic | file, encrypted (QUIC/TLS 1.3), SCT_CC=cubic | 1000 MB | 18 | 15-22 | 3/3 | 0.07 / 0.04 |
| sct-sci-cwnd1.0 | file, encrypted (QUIC/TLS 1.3), SCT_CC=sci SCT_CC_CWND_GAIN=1.0 | 1000 MB | 262 | 250-286 | 3/3 | 0.34 / 0.28 |
| sct-sci-cwnd0.8 | file, encrypted (QUIC/TLS 1.3), SCT_CC=sci SCT_CC_CWND_GAIN=0.8 | 1000 MB | failed | - | 0/3 | - |
| tls-file | file, encrypted (TCP/TLS) | 1000 MB | 771 | 753-801 | 3/3 | 0.14 / 0.19 |
| tcp-file | file, plain TCP | 1000 MB | 812 | 801-822 | 3/3 | 0.10 / 0.15 |
| rsync | file, encrypted (SSH) | 1000 MB | 183 | 181-184 | 3/3 | 0.15 / 0.11 |
| tcp-cubic-1 | memory, plain TCP | stream | 799 | 680-801 | 3/3 | - |
| tcp-cubic-8 | memory, plain TCP, 8 streams | stream | 1699 | 1658-1746 | 3/3 | - |
| tcp-bbr-1 | memory, plain TCP | stream | 828 | 789-838 | 3/3 | - |

sct QUIC counters (median over its transfers):

- RTT 84.1 ms, congestion window 6.1 MB, MTU 1452 B, parallel streams 16
- lost packets 252411 of 957800 (26.35 %), congestion events 6411
- UDP datagrams per send call 9.4 (1.0 = no GSO batching)
- receiver kernel: 527148 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.

sct-bbr QUIC counters (median over its transfers):

- RTT 84.9 ms, congestion window 27.5 MB, MTU 1452 B, parallel streams 16
- lost packets 666483 of 1372070 (48.57 %), congestion events 3999
- UDP datagrams per send call 9.7 (1.0 = no GSO batching)
- receiver kernel: 1017150 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.

sct-cubic QUIC counters (median over its transfers):

- RTT 82.0 ms, congestion window 0.2 MB, MTU 1452 B, parallel streams 16
- lost packets 336 of 705489 (0.05 %), congestion events 132
- UDP datagrams per send call 4.6 (1.0 = no GSO batching)
- receiver kernel: 264223 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.

sct-sci-cwnd1.0 QUIC counters (median over its transfers):

- RTT 82.3 ms, congestion window 3.3 MB, MTU 1452 B, parallel streams 16
- lost packets 73805 of 779147 (9.47 %), congestion events 4092
- UDP datagrams per send call 8.3 (1.0 = no GSO batching)
- receiver kernel: 317568 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.

TCP file transfers: median retransmitted segments 3.50 % (compare with sct's loss above).

- 1000 MB: sct reached 0.40x the goodput of TLS over TCP (same file, disk to disk).
- 1000 MB: sct reached 0.38x the goodput of plain TCP (same file, disk to disk).
- 1000 MB: sct reached 1.69x the goodput of rsync over SSH (same file, disk to disk).

Aspera was not measured. Do not quote these numbers as a comparison with it.
