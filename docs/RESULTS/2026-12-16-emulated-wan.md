# SPARQ file transfer over emulated paths, before and after

Date: 2026-12-16
Before: `bab3863` (measured with `741e34c`, same `sct-core` transfer code). After: this commit's `sct-core`.
Host: 2 vCPU Linux VM, 8 GB RAM, sender, receiver and emulator on the same machine.
Payload: 256 MiB random data, no compression, one run per cell.
Tool: [`infra/bench/link.sh`](../../infra/bench/link.sh), a user-space UDP path with delay, rate, tail-drop buffer and random loss.

**This is an emulation, not a WAN measurement.** It compares two versions of sct with each other. It says nothing about rsync, TCP or Aspera; for that use [`infra/vultr`](../../infra/vultr/README.md).

| RTT | Rate Mbit/s | Buffer kB | Random loss | Before Mbit/s | After Mbit/s | Sent by sender before / after (MB) |
|---|---|---|---|---|---|---|
| 2 ms | 1000 | 4096 | 0 % | 232 | 746 | 432 / 275 |
| 20 ms | 300 | 1024 | 0 % | 172 | 256 | 1145 / 276 |
| 50 ms | 300 | 1024 | 0 % | 156 | 244 | 899 / 280 |
| 50 ms | 300 | 256 | 0 % | 102 | 238 | 1506 / 324 |
| 100 ms | 300 | 1024 | 0.5 % | 129 | 223 | 681 / 295 |
| 170 ms | 300 | 2048 | 1 % | 114 | 194 | 454 / 297 |
| 300 ms | 300 | 4096 | 2 % | 69 | 149 | 436 / 303 |

The payload is 268 MB. Time includes hashing, connection setup and ramp-up, so short transfers on long paths stay below the link rate: 1 GiB at 170 ms and 1 % loss reached 241 Mbit/s.

Loopback without emulation, 1 GiB: before, the transfer never finished and the sender held 2.5 GB of memory. After: about 1000 Mbit/s, peak memory 275 MB (sender) and 218 MB (receiver).

## What changed

- Bandwidth is estimated per round trip instead of per ACK, so the sender no longer overruns the bottleneck.
- Parity, duplicates and NACK resends are off by default (`--redundancy` turns them on). With them, the 170 ms row drops to 84 Mbit/s.
- Memory no longer grows with the file, and leftover streams no longer deadlock the end of a transfer.

## Known limits

- With a buffer far below the bandwidth-delay product (50 ms, 256 kB) 15 % of packets are still dropped at the bottleneck.
- Fairness towards other traffic was not measured.
