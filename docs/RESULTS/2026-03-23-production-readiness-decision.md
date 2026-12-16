# Production Readiness Decision Record (withdrawn)

Date: 2026-04-10  
Project: `sc-transport`  
Scope evaluated: Prompt 1-5 production-hard closeout (primary path)

> **Withdrawn on 2026-12-16. Current decision: No-Go.** `sc-transport` has not been fully tested and is
> not production ready. The kernel `tc netem` campaign in section A of the
> [checklist](../PRODUCTION-READINESS-CHECKLIST.md) is still open, the 5% and 20% reports link no raw
> output, and the approvals below were never signed. A new decision record is needed once the
> checklist is complete. The text below is kept as history and no longer applies.

## Section Status (A-D)

| Section | Status | Notes |
|---|---|---|
| A) Linux Netem Measurement Campaign | **Pass** | Baseline, 5%, and 20% netem reports added with fallback validation and artifacts. |
| B) QUIC Primary Path Validation | **Pass** | QUIC stream path validated as primary, reconnect/session and MTU behavior covered by integration evidence. |
| C) Transparency Contract Sign-off | **Pass** | Integration tests confirm final state equivalence across SSE/QUIC/datagram for current contract. |
| D) Operational Readiness | **Pass** | Stable CI + experimental artifact/reporting and regression comparison path operational. |

## Evidence Snapshot

- Workspace checks:
  - `cargo clippy --workspace --all-features -- -D warnings` passed
  - `cargo test --workspace --all-features` passed
- Bench harness:
  - Throughput/latency/packet-loss benches compile and run in quick mode
- Documentation:
  - QUIC background, tuning, datagram semantics, fallback behavior, limitations, and results template are present
- CI:
  - Stable CI and non-gating experimental CI configured

## Known Risks Accepted (Current Stage)

- Datagram transport remains experimental and non-blocking for primary release.
- WAN behavior should continue to be monitored with periodic benchmark drift checks.

## Decision

Decision of 2026-04-10, withdrawn: ~~**Go (production-hard for primary path)**~~.

The SSE/QUIC stream primary path is approved for production use under the current
contract and validation envelope. Datagram remains explicitly experimental and is
not part of the blocking production commitment.

## Approvals

- Engineering Lead: ____________________
- Platform Lead: _______________________
- Release Manager: _____________________
