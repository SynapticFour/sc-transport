# sct benchmark: Frankfurt, DE -> New Jersey, US

2026-12-20 14:24 UTC, commit `26186e5177`, Vultr vc2-2c-4gb, ping ? ms, UDP loss at 300 Mbit/s: 0.48 %

**sender qdisc for all transfers: `fq`**

Median goodput. File rows: same random file, disk to disk, clock stops when the receiver has it all. Memory rows: iperf3, 10 s, what the path gives plain TCP. CPU: cores busy on sender/receiver during the transfer (whole host).

| Tool | Kind | Size | Mbit/s | min-max | runs ok | CPU send/recv (cores) |
|---|---|---|---|---|---|---|
| sct | file, encrypted (QUIC/TLS 1.3) | 1000 MB | 298 | 297-298 | 3/3 | 0.42 / 0.81 |
| sct-sci-cwnd1.0 | file, encrypted (QUIC/TLS 1.3), SCT_CC=sci SCT_CC_CWND_GAIN=1.0 | 1000 MB | 254 | 238-285 | 3/3 | 0.34 / 0.67 |
| tls-file | file, encrypted (TCP/TLS) | 1000 MB | 1546 | 1513-1581 | 3/3 | 0.28 / 0.50 |
| tcp-file | file, plain TCP | 1000 MB | 1627 | 1581-1721 | 3/3 | 0.19 / 0.34 |
| rsync | file, encrypted (SSH) | 1000 MB | 180 | 180-183 | 3/3 | 0.12 / 0.16 |
| tcp-cubic-1 | memory, plain TCP | stream | 1878 | 1858-1901 | 3/3 | - |
| tcp-cubic-8 | memory, plain TCP, 8 streams | stream | 4497 | 4365-4836 | 3/3 | - |
| tcp-bbr-1 | memory, plain TCP | stream | 1922 | 1904-1923 | 3/3 | - |

sct QUIC counters (median over its transfers):

- RTT 84.2 ms, congestion window 5.7 MB, MTU 1452 B, parallel streams 16
- lost packets 239563 of 945083 (25.35 %), congestion events 9627
- UDP datagrams per send call 9.1 (1.0 = no GSO batching)
- receiver kernel: 823911 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 43. Drops here are loss made on the host, not in the network.
- sender qdisc dropped 0 packets, sender NIC tx_dropped 0, receiver NIC rx_dropped 0 (loss before the wire, compare with lost packets above).

sct-sci-cwnd1.0 QUIC counters (median over its transfers):

- RTT 84.8 ms, congestion window 3.8 MB, MTU 1452 B, parallel streams 16
- lost packets 61173 of 766563 (7.98 %), congestion events 6138
- UDP datagrams per send call 7.7 (1.0 = no GSO batching)
- receiver kernel: 574722 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.
- sender qdisc dropped 0 packets, sender NIC tx_dropped 0, receiver NIC rx_dropped 0 (loss before the wire, compare with lost packets above).

TCP file transfers: median retransmitted segments 0.01 % (compare with sct's loss above).

- 1000 MB: sct reached 0.19x the goodput of TLS over TCP (same file, disk to disk).
- 1000 MB: sct reached 0.18x the goodput of plain TCP (same file, disk to disk).
- 1000 MB: sct reached 1.65x the goodput of rsync over SSH (same file, disk to disk).

Aspera was not measured. Do not quote these numbers as a comparison with it.
