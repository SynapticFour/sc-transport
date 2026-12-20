# sct benchmark: Frankfurt, DE -> New Jersey, US

2026-12-20 06:15 UTC, commit `5e59aa6b04`, Vultr vc2-2c-4gb, ping ? ms, UDP loss at 300 Mbit/s: 0.01 %

Median goodput. File rows: same random file, disk to disk, clock stops when the receiver has it all. Memory rows: iperf3, 10 s, what the path gives plain TCP. CPU: cores busy on sender/receiver during the transfer (whole host).

| Tool | Kind | Size | Mbit/s | min-max | runs ok | CPU send/recv (cores) |
|---|---|---|---|---|---|---|
| sct | file, encrypted (QUIC/TLS 1.3) | 100 MB | 227 | 226-231 | 3/3 | 0.19 / 0.29 |
| tls-file | file, encrypted (TCP/TLS) | 100 MB | 518 | 497-519 | 3/3 | 0.09 / 0.11 |
| tcp-file | file, plain TCP | 100 MB | 579 | 579-588 | 3/3 | 0.07 / 0.08 |
| rsync | file, encrypted (SSH) | 100 MB | 127 | 126-128 | 3/3 | 0.10 / 0.11 |
| sct | file, encrypted (QUIC/TLS 1.3) | 1000 MB | 356 | 352-374 | 3/3 | 0.49 / 0.82 |
| tls-file | file, encrypted (TCP/TLS) | 1000 MB | 1536 | 1504-1567 | 3/3 | 0.34 / 0.49 |
| tcp-file | file, plain TCP | 1000 MB | 1602 | 1594-1680 | 3/3 | 0.16 / 0.29 |
| rsync | file, encrypted (SSH) | 1000 MB | 180 | 176-180 | 3/3 | 0.13 / 0.17 |
| tcp-cubic-1 | memory, plain TCP | stream | 1859 | 1858-1879 | 3/3 | - |
| tcp-cubic-8 | memory, plain TCP, 8 streams | stream | 4666 | 4296-4779 | 3/3 | - |
| tcp-bbr-1 | memory, plain TCP | stream | 1931 | 1811-1946 | 3/3 | - |

sct QUIC counters (median over sct transfers):

- RTT 84.4 ms, congestion window 7.0 MB, MTU 1452 B, parallel streams 16
- lost packets 61964 of 449979 (13.77 %), congestion events 3650
- UDP datagrams per send call 7.7 (1.0 = no GSO batching)
- receiver kernel: 321400 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.

TCP file transfers: median retransmitted segments 0.00 % (compare with sct's loss above).

- 100 MB: sct reached 0.44x the goodput of TLS over TCP (same file, disk to disk).
- 100 MB: sct reached 0.39x the goodput of plain TCP (same file, disk to disk).
- 100 MB: sct reached 1.79x the goodput of rsync over SSH (same file, disk to disk).
- 1000 MB: sct reached 0.23x the goodput of TLS over TCP (same file, disk to disk).
- 1000 MB: sct reached 0.22x the goodput of plain TCP (same file, disk to disk).
- 1000 MB: sct reached 1.98x the goodput of rsync over SSH (same file, disk to disk).

Aspera was not measured. Do not quote these numbers as a comparison with it.
