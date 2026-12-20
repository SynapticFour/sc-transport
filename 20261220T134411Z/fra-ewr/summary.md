# sct benchmark: Frankfurt, DE -> New Jersey, US

2026-12-20 13:46 UTC, commit `63c4e28949`, Vultr vc2-2c-4gb, ping ? ms, UDP loss at 300 Mbit/s: 0.0 %

Median goodput. File rows: same random file, disk to disk, clock stops when the receiver has it all. Memory rows: iperf3, 10 s, what the path gives plain TCP. CPU: cores busy on sender/receiver during the transfer (whole host).

UDP ladder: iperf3, 10 s per step, 1400-byte datagrams. Loss that starts at one rate and grows with it, while TCP gets more, points at a UDP limit on the path.

| Offered Mbit/s | Flows | Sent Mbit/s | Received Mbit/s | Loss | Jitter ms |
|---|---|---|---|---|---|
| 300 | 1 | 300.0 | 299.8 | 0.07 % | 0.02 |
| 500 | 1 | 499.9 | 494.7 | 1.04 % | 0.016 |
| 700 | 1 | 621.6 | 532.3 | 14.37 % | 0.014 |
| 900 | 1 | 611.9 | 553.7 | 9.51 % | 0.013 |
| 1200 | 1 | 589.5 | 530.0 | 10.09 % | 0.022 |
| 1200 | 4 | 644.8 | 644.2 | 0.1 % | 0.099 |

| Tool | Kind | Size | Mbit/s | min-max | runs ok | CPU send/recv (cores) |
|---|---|---|---|---|---|---|
| tcp-cubic-1 | memory, plain TCP | stream | 1928 | 1910-1945 | 2/2 | - |
| tcp-cubic-8 | memory, plain TCP, 8 streams | stream | 4973 | 4758-5189 | 2/2 | - |
| tcp-bbr-1 | memory, plain TCP | stream | 1975 | 1964-1987 | 2/2 | - |


Aspera was not measured. Do not quote these numbers as a comparison with it.
