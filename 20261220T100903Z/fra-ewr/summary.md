# sct benchmark: Frankfurt, DE -> New Jersey, US

2026-12-20 10:12 UTC, commit `438cd423fd`, Vultr vc2-2c-4gb, ping ? ms, UDP loss at 300 Mbit/s: 0.03 %

**netem on the sender for all transfers: `loss 1%`** (on top of the real path).

Median goodput. File rows: same random file, disk to disk, clock stops when the receiver has it all. Memory rows: iperf3, 10 s, what the path gives plain TCP. CPU: cores busy on sender/receiver during the transfer (whole host).

| Tool | Kind | Size | Mbit/s | min-max | runs ok | CPU send/recv (cores) |
|---|---|---|---|---|---|---|
| sct | file, encrypted (QUIC/TLS 1.3) | 1000 MB | 539 | 517-547 | 3/3 | 0.45 / 0.82 |
| sct-bbr | file, encrypted (QUIC/TLS 1.3), SCT_CC=bbr | 1000 MB | 536 | 517-562 | 3/3 | 0.46 / 0.79 |
| sct-cubic | file, encrypted (QUIC/TLS 1.3), SCT_CC=cubic | 1000 MB | failed | - | 0/3 | - |
| sct-sci-cwnd1.0 | file, encrypted (QUIC/TLS 1.3), SCT_CC=sci SCT_CC_CWND_GAIN=1.0 | 1000 MB | 259 | 254-460 | 3/3 | 0.25 / 0.48 |
| sct-sci-cwnd0.8 | file, encrypted (QUIC/TLS 1.3), SCT_CC=sci SCT_CC_CWND_GAIN=0.8 | 1000 MB | failed | - | 0/3 | - |
| tls-file | file, encrypted (TCP/TLS) | 1000 MB | 765 | 706-885 | 3/3 | 0.12 / 0.26 |
| tcp-file | file, plain TCP | 1000 MB | 853 | 785-884 | 3/3 | 0.07 / 0.16 |
| rsync | file, encrypted (SSH) | 1000 MB | 142 | 120-154 | 3/3 | 0.08 / 0.13 |
| tcp-cubic-1 | memory, plain TCP | stream | 4 | 3-4 | 3/3 | - |
| tcp-cubic-8 | memory, plain TCP, 8 streams | stream | 30 | 28-57 | 3/3 | - |
| tcp-bbr-1 | memory, plain TCP | stream | 679 | 678-711 | 3/3 | - |

sct QUIC counters (median over its transfers):

- RTT 82.3 ms, congestion window 10.9 MB, MTU 1452 B, parallel streams 16
- lost packets 152521 of 858091 (17.77 %), congestion events 6029
- UDP datagrams per send call 9.2 (1.0 = no GSO batching)
- receiver kernel: 456637 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.

sct-bbr QUIC counters (median over its transfers):

- RTT 82.7 ms, congestion window 57.7 MB, MTU 1452 B, parallel streams 16
- lost packets 250305 of 956698 (26.16 %), congestion events 8554
- UDP datagrams per send call 9.8 (1.0 = no GSO batching)
- receiver kernel: 485945 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.

sct-sci-cwnd1.0 QUIC counters (median over its transfers):

- RTT 82.6 ms, congestion window 4.4 MB, MTU 1452 B, parallel streams 16
- lost packets 30534 of 735838 (4.15 %), congestion events 3619
- UDP datagrams per send call 7.6 (1.0 = no GSO batching)
- receiver kernel: 401852 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.

TCP file transfers: median retransmitted segments 0.97 % (compare with sct's loss above).

- 1000 MB: sct reached 0.70x the goodput of TLS over TCP (same file, disk to disk).
- 1000 MB: sct reached 0.63x the goodput of plain TCP (same file, disk to disk).
- 1000 MB: sct reached 3.78x the goodput of rsync over SSH (same file, disk to disk).

Aspera was not measured. Do not quote these numbers as a comparison with it.
