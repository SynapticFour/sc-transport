# Hetzner Cloud: netem campaign and WAN paths, billed by the hour

The cheapest way to run the Linux netem campaign: one server for an hour or two, then deleted. Hetzner has no location in Africa; for Europe–Africa paths use [Azure](../azure/README.md) or your own host in Johannesburg with [`infra/linux/hosts.sh`](../linux/hosts.sh).

## Before the first run

1. A Hetzner Cloud project and an API token with read/write rights.
2. The [hcloud CLI](https://github.com/hetznercloud/cli) and `hcloud context create sct-wan` (asks for the token).

The scripts create their own SSH key, firewall and servers, all labelled `purpose=sct-wan-test`. SSH is open only to your current IP; the receiver's QUIC port (UDP 9410) only to the sender.

## Run

```bash
bash infra/hetzner/start_wan_test.sh            # one ARM sender in fsn1, ~10 min build
bash infra/linux/run_test.sh --campaign-only    # the netem campaign (~1–2 h)
bash infra/hetzner/teardown.sh                  # ALWAYS
```

A WAN path between two Hetzner locations: `RECEIVER_LOCATION=ash bash infra/hetzner/start_wan_test.sh`, then `bash infra/linux/run_test.sh --campaign`.

Defaults: sender `ccx23` (x86, 4 dedicated vCPU, 16 GB) in `fsn1`, because dedicated vCPUs give steadier benchmark numbers; receiver `ccx13` (x86, 2 dedicated vCPU), offered in EU and US locations. The older `cpx21` type is no longer orderable in EU locations. Override with `HCLOUD_SENDER_TYPE`, `HCLOUD_RECEIVER_TYPE`, `SENDER_LOCATION`. Check current types and prices with `hcloud server-type list` before a run.

## From GitHub Actions (recommended)

[`.github/workflows/hetzner-campaign.yml`](../../.github/workflows/hetzner-campaign.yml) runs start, test, upload and teardown in one job, with the token in the `HCLOUD_TOKEN` secret. Modes: `dry-run` (creates nothing; checks the token, prices and availability), `campaign-only`, `wan`, `wan-and-campaign`. The teardown step runs even when the test fails or the job is cancelled, and fails loudly if a server of the run is left.

Every resource carries `purpose`, `run` and `ttl-hours` labels. [`.github/workflows/hetzner-janitor.yml`](../../.github/workflows/hetzner-janitor.yml) runs hourly and deletes any server with a `purpose` label once it is older than its `ttl-hours`, then orphaned firewalls and SSH keys. Use a Hetzner project that holds only ephemeral test servers.

Status: the first live run should be watched; check the job summary for the teardown line.
