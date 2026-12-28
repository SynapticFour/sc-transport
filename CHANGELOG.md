# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added (Google Cloud benchmark)

- `infra/gcp` and the *Google Cloud benchmark* workflow: VMs on a private jumbo-frame network
  (MTU 8896), sct against TCP, TLS and rsync from memory to memory. Total cost capped (default 50)
  by a ledger, a traffic watchdog on each VM and Google's VM time limit.
- `SCT_MAX_UDP_PAYLOAD=N` (both ends): sct may use UDP payloads up to N bytes where the path
  carries them; default unchanged (1452).
- `bench.py`: `--sender-data-addr`/`--receiver-data-addr` (test traffic over a private network),
  `--sct-env`, `--tmpfs-gb`, sct variant `mtu=N`, interface MTU and jumbo check in the path facts.

### Security

- `sct-core`: the receiver rejects manifest filenames that are not a plain file name. Before,
  an unauthenticated sender could write outside the output directory (`../x`, `/abs/x`).
- `sct-daemon` (**breaking**): no start without an API token; REST and metrics listeners bind to
  `127.0.0.1` by default; local sources are restricted to the new `server.source_base_dir`.
  Before, anyone who reached port 7273 could have local files sent to a host of their choice.
- `sct-daemon --dev` (and `make dev`): tokenless API for local development, loopback only.
- `sct-daemon`: symlinks below `output_base_dir` can no longer lead a destination outside it;
  the bearer token is compared in constant time.
- `sct-daemon`: an invalid `sct.toml` is an error instead of silently falling back to defaults.
- `sct-core`: the receiver waits until the sender has its final ack. Before, a completed transfer
  was sometimes reported as failed. Success is now confirmed only after the file is in place.
- `sct-rucio`: the transfer tool sends the bearer token from `SCT_DAEMON_API_TOKEN`.

### Fixed

- `sct-core`: files from about 512 MiB hung forever at the end of the transfer.
- `sct-core`: sender and receiver memory grew with the file size (2.5 GB for 1 GiB); now about 300 MB.
- `sct-core`: the congestion controller overestimated bandwidth, dropped up to 70 % of its own
  packets at the bottleneck and used most of a CPU core.
- `sct-core`: a lost datagram could lose a small chunk.
- `sct recv --daemon` no longer exits after one failed transfer.

- `sc-transport-quic`: QUIC Datagram-Extension (RFC 9221) war nicht ausgehandelt
  weil `TransportConfig.datagram_receive_buffer_size` fehlte. Alle Datagram-Sends
  fielen auf SSE-Fallback zurück (200/200 Ereignisse). Behoben durch explizites
  Setzen von 1-MiB-Puffern in `connect_for_batch`, `sc-transport-datagrams`
  Client-Connect und Testinfrastruktur.

### Withdrawn

- The production "Go" of 2026-04-10. `sc-transport` is in development and not production ready.

### Added

- `infra/bench`: compares `sct` with rsync and TCP between two hosts; emulated path without root.
- `infra/vultr` and the *Vultr benchmark* workflow: servers created, measured and deleted in one run.

- `.github/workflows/ci.yml`: automatische CI auf
  push/PR. Schützt gegen Rückfälle bei completion_first, parity_shards,
  und anderen mehrfach regredierten Fixes.
- `docs/RESULTS/2026-05-16-benchmark-I-final.md`: vollständige Streaming-Matrix
  nach allen Korrekturen seit G (2026-03-23).

### Changed

- Parity, duplicates and NACK resends are off by default (`--redundancy`). **Update sender and receiver
  together**: an older sender reports an error when the new receiver declines leftover streams.
- Hetzner scripts removed in favour of Vultr.

- WAN-Test Infrastruktur von Oracle Cloud (unerreichbar) auf
  Fly.io (kostenlos, fra+iad) und AWS EC2 (Activate Credits)
  umgestellt. Terraform/Oracle vollständig entfernt.

- Benchmark I-final (release, repeats=5): quic-stream/excellent/large 17 237 eps
  (+32% vs G). cf-check p99 = 0.015 ms (war 31 ms). Datagram-Extension aktiv;
  excellent/tiny fallback 2/200 (unverändert vs. G). excellent/small weiterhin
  200/200 Fallback wegen 4096 B > 1200 B MTU-Policy.

- Introduced `sc-transport-sse` as dedicated stable SSE runtime crate.
- Added compatibility contract and Synaptic-Core migration documentation.
- Added deterministic fixture-driven conformance behavior checks.
- Added optional CI artifact emission from transport parity tests.

### Changed

- `sc-transport-core` is now contract-only (trait/types/metrics/error surface).
- Root feature flags now expose downstream-friendly runtime toggles:
  - `transport-sse`
  - `transport-quic`
  - `transport-datagrams`

### Synaptic-Core Integration Impact

- Downstream runtime can replace internal transport wiring with released
  `sc-transport-*` crates using mechanical type/feature mapping.
- `v0.1.0` compatibility for existing downstream pinning is retained while
  migration guidance is now explicit and test-backed.
