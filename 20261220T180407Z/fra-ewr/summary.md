# sct benchmark: Frankfurt, DE -> New Jersey, US

2026-12-20 18:06 UTC, commit `972079a115`, Vultr vc2-2c-4gb, ping ? ms, UDP loss at 300 Mbit/s: 0.01 %

Median goodput. File rows: same random file, disk to disk, clock stops when the receiver has it all. Memory rows: iperf3, 10 s, what the path gives plain TCP. CPU: cores busy on sender/receiver during the transfer (whole host).

| Tool | Kind | Size | Mbit/s | min-max | runs ok | CPU send/recv (cores) |
|---|---|---|---|---|---|---|
| sct | file, encrypted (QUIC/TLS 1.3) | 1000 MB | 515 | 514-522 | 3/3 | 0.38 / 0.89 |
| sct-sci-nogso | file, encrypted (QUIC/TLS 1.3), SCT_CC=sci SCT_GSO=0 | 1000 MB | 543 | 503-566 | 3/3 | 0.61 / 0.94 |
| sct-sci-cwnd1.0-nogso | file, encrypted (QUIC/TLS 1.3), SCT_CC=sci SCT_CC_CWND_GAIN=1.0 SCT_GSO=0 | 1000 MB | 521 | 491-532 | 3/3 | 0.55 / 0.95 |
| tls-file | file, encrypted (TCP/TLS) | 1000 MB | 1559 | 1522-1575 | 3/3 | 0.19 / 0.59 |
| tcp-file | file, plain TCP | 1000 MB | 1659 | 1573-1664 | 3/3 | 0.08 / 0.42 |
| rsync | file, encrypted (SSH) | 1000 MB | 182 | 181-182 | 3/3 | 0.07 / 0.23 |
| tcp-cubic-1 | memory, plain TCP | stream | 1900 | 1897-1901 | 3/3 | - |
| tcp-cubic-8 | memory, plain TCP, 8 streams | stream | 4852 | 4667-5440 | 3/3 | - |
| tcp-bbr-1 | memory, plain TCP | stream | 1934 | 1924-1947 | 3/3 | - |

sct QUIC counters (median over its transfers):

- RTT 91.1 ms, congestion window 12.4 MB, MTU 1452 B, parallel streams 16
- lost packets 190314 of 895856 (21.24 %), congestion events 4724
- UDP datagrams per send call 7.8 (1.0 = no GSO batching)
- receiver kernel: 406917 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.
- sender qdisc dropped 0 packets, sender NIC tx_dropped 0, receiver NIC rx_dropped 0 (loss before the wire, compare with lost packets above).

sct-sci-nogso QUIC counters (median over its transfers):

- RTT 86.1 ms, congestion window 11.0 MB, MTU 1452 B, parallel streams 16
- lost packets 198401 of 903827 (21.95 %), congestion events 4854
- UDP datagrams per send call 1.0 (1.0 = no GSO batching)
- receiver kernel: 361314 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.
- sender qdisc dropped 0 packets, sender NIC tx_dropped 0, receiver NIC rx_dropped 0 (loss before the wire, compare with lost packets above).

sct-sci-cwnd1.0-nogso QUIC counters (median over its transfers):

- RTT 88.5 ms, congestion window 7.1 MB, MTU 1452 B, parallel streams 16
- lost packets 40194 of 745545 (5.39 %), congestion events 1568
- UDP datagrams per send call 1.0 (1.0 = no GSO batching)
- receiver kernel: 395181 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.
- sender qdisc dropped 0 packets, sender NIC tx_dropped 0, receiver NIC rx_dropped 0 (loss before the wire, compare with lost packets above).

TCP file transfers: median retransmitted segments 0.01 % (compare with sct's loss above).

- 1000 MB: sct reached 0.33x the goodput of TLS over TCP (same file, disk to disk).
- 1000 MB: sct reached 0.31x the goodput of plain TCP (same file, disk to disk).
- 1000 MB: sct reached 2.83x the goodput of rsync over SSH (same file, disk to disk).

Aspera was not measured. Do not quote these numbers as a comparison with it.
