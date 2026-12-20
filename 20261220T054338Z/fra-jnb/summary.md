# sct benchmark: Frankfurt, DE -> Johannesburg, ZA

2026-12-20 05:46 UTC, commit `5e59aa6b04`, Vultr vc2-2c-4gb, ping ? ms, UDP loss at 300 Mbit/s: 0 %

Median goodput. File rows: same random file, disk to disk, clock stops when the receiver has it all. Memory rows: iperf3, 10 s, what the path gives plain TCP. CPU: cores busy on sender/receiver during the transfer (whole host).

| Tool | Kind | Size | Mbit/s | min-max | runs ok | CPU send/recv (cores) |
|---|---|---|---|---|---|---|
| sct | file, encrypted (QUIC/TLS 1.3) | 100 MB | 160 | 155-166 | 3/3 | 0.14 / 0.17 |
| tls-file | file, encrypted (TCP/TLS) | 100 MB | 262 | 2-262 | 3/3 | 0.05 / 0.05 |
| tcp-file | file, plain TCP | 100 MB | 284 | 281-284 | 3/3 | 0.04 / 0.04 |
| rsync | file, encrypted (SSH) | 100 MB | 64 | 63-64 | 3/3 | 0.07 / 0.04 |
| sct | file, encrypted (QUIC/TLS 1.3) | 1000 MB | 364 | 362-365 | 3/3 | 0.40 / 0.58 |
| tls-file | file, encrypted (TCP/TLS) | 1000 MB | 779 | 775-782 | 3/3 | 0.18 / 0.23 |
| tcp-file | file, plain TCP | 1000 MB | 820 | 820-820 | 2/3 | 0.11 / 0.17 |
| rsync | file, encrypted (SSH) | 1000 MB | 89 | 89-89 | 2/3 | 0.07 / 0.06 |
| tcp-cubic-1 | memory, plain TCP | stream | 850 | 836-854 | 3/3 | - |
| tcp-cubic-8 | memory, plain TCP, 8 streams | stream | 4545 | 3286-5004 | 3/3 | - |
| tcp-bbr-1 | memory, plain TCP | stream | 845 | 845-857 | 3/3 | - |

sct QUIC counters (median over sct transfers):

- RTT 171.4 ms, congestion window 13.4 MB, MTU 1452 B, parallel streams 16
- lost packets 88248 of 476610 (18.52 %), congestion events 4302
- UDP datagrams per send call 9.0 (1.0 = no GSO batching)
- receiver kernel: 335387 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.

TCP file transfers: median retransmitted segments 0.00 % (compare with sct's loss above).

- 100 MB: sct reached 0.61x the goodput of TLS over TCP (same file, disk to disk).
- 100 MB: sct reached 0.56x the goodput of plain TCP (same file, disk to disk).
- 100 MB: sct reached 2.51x the goodput of rsync over SSH (same file, disk to disk).
- 1000 MB: sct reached 0.47x the goodput of TLS over TCP (same file, disk to disk).
- 1000 MB: sct reached 0.44x the goodput of plain TCP (same file, disk to disk).
- 1000 MB: sct reached 4.11x the goodput of rsync over SSH (same file, disk to disk).

Aspera was not measured. Do not quote these numbers as a comparison with it.
