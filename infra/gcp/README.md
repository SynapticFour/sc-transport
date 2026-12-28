# Google Cloud: sct over a private jumbo-frame network

On Vultr VMs a single UDP flow tops out at about 35,000 packets per second and the whole VM near
1.2–1.4 Gbit/s of UDP ([bare metal plan](../../docs/bench/bare-metal-plan.md)). This setup measures sct where
those limits should not apply: two Google Cloud VMs in different regions, connected over Google's internal
network with an MTU of 8896 bytes. sct can then send 8868-byte packets, six times fewer packets for the same
data. Google's documented egress limit for these VMs is 10–23 Gbit/s on internal addresses.

What it shows: how fast sct gets without a hypervisor packet limit and with large packets. What it does
not show: performance over the public internet, which is what customers use (MTU 1500, other networks).
Every result says so.

## Cost limits

| Limit | Where |
|---|---|
| Total cap, default 50 (`CAP_EUR` in [`bench.env`](bench.env)) | The workflow adds every run to `gcp/ledger.csv` on the branch `bench-results`. A run whose upper bound would take the total over the cap is refused before anything is created. |
| Upper bound per run | `gcp.py plan`: VMs × hours × the highest list price, plus the traffic budget at Google's inter-region rate. USD is counted as EUR, which overstates. |
| Traffic budget per run (`TRAFFIC_GB`, default 200 GiB) | A watchdog on each VM reads its network counter every second and powers the VM off when its share is used up. |
| Run time (`TTL_HOURS`, default 3) | Google deletes the VMs itself when the time is up (`--max-run-duration`), even if GitHub and the janitor fail. |
| Separate project | The setup creates its own project; the benchmark cannot touch anything else on your account. |

A default run between Frankfurt and Virginia has an upper bound of about $13; measured runs cost less,
mostly traffic at $0.05 per GiB. `probe` runs (UDP ladder and TCP only) send far less.

A run that crashed before measuring its traffic is charged at its full upper bound.
Local runs (`run.sh` on your machine) are not in the ledger; pass `SPENT=` yourself.

Free Trial accounts cannot raise quotas and allow 8 vCPUs at a time: two 4-vCPU VMs fit, three do not.
If `c3-standard-4` has no quota, the next type in the list is used (`n2-standard-4`, `e2-standard-4`).

## Set up once (about 5 minutes)

1. Open [Google Cloud Shell](https://shell.cloud.google.com) with the account that holds the credit, then run:
   ```bash
   git clone https://github.com/SynapticFour/sc-transport && bash sc-transport/infra/gcp/setup.sh
   ```
   It creates the project `sct-bench-…`, a service account that may only manage VMs, networks and firewall
   rules there, a link that lets only GitHub Actions of this repository use it (no key file), and an
   e-mail budget alert. If you have several billing accounts it asks for `BILLING_ACCOUNT=`.
2. Store the three values it prints as repository **variables** (not secrets) in GitHub:
   Settings → Secrets and variables → Actions → Variables.

To remove everything later: `gcloud projects delete <project>`.

## Run

**In GitHub:** Actions → *Google Cloud benchmark* → Run workflow. Start with `dry-run` (creates nothing,
shows the cost plan), then `probe`, then `wan`.

**By push** (also from a Claude session): a branch `gcp-bench/<name>` with the settings in
[`bench.env`](bench.env).

**From Cloud Shell or your computer** (not in the ledger):

```bash
export GCP_PROJECT=sct-bench-...
bash infra/gcp/run.sh --dry-run
PROBE_ONLY=1 bash infra/gcp/run.sh
```

## What a run measures

On the same VMs, interleaved, per receiver region:

- `sct` as shipped (1452-byte packets, 64 MiB sender window), then with jumbo packets and a 256 MiB
  window (`sct-sci-mtu8868-win256`), and the same over 4 lanes; the receiver allows both in every run
- TCP and TLS file transfers (1 and 8 connections) and rsync, all from memory (tmpfs) to memory: a cloud
  VM's small boot disk writes about 1 Gbit/s and would otherwise be the limit
- iperf3 TCP (cubic, cubic ×8, BBR) and a UDP ladder up to 6 Gbit/s, one and four flows, also with
  8000-byte datagrams: shows whether Google limits UDP packets per flow like Vultr does
- whether 8868-byte packets cross the path unfragmented (`jumbo_frames_on_path`)

Results: `summary.md`, `results.csv`, `environment.json` and `gcp-cost.json` in the run summary, the
artifact and the branch `bench-results`. They contain no addresses.

Tests: `python3 -m unittest discover -s infra/gcp` (fake gcloud). Status: not yet run against a real
Google Cloud project.
