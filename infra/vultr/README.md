# Vultr: real WAN benchmarks with servers that exist for an hour

Creates one sender and one or more receivers, installs `sct`, measures it against rsync and plain TCP, stores the results and deletes the servers. Two servers cost about 0.06 USD per hour; a run usually takes under an hour. `MAX_USD` (default 1) stops a run before anything is created if the upper bound is higher.

## Set up once

1. Vultr account with a payment method. Console: Account → API → enable, create a key.
2. The key's access list must allow the caller. GitHub runners change their address, so it needs "Any IPv4" (Vultr's default). Give the key an expiry date and use it for nothing else.
3. GitHub: repository → Settings → Secrets and variables → Actions → new secret `VULTR_API_KEY`.

No other token is needed. SSH keys are created per run and deleted with it.

## Run

**In GitHub:** Actions → *Vultr benchmark* → Run workflow. Start with `dry-run`: it checks key, prices and availability and creates nothing. Then `wan`.

**By push**, for example from a Claude session without access to the Actions page: create a branch `bench/<name>`, edit [`bench.env`](bench.env) on it, push.

**From your computer:**

```bash
export VULTR_API_KEY=...
bash infra/vultr/run.sh --dry-run
FROM=fra TO=jnb,sgp bash infra/vultr/run.sh
```

Without `SCT_BINARY` the sender builds `SCT_REF` (default `main`), which adds about 10 minutes.

`MODE=campaign` (or the mode `campaign` in GitHub) runs the kernel netem campaign from the [checklist](../../docs/PRODUCTION-READINESS-CHECKLIST.md) on one server.

## Results

`summary.md`, `results.csv` and `environment.json` per path: in the run summary, as an artifact, and on the branch `bench-results`. They contain no addresses. Numbers worth keeping go into a dated report in [`docs/RESULTS/`](../../docs/RESULTS/).

| Row | Meaning |
|---|---|
| `sct`, `rsync` | file transfer including setup, disk and checksums |
| `tcp-cubic-1`, `tcp-cubic-8`, `tcp-bbr-1` | iperf3 memory to memory: what the path gives plain TCP |

Aspera is not part of the test, its software needs a licence. Until it has been measured on the same path, do not claim to match or beat it.

## Cost safety

- `run.sh` deletes the servers on success, failure and Ctrl-C; the workflow does it again in a separate step.
- [`vultr-janitor.yml`](../../.github/workflows/vultr-janitor.yml) runs every hour and deletes runs older than their limit (3 h, campaign 5 h). Run it by hand if in doubt.
- Stopped servers still cost money at Vultr; only deletion ends billing.
- Everything is tagged `sct-bench`. Nothing without that tag is touched.

Tests: `python3 -m unittest discover -s infra/vultr` (fake API) and `infra/bench/selftest.sh` (two containers). Status: not yet run against a real Vultr account.
