# sct-daemon Operations Runbook

## Scope

This runbook covers operational behavior for `sct-daemon` transfer execution and restart recovery.

## Transfer paths (production vs stub)

| API shape | Implementation |
|-----------|----------------|
| `source=sct://…`, local `destination` | **Real:** QUIC receive via `sct-core` `FileReceiver` |
| `source` = local file, `destination=sct://…` | **Real:** QUIC push via `sct-core` `FileSender` |
| `source` = local file, local `destination` | **Stub:** `tokio::fs::copy` with simulated progress (not SPARQ wire) |
| Other remote placeholders | **Stub:** simulated progress only |

CI smoke tests cover receive and push (`tests/integration/daemon_smoke.rs`).

## Access control

- The daemon exits at startup if neither `SCT_DAEMON_API_TOKEN` nor `auth.api_token` is set. The only
  exception is [dev mode](#dev-mode).
- Every `/v1/transfer*` request needs `Authorization: Bearer <token>`.
- `/v1/health`, `/v1/metrics` and the separate metrics port have **no** authentication. They expose
  the version and transfer counts.
- REST and metrics bind to `127.0.0.1` by default. `server.http_bind` or `SCT_DAEMON_HTTP_BIND`
  changes that. The API is plain HTTP, so put a TLS proxy in front before exposing it.
- The QUIC port accepts any sender while a receive job is active; senders are not authenticated.
  A manifest filename with a path in it is rejected.
- Local sources must be below `server.source_base_dir` (default `/data/outgoing`), destinations
  below `server.output_base_dir`. Symlinks are resolved before the check.
- An invalid `sct.toml` stops the daemon. Only a missing file falls back to defaults.

### Dev mode

`sct-daemon --dev` starts without an API token. It is for development and tests on one machine;
never use it for real data.

```bash
make dev
curl -X POST http://127.0.0.1:7273/v1/transfer -H 'content-type: application/json' \
  -d '{"source":"test.bin","destination":"copy/","priority":5}'   # dev/data/outgoing/test.bin
```

- It is a command-line flag only. Neither `sct.toml` nor an environment variable can turn it on.
- The daemon refuses to start if `http_bind` is not a loopback address. It therefore does not work
  in the Docker setup, where the listener must bind `0.0.0.0`; use a token there.
- Any local user or process can use the API. Requests whose `Host` is not `localhost` or a loopback
  address get `401`, so that websites cannot reach it through the browser.
- If a token is configured, it stays mandatory even with `--dev`.
- Everything else is unchanged: source and destination directories still apply, and the QUIC port
  still listens on all interfaces while a receive job is active.

### Upgrading an existing deployment

1. Set `SCT_DAEMON_API_TOKEN` in `.env` and send it from every client. `sct-rucio` reads the same variable.
2. Set `server.source_base_dir` if you push files from anywhere other than `/data/outgoing`.
3. If clients reach the API from other hosts, set `SCT_HTTP_HOST` (compose) or `SCT_DAEMON_HTTP_BIND`.

## Container

```bash
docker build -t sct-daemon:latest .
echo "SCT_DAEMON_API_TOKEN=$(openssl rand -hex 32)" >> .env   # once
docker compose up
```

Mount `sct.toml` and data volumes per `docker-compose.yml`.

## Runtime files

- Snapshot: `.sct-daemon/transfers.json`
- Event log (WAL-style): `.sct-daemon/events.jsonl`

The daemon replays both on startup to reconstruct transfer state.

## Transfer lifecycle

- `queued`: accepted and waiting for worker slot
- `active`: worker currently executing
- `completed`: terminal success
- `failed`: terminal failure with error message
- `cancelled`: terminal cancellation

## Recovery semantics

- If the daemon restarts while a transfer is `active`, it is recovered as `queued`.
- `cancelled` transfers are not requeued on startup.
- Priority updates requeue the transfer with the new priority.

## Incident handling

- TOFU mismatch:
  - symptom: connection errors containing `host key mismatch`
  - action: inspect and clean stale entries in `~/.sct/known_hosts`
- Interrupted receives:
  - symptom: `*.part` and `*.state.json` files in output directories
  - action: leave files in place for resume; remove only if transfer is intentionally abandoned
- Crash recovery validation:
  - restart daemon
  - check `/v1/transfers` for recovered `queued` items
  - monitor `/v1/metrics` for queue drain

## Suggested verification commands

```bash
cargo test -p sct-daemon
cargo check -p sct-core -p sct-cli -p sct-daemon
python -m pytest -q ./sct-rucio/tests
```
