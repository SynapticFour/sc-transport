# sct benchmark: Frankfurt, DE -> New Jersey, US

2026-12-19 16:56 UTC, commit `c2e7f61851`, Vultr vc2-2c-4gb, ping ? ms, UDP loss at 300 Mbit/s: 0 %

Median goodput. File transfers include connection setup, disk and checksums; the TCP rows are iperf3 memory-to-memory and show what the path gives plain TCP.

| Tool | Size | Mbit/s | min-max | runs ok |
|---|---|---|---|---|
| sct | 100 MB | 214 | 208-226 | 3/3 |
| rsync | 100 MB | 132 | 131-134 | 3/3 |
| sct | 1000 MB | 359 | 351-360 | 3/3 |
| rsync | 1000 MB | 187 | 187-188 | 3/3 |
| tcp-cubic-1 | stream | 1906 | 1895-2045 | 3/3 |
| tcp-cubic-8 | stream | 4223 | 4161-4666 | 3/3 |
| tcp-bbr-1 | stream | 2025 | 1966-2084 | 3/3 |

- 100 MB: sct reached 1.6x the goodput of rsync over SSH.
- 1000 MB: sct reached 1.9x the goodput of rsync over SSH.

Aspera was not measured. Do not quote these numbers as a comparison with it.
