# sct benchmark: Frankfurt, DE -> New Jersey, US

2026-12-19 20:27 UTC, commit `69176b39b2`, Vultr vc2-2c-4gb, ping ? ms, UDP loss at 300 Mbit/s: 0.34 %

Median goodput. File rows: same random file, disk to disk, clock stops when the receiver has it all. Memory rows: iperf3, 10 s, what the path gives plain TCP. CPU: cores busy on sender/receiver during the transfer (whole host).

| Tool | Kind | Size | Mbit/s | min-max | runs ok | CPU send/recv (cores) |
|---|---|---|---|---|---|---|
| sct | file, encrypted (QUIC/TLS 1.3) | 100 MB | 231 | 227-253 | 3/3 | 0.18 / 0.24 |
| tls-file | file, encrypted (TCP/TLS) | 100 MB | 534 | 518-543 | 3/3 | 0.09 / 0.10 |
| tcp-file | file, plain TCP | 100 MB | 603 | 573-609 | 3/3 | 0.07 / 0.08 |
| rsync | file, encrypted (SSH) | 100 MB | 129 | 126-131 | 3/3 | 0.09 / 0.12 |
| sct | file, encrypted (QUIC/TLS 1.3) | 1000 MB | 398 | 389-419 | 3/3 | 0.45 / 0.85 |
| tls-file | file, encrypted (TCP/TLS) | 1000 MB | 1547 | 1520-1633 | 3/3 | 0.29 / 0.48 |
| tcp-file | file, plain TCP | 1000 MB | 1695 | 1611-1744 | 3/3 | 0.14 / 0.30 |
| rsync | file, encrypted (SSH) | 1000 MB | 189 | 176-189 | 3/3 | 0.13 / 0.19 |
| tcp-cubic-1 | memory, plain TCP | stream | 1938 | 1870-2024 | 3/3 | - |
| tcp-cubic-8 | memory, plain TCP, 8 streams | stream | 5624 | 5387-5630 | 3/3 | - |
| tcp-bbr-1 | memory, plain TCP | stream | 1952 | 1866-2026 | 3/3 | - |

sct QUIC counters (median over sct transfers):

- RTT 83.1 ms, congestion window 7.5 MB, MTU 1452 B, parallel streams 16
- lost packets 117545 of 505554 (23.25 %), congestion events 2474
- UDP datagrams per send call 9.5 (1.0 = no GSO batching)

- 100 MB: sct reached 0.43x the goodput of TLS over TCP (same file, disk to disk).
- 100 MB: sct reached 0.38x the goodput of plain TCP (same file, disk to disk).
- 100 MB: sct reached 1.79x the goodput of rsync over SSH (same file, disk to disk).
- 1000 MB: sct reached 0.26x the goodput of TLS over TCP (same file, disk to disk).
- 1000 MB: sct reached 0.23x the goodput of plain TCP (same file, disk to disk).
- 1000 MB: sct reached 2.11x the goodput of rsync over SSH (same file, disk to disk).

Aspera was not measured. Do not quote these numbers as a comparison with it.
