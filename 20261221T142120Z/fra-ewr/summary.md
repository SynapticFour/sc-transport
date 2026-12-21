# sct benchmark: Frankfurt, DE -> New Jersey, US

2026-12-21 14:23 UTC, commit `5cb9716f20`, Vultr vhp-2c-4gb-amd, ping ? ms, UDP loss at 300 Mbit/s: 0.12 %

CPUs: sender 2 x AMD EPYC-Genoa Processor, receiver 2 x AMD EPYC-Milan Processor

Median goodput. File rows: same random file, disk to disk, clock stops when the receiver has it all. Memory rows: iperf3, 10 s, what the path gives plain TCP. CPU: cores busy on sender/receiver during the transfer (whole host).

| Tool | Kind | Size | Mbit/s | min-max | runs ok | CPU send/recv (cores) | recv busiest thread |
|---|---|---|---|---|---|---|---|
| sct | file, encrypted (QUIC/TLS 1.3) | 1000 MB | 326 | 322-335 | 3/3 | 0.31 / 0.67 | 0.23 core |
| tls-file | file, encrypted (TCP/TLS) | 1000 MB | 1684 | 1553-1707 | 3/3 | 0.16 / 0.39 | - |
| tcp-file | file, plain TCP | 1000 MB | 1748 | 1747-1758 | 3/3 | 0.08 / 0.27 | - |
| rsync | file, encrypted (SSH) | 1000 MB | 191 | 188-192 | 3/3 | 0.06 / 0.14 | - |
| tcp-cubic-1 | memory, plain TCP | stream | 2032 | 2031-2040 | 3/3 | - | - |
| tcp-cubic-8 | memory, plain TCP, 8 streams | stream | 5341 | 5312-5351 | 3/3 | - | - |
| tcp-bbr-1 | memory, plain TCP | stream | 1983 | 1976-2051 | 3/3 | - | - |

sct QUIC counters (median over its transfers):

- RTT 97.5 ms, congestion window 5.2 MB, MTU 1452 B, parallel streams 16
- lost packets 4609 of 710025 (0.65 %), congestion events 751
- UDP datagrams per send call 4.0 (1.0 = no GSO batching)
- receiver kernel: 597926 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.
- sender qdisc dropped 0 packets, sender NIC tx_dropped 0, receiver NIC rx_dropped 0 (loss before the wire, compare with lost packets above).

TCP file transfers: median retransmitted segments 0.00 % (compare with sct's loss above).

- 1000 MB: sct reached 0.19x the goodput of TLS over TCP (same file, disk to disk).
- 1000 MB: sct reached 0.19x the goodput of plain TCP (same file, disk to disk).
- 1000 MB: sct reached 1.70x the goodput of rsync over SSH (same file, disk to disk).

Aspera was not measured. Do not quote these numbers as a comparison with it.
