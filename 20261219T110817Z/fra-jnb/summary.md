# sct benchmark: Frankfurt, DE -> Johannesburg, ZA

2026-12-19 11:10 UTC, commit `b320a21abb`, Vultr vc2-2c-4gb, ping ? ms, UDP loss at 300 Mbit/s: 0.02 %

Median goodput. File transfers include connection setup, disk and checksums; the TCP rows are iperf3 memory-to-memory and show what the path gives plain TCP.

| Tool | Size | Mbit/s | min-max | runs ok |
|---|---|---|---|---|
| sct | 100 MB | 151 | 150-156 | 3/3 |
| rsync | 100 MB | 60 | 59-60 | 3/3 |
| sct | 1000 MB | 288 | 284-298 | 3/3 |
| rsync | 1000 MB | 25 | 20-82 | 3/3 |
| tcp-cubic-1 | stream | 403 | 400-788 | 3/3 |
| tcp-cubic-8 | stream | 4984 | 4214-5787 | 3/3 |
| tcp-bbr-1 | stream | 784 | 780-791 | 3/3 |

- 100 MB: sct reached 2.5x the goodput of rsync over SSH.
- 1000 MB: sct reached 11.7x the goodput of rsync over SSH.

Aspera was not measured. Do not quote these numbers as a comparison with it.
