# sct benchmark: Frankfurt, DE -> New Jersey, US

2026-12-21 14:11 UTC, commit `5cb9716f20`, Vultr vc2-2c-4gb, ping ? ms, UDP loss at 300 Mbit/s: 0.1 %

CPUs: sender 2 x Intel Xeon Processor (Skylake, IBRS), receiver 2 x Intel Xeon Processor (Skylake, IBRS)

Median goodput. File rows: same random file, disk to disk, clock stops when the receiver has it all. Memory rows: iperf3, 10 s, what the path gives plain TCP. CPU: cores busy on sender/receiver during the transfer (whole host).

| Tool | Kind | Size | Mbit/s | min-max | runs ok | CPU send/recv (cores) | recv busiest thread |
|---|---|---|---|---|---|---|---|
| sct | file, encrypted (QUIC/TLS 1.3) | 1000 MB | 335 | 321-349 | 3/3 | 0.41 / 0.80 | 0.28 core |
| tls-file | file, encrypted (TCP/TLS) | 1000 MB | 1623 | 1618-1646 | 3/3 | 0.31 / 0.50 | - |
| tcp-file | file, plain TCP | 1000 MB | 1717 | 1661-1751 | 3/3 | 0.15 / 0.34 | - |
| rsync | file, encrypted (SSH) | 1000 MB | 187 | 186-190 | 3/3 | 0.12 / 0.15 | - |
| tcp-cubic-1 | memory, plain TCP | stream | 2013 | 1981-2019 | 3/3 | - | - |
| tcp-cubic-8 | memory, plain TCP, 8 streams | stream | 5853 | 5690-6042 | 3/3 | - | - |
| tcp-bbr-1 | memory, plain TCP | stream | 2014 | 1983-2030 | 3/3 | - | - |

sct QUIC counters (median over its transfers):

- RTT 82.2 ms, congestion window 7.4 MB, MTU 1452 B, parallel streams 16
- lost packets 139282 of 844783 (16.49 %), congestion events 8599
- UDP datagrams per send call 8.1 (1.0 = no GSO batching)
- receiver kernel: 717150 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.
- sender qdisc dropped 0 packets, sender NIC tx_dropped 0, receiver NIC rx_dropped 0 (loss before the wire, compare with lost packets above).

TCP file transfers: median retransmitted segments 0.03 % (compare with sct's loss above).

- 1000 MB: sct reached 0.21x the goodput of TLS over TCP (same file, disk to disk).
- 1000 MB: sct reached 0.19x the goodput of plain TCP (same file, disk to disk).
- 1000 MB: sct reached 1.79x the goodput of rsync over SSH (same file, disk to disk).

Aspera was not measured. Do not quote these numbers as a comparison with it.
