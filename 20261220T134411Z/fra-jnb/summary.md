# sct benchmark: Frankfurt, DE -> Johannesburg, ZA

2026-12-20 13:50 UTC, commit `63c4e28949`, Vultr vc2-2c-4gb, ping ? ms, UDP loss at 300 Mbit/s: 0 %

Median goodput. File rows: same random file, disk to disk, clock stops when the receiver has it all. Memory rows: iperf3, 10 s, what the path gives plain TCP. CPU: cores busy on sender/receiver during the transfer (whole host).

UDP ladder: iperf3, 10 s per step, 1400-byte datagrams. Loss that starts at one rate and grows with it, while TCP gets more, points at a UDP limit on the path.

| Offered Mbit/s | Flows | Sent Mbit/s | Received Mbit/s | Loss | Jitter ms |
|---|---|---|---|---|---|
| 300 | 1 | 300.0 | 299.9 | 0.05 % | 0.025 |
| 500 | 1 | 499.9 | 497.3 | 0.52 % | 0.023 |
| 700 | 1 | 594.2 | 582.2 | 2.02 % | 0.022 |
| 900 | 1 | 601.0 | 567.6 | 5.56 % | 0.026 |
| 1200 | 1 | 591.6 | 574.4 | 2.9 % | 0.022 |
| 1200 | 4 | 642.5 | 642.4 | 0.02 % | 0.081 |

| Tool | Kind | Size | Mbit/s | min-max | runs ok | CPU send/recv (cores) |
|---|---|---|---|---|---|---|
| tcp-cubic-1 | memory, plain TCP | stream | 850 | 849-850 | 2/2 | - |
| tcp-cubic-8 | memory, plain TCP, 8 streams | stream | 4143 | 4096-4191 | 2/2 | - |
| tcp-bbr-1 | memory, plain TCP | stream | 845 | 845-845 | 2/2 | - |


Aspera was not measured. Do not quote these numbers as a comparison with it.
