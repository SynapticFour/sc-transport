# sct benchmark: Frankfurt, DE -> Johannesburg, ZA

2026-12-19 20:06 UTC, commit `69176b39b2`, Vultr vc2-2c-4gb, ping ? ms, UDP loss at 300 Mbit/s: 8.11 %

Median goodput. File rows: same random file, disk to disk, clock stops when the receiver has it all. Memory rows: iperf3, 10 s, what the path gives plain TCP. CPU: cores busy on sender/receiver during the transfer (whole host).

| Tool | Kind | Size | Mbit/s | min-max | runs ok | CPU send/recv (cores) |
|---|---|---|---|---|---|---|
| sct | file, encrypted (QUIC/TLS 1.3) | 100 MB | 146 | 138-147 | 3/3 | 0.16 / 0.19 |
| tls-file | file, encrypted (TCP/TLS) | 100 MB | 246 | 244-251 | 3/3 | 0.05 / 0.07 |
| tcp-file | file, plain TCP | 100 MB | 284 | 280-285 | 3/3 | 0.04 / 0.06 |
| rsync | file, encrypted (SSH) | 100 MB | 63 | 63-63 | 3/3 | 0.05 / 0.08 |
| sct | file, encrypted (QUIC/TLS 1.3) | 1000 MB | 271 | 240-281 | 3/3 | 0.37 / 0.61 |
| tls-file | file, encrypted (TCP/TLS) | 1000 MB | 648 | 631-771 | 3/3 | 0.12 / 0.30 |
| tcp-file | file, plain TCP | 1000 MB | 452 | 450-462 | 3/3 | 0.06 / 0.22 |
| rsync | file, encrypted (SSH) | 1000 MB | 88 | 88-89 | 3/3 | 0.07 / 0.10 |
| tcp-cubic-1 | memory, plain TCP | stream | 861 | 849-862 | 3/3 | - |
| tcp-cubic-8 | memory, plain TCP, 8 streams | stream | 4122 | 3696-4281 | 3/3 | - |
| tcp-bbr-1 | memory, plain TCP | stream | 843 | 428-843 | 3/3 | - |

sct QUIC counters (median over sct transfers):

- RTT 171.1 ms, congestion window 10.5 MB, MTU 1452 B, parallel streams 16
- lost packets 29768 of 417808 (7.12 %), congestion events 2882
- UDP datagrams per send call 7.2 (1.0 = no GSO batching)

- 100 MB: sct reached 0.59x the goodput of TLS over TCP (same file, disk to disk).
- 100 MB: sct reached 0.51x the goodput of plain TCP (same file, disk to disk).
- 100 MB: sct reached 2.31x the goodput of rsync over SSH (same file, disk to disk).
- 1000 MB: sct reached 0.42x the goodput of TLS over TCP (same file, disk to disk).
- 1000 MB: sct reached 0.60x the goodput of plain TCP (same file, disk to disk).
- 1000 MB: sct reached 3.08x the goodput of rsync over SSH (same file, disk to disk).

Aspera was not measured. Do not quote these numbers as a comparison with it.
