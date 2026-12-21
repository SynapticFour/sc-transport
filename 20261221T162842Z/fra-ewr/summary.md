# sct benchmark: Frankfurt, DE -> New Jersey, US

2026-12-21 16:30 UTC, commit `14cc0af938`, Vultr vhp-4c-8gb-amd, ping ? ms, UDP loss at 300 Mbit/s: 1.16 %

CPUs: sender 4 x AMD EPYC-Rome Processor, receiver 4 x AMD EPYC-Milan Processor

Median goodput. File rows: same random file, disk to disk, clock stops when the receiver has it all. Memory rows: iperf3, 10 s, what the path gives plain TCP. CPU: cores busy on sender/receiver during the transfer (whole host).

| Tool | Kind | Size | Mbit/s | min-max | runs ok | CPU send/recv (cores) | recv busiest thread |
|---|---|---|---|---|---|---|---|
| sct | file, encrypted (QUIC/TLS 1.3) | 1000 MB | 394 | 384-394 | 3/3 | 0.43 / 0.82 | 0.14 core |
| sct-sci-lanes2 | file, encrypted (QUIC/TLS 1.3), SCT_CC=sci SCT_LANES=2 | 1000 MB | 644 | 642-676 | 3/3 | 0.61 / 1.25 | 0.19 core |
| sct-sci-lanes4 | file, encrypted (QUIC/TLS 1.3), SCT_CC=sci SCT_LANES=4 | 1000 MB | 972 | 935-1000 | 3/3 | 0.74 / 1.39 | 0.22 core |
| sct-sci-lanes8 | file, encrypted (QUIC/TLS 1.3), SCT_CC=sci SCT_LANES=8 | 1000 MB | 1117 | 1116-1123 | 3/3 | 0.81 / 1.33 | 0.21 core |
| sct-sci-lanes16 | file, encrypted (QUIC/TLS 1.3), SCT_CC=sci SCT_LANES=16 | 1000 MB | 919 | 901-938 | 3/3 | 0.77 / 1.17 | 0.19 core |
| sct-sci-lanes32 | file, encrypted (QUIC/TLS 1.3), SCT_CC=sci SCT_LANES=32 | 1000 MB | 787 | 726-841 | 3/3 | 0.64 / 1.10 | 0.18 core |
| tls-file | file, encrypted (TCP/TLS) | 1000 MB | 1578 | 1375-1597 | 3/3 | 0.33 / 0.46 | - |
| tcp-file | file, plain TCP | 1000 MB | 1730 | 1646-1742 | 3/3 | 0.13 / 0.30 | - |
| rsync | file, encrypted (SSH) | 1000 MB | 186 | 184-186 | 3/3 | 0.08 / 0.17 | - |
| sct | file, encrypted (QUIC/TLS 1.3) | 4000 MB | 408 | 405-423 | 3/3 | 0.48 / 1.00 | 0.17 core |
| sct-sci-lanes2 | file, encrypted (QUIC/TLS 1.3), SCT_CC=sci SCT_LANES=2 | 4000 MB | 725 | 424-754 | 3/3 | 0.75 / 1.61 | 0.27 core |
| sct-sci-lanes4 | file, encrypted (QUIC/TLS 1.3), SCT_CC=sci SCT_LANES=4 | 4000 MB | 1219 | 1190-1223 | 3/3 | 1.06 / 1.99 | 0.34 core |
| sct-sci-lanes8 | file, encrypted (QUIC/TLS 1.3), SCT_CC=sci SCT_LANES=8 | 4000 MB | 1398 | 1330-1443 | 3/3 | 1.10 / 2.03 | 0.35 core |
| sct-sci-lanes16 | file, encrypted (QUIC/TLS 1.3), SCT_CC=sci SCT_LANES=16 | 4000 MB | 1348 | 1317-1361 | 3/3 | 1.15 / 2.00 | 0.34 core |
| sct-sci-lanes32 | file, encrypted (QUIC/TLS 1.3), SCT_CC=sci SCT_LANES=32 | 4000 MB | 1244 | 1157-1291 | 3/3 | 1.13 / 1.95 | 0.34 core |
| tls-file | file, encrypted (TCP/TLS) | 4000 MB | 1871 | 1844-1877 | 3/3 | 0.49 / 0.81 | - |
| tcp-file | file, plain TCP | 4000 MB | 1958 | 1887-1978 | 3/3 | 0.15 / 0.52 | - |
| rsync | file, encrypted (SSH) | 4000 MB | 190 | 187-191 | 3/3 | 0.08 / 0.17 | - |
| tcp-cubic-1 | memory, plain TCP | stream | 1957 | 1945-1977 | 3/3 | - | - |
| tcp-cubic-8 | memory, plain TCP, 8 streams | stream | 5774 | 5726-6196 | 3/3 | - | - |
| tcp-bbr-1 | memory, plain TCP | stream | 1924 | 1923-1943 | 3/3 | - | - |

sct QUIC counters (median over its transfers):

- RTT 93.0 ms, congestion window 6.8 MB, MTU 1452 B, parallel streams 16
- lost packets 23640 of 1787045 (1.32 %), congestion events 2554
- UDP datagrams per send call 5.5 (1.0 = no GSO batching)
- receiver kernel: 1272456 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.
- sender qdisc dropped 0 packets, sender NIC tx_dropped 0, receiver NIC rx_dropped 0 (loss before the wire, compare with lost packets above).

sct-sci-lanes2 QUIC counters (median over its transfers):

- RTT 84.9 ms, congestion window 13.9 MB, MTU 1452 B, parallel streams 16
- lost packets 37736 of 1801176 (2.10 %), congestion events 5308
- UDP datagrams per send call 6.6 (1.0 = no GSO batching)
- receiver kernel: 1156556 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.
- sender qdisc dropped 0 packets, sender NIC tx_dropped 0, receiver NIC rx_dropped 0 (loss before the wire, compare with lost packets above).

sct-sci-lanes4 QUIC counters (median over its transfers):

- RTT 83.5 ms, congestion window 25.6 MB, MTU 1452 B, parallel streams 16
- lost packets 169409 of 1932911 (8.76 %), congestion events 17905
- UDP datagrams per send call 8.0 (1.0 = no GSO batching)
- receiver kernel: 1070432 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.
- sender qdisc dropped 0 packets, sender NIC tx_dropped 0, receiver NIC rx_dropped 0 (loss before the wire, compare with lost packets above).

sct-sci-lanes8 QUIC counters (median over its transfers):

- RTT 84.0 ms, congestion window 39.4 MB, MTU 1452 B, parallel streams 16
- lost packets 259114 of 2022565 (12.81 %), congestion events 18256
- UDP datagrams per send call 8.0 (1.0 = no GSO batching)
- receiver kernel: 1077782 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.
- sender qdisc dropped 0 packets, sender NIC tx_dropped 0, receiver NIC rx_dropped 0 (loss before the wire, compare with lost packets above).

sct-sci-lanes16 QUIC counters (median over its transfers):

- RTT 88.7 ms, congestion window 52.8 MB, MTU 1452 B, parallel streams 16
- lost packets 315840 of 2079083 (15.19 %), congestion events 18788
- UDP datagrams per send call 7.6 (1.0 = no GSO batching)
- receiver kernel: 848697 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.
- sender qdisc dropped 0 packets, sender NIC tx_dropped 0, receiver NIC rx_dropped 0 (loss before the wire, compare with lost packets above).

sct-sci-lanes32 QUIC counters (median over its transfers):

- RTT 105.0 ms, congestion window 54.6 MB, MTU 1452 B, parallel streams 16
- lost packets 253827 of 2017082 (12.58 %), congestion events 18086
- UDP datagrams per send call 7.0 (1.0 = no GSO batching)
- receiver kernel: 801791 UDP datagrams in (GRO may merge several), 0 dropped for a full socket buffer (0.00 %); sender SndbufErrors 0. Drops here are loss made on the host, not in the network.
- sender qdisc dropped 0 packets, sender NIC tx_dropped 0, receiver NIC rx_dropped 0 (loss before the wire, compare with lost packets above).

TCP file transfers: median retransmitted segments 0.00 % (compare with sct's loss above).

- 1000 MB: sct reached 0.25x the goodput of TLS over TCP (same file, disk to disk).
- 1000 MB: sct reached 0.23x the goodput of plain TCP (same file, disk to disk).
- 1000 MB: sct reached 2.12x the goodput of rsync over SSH (same file, disk to disk).
- 4000 MB: sct reached 0.22x the goodput of TLS over TCP (same file, disk to disk).
- 4000 MB: sct reached 0.21x the goodput of plain TCP (same file, disk to disk).
- 4000 MB: sct reached 2.14x the goodput of rsync over SSH (same file, disk to disk).

Aspera was not measured. Do not quote these numbers as a comparison with it.
