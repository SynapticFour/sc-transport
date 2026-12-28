#!/usr/bin/env python3
"""Short-lived Google Cloud VMs on a private jumbo-frame network, for sct benchmarks.

  python3 infra/gcp/gcp.py plan --from europe-west3 --to us-east4 --spent 0 --cap 50
  python3 infra/gcp/gcp.py up   --from europe-west3 --to us-east4 --key key.pub --state s.json --run run-1
  python3 infra/gcp/gcp.py cost --state s.json --tx tx.json --out cost.json
  python3 infra/gcp/gcp.py down --run run-1                      # ALWAYS
  python3 infra/gcp/gcp.py janitor                               # deletes forgotten runs

Every run gets its own VPC network with MTU 8896 (jumbo frames) and one subnet per region. Test
traffic uses the internal addresses, so it stays on Google's network; SSH uses external ones.

Three limits keep the cost bounded, see infra/gcp/README.md: `plan` refuses a run whose upper
bound would exceed the cap, Google deletes each VM when its run time is up (--max-run-duration),
and a watchdog on each VM powers it off once it has sent its share of the traffic budget.
Everything created here is named sct-bench-* or labelled sct-bench=1; nothing else is touched.
Needs the gcloud CLI, authenticated, and GCP_PROJECT (or a default project).
"""
from __future__ import annotations

import argparse
import datetime
import json
import os
import subprocess
import sys
import tempfile
import time

GCLOUD = os.environ.get("GCLOUD", "gcloud")
PREFIX = "sct-bench-"
MTU = 8896
# Largest UDP payload on that MTU: minus 20 bytes IPv4 and 8 bytes UDP header.
MAX_UDP_PAYLOAD = MTU - 28
SUBNET_BASE = "10.77"
POLL_S = float(os.environ.get("GCP_POLL_S", "5"))

# Machine types in order of preference; the next one is used where a type has no quota or
# capacity. All have 4 vCPUs (Free Trial accounts allow 8 at a time, so two VMs fit) and 16 GB
# RAM for files in memory. Internal egress limit per Google's bandwidth table.
MACHINE_TYPES = "c3-standard-4,n2-standard-4,e2-standard-4"
# Upper bounds in USD per hour, rounded up from on-demand list prices across regions (December
# 2026), including a 20 GB balanced disk and an external IP. Used only for the cost cap; the
# real price is lower in most regions.
USD_PER_HOUR = {"c3-standard-4": 0.42, "n2-standard-4": 0.37, "e2-standard-4": 0.27}
UNKNOWN_TYPE_USD_PER_HOUR = 1.0

# Inter-region VM-to-VM data transfer, USD per GiB, by continent of sender and receiver
# (https://cloud.google.com/vpc/network-pricing, "Inter-region data transfer"). The sender pays.
CONTINENTS = ["na", "eu", "asia", "indonesia", "oceania", "me", "sa", "africa"]
_RATES = [
    [0.02, 0.05, 0.08, 0.10, 0.10, 0.11, 0.14, 0.11],
    [0.05, 0.02, 0.08, 0.10, 0.10, 0.11, 0.14, 0.11],
    [0.08, 0.08, 0.08, 0.10, 0.10, 0.11, 0.14, 0.11],
    [0.10, 0.10, 0.10, 0.14, 0.08, 0.11, 0.14, 0.14],
    [0.10, 0.10, 0.10, 0.08, 0.08, 0.11, 0.14, 0.14],
    [0.11, 0.11, 0.11, 0.11, 0.11, 0.08, 0.14, 0.11],
    [0.14, 0.14, 0.14, 0.14, 0.14, 0.14, 0.14, 0.14],
    [0.11, 0.11, 0.11, 0.14, 0.14, 0.11, 0.14, 0.08],
]
UNKNOWN_RATE = 0.20  # any region not mapped below (e.g. Bangkok, priced higher)
# SSH output, logs and results leave Google at internet rates; a generous allowance per VM.
INTERNET_GIB_PER_VM = 1.0
INTERNET_USD_PER_GIB = 0.12
# The watchdog checks once a second; at 25 Gbit/s that is up to ~3 GiB past its limit.
OVERSHOOT_GIB_PER_VM = 3.0
# Share of the traffic budget for the sender; the receivers share the rest (ACKs only).
SENDER_SHARE = 0.9

# gcloud errors after which another zone or machine type may work.
RETRYABLE = ("quota", "zone_resource_pool_exhausted", "does not exist", "not found", "not available",
             "not supported", "unsupported", "resource.machinetype", "resource.networkinterfaces")


class GcloudError(RuntimeError):
    pass


def gcloud(*args, as_json=False, check=True):
    cmd = [GCLOUD, *args, "--quiet"]
    if os.environ.get("GCP_PROJECT"):
        cmd += ["--project", os.environ["GCP_PROJECT"]]
    if as_json:
        cmd.append("--format=json")
    p = subprocess.run(cmd, capture_output=True, text=True, timeout=900)
    if check and p.returncode != 0:
        raise GcloudError(f"gcloud {' '.join(args[:3])}: {p.stderr.strip()[-700:]}")
    if as_json:
        return json.loads(p.stdout or "null") or []
    return p.stdout


def continent(region):
    if region == "asia-southeast2":
        return "indonesia"
    for prefix, name in (("us-", "na"), ("northamerica-", "na"), ("europe-", "eu"), ("asia-", "asia"),
                         ("australia-", "oceania"), ("me-", "me"), ("southamerica-", "sa"),
                         ("africa-", "africa")):
        if region.startswith(prefix) and region != "asia-southeast3":
            return name
    return None


def rate(a, b):
    """USD per GiB for traffic from region a to region b."""
    ca, cb = continent(a), continent(b)
    if ca is None or cb is None:
        return UNKNOWN_RATE
    return _RATES[CONTINENTS.index(ca)][CONTINENTS.index(cb)]


def vm_price(types):
    return max(USD_PER_HOUR.get(t, UNKNOWN_TYPE_USD_PER_HOUR) for t in types)


def roles(args):
    receivers = [r for r in args.to.split(",") if r]
    return [("sender", args.sender)] + [(f"receiver{i}", r) for i, r in enumerate(receivers, 1)]


def budget(args):
    """Upper bound of one run in USD, and the bytes each VM may send."""
    servers = roles(args)
    types = args.types.split(",")
    sender_rate = max(rate(args.sender, r) for _, r in servers[1:]) if len(servers) > 1 else 0.02
    back_rate = max((rate(r, args.sender) for _, r in servers[1:]), default=0.02)
    n = len(servers)
    vms = n * args.ttl * vm_price(types)
    sender_gib = args.traffic_gb * SENDER_SHARE
    receiver_gib = args.traffic_gb * (1 - SENDER_SHARE) / max(n - 1, 1)
    traffic = (sender_gib + OVERSHOOT_GIB_PER_VM) * sender_rate
    traffic += (n - 1) * (receiver_gib + OVERSHOOT_GIB_PER_VM) * back_rate
    internet = n * INTERNET_GIB_PER_VM * INTERNET_USD_PER_GIB
    return {
        "servers": [{"role": role, "region": region} for role, region in servers],
        "machine_types": types, "ttl_hours": args.ttl, "traffic_gb": args.traffic_gb,
        "usd_vms": round(vms, 2), "usd_traffic": round(traffic, 2), "usd_internet": round(internet, 2),
        "upper_usd": round(vms + traffic + internet, 2),
        "tx_limit_bytes": {role: int((sender_gib if role == "sender" else receiver_gib) * 2**30)
                           for role, _ in servers},
        "usd_per_gib": {"sender": sender_rate, "receivers": back_rate},
    }


def plan(args):
    b = budget(args)
    for s in b["servers"]:
        print(f"{s['role']:10}{s['region']:24}{'/'.join(b['machine_types'])}")
    print(f"VMs: {len(b['servers'])} x {args.ttl} h at most ${vm_price(b['machine_types']):.2f}/h = ${b['usd_vms']:.2f}")
    print(f"Traffic: at most {args.traffic_gb:.0f} GiB, ${b['usd_per_gib']['sender']:.2f}/GiB = ${b['usd_traffic']:.2f}"
          f" (+ ${b['usd_internet']:.2f} SSH and results)")
    print(f"Upper bound of this run: ${b['upper_usd']:.2f}; spent so far (ledger): {args.spent:.2f};"
          f" cap: {args.cap:.2f} (USD counted as EUR, which overstates)")
    if args.spent + b["upper_usd"] > args.cap:
        sys.exit(f"REFUSED: {args.spent:.2f} + {b['upper_usd']:.2f} exceeds the cap of {args.cap:.2f}."
                 " Lower TRAFFIC_GB, TTL_HOURS or the number of receivers, or raise CAP_EUR.")
    # Only for a run that will start: the ledger charges this upper bound if no cost is measured.
    if args.plan_out:
        with open(args.plan_out, "w") as f:
            json.dump({**b, "spent_before": args.spent, "cap": args.cap}, f, indent=2)
    return b


WATCHDOG = r"""#!/bin/bash
# sct-bench traffic cap: powers this VM off once it has sent LIMIT bytes. Runs at every boot.
cat > /usr/local/sbin/sct-bench-watchdog <<'EOF'
#!/bin/bash
limit="$1"
dev=$(ip -o route get 1.1.1.1 | awk '{for (i = 1; i < NF; i++) if ($i == "dev") print $(i + 1)}')
while sleep 1; do
  tx=$(cat "/sys/class/net/$dev/statistics/tx_bytes")
  echo "$tx" > /run/sct-bench-tx
  if [ "$tx" -gt "$limit" ]; then
    echo "sent $tx bytes, limit $limit: powering off" | systemd-cat -t sct-bench
    systemctl poweroff --force
  fi
done
EOF
chmod 755 /usr/local/sbin/sct-bench-watchdog
echo "__LIMIT__" > /run/sct-bench-limit
systemd-run --unit=sct-bench-watchdog --collect /usr/local/sbin/sct-bench-watchdog __LIMIT__
"""


def save(path, state):
    with open(path, "w") as f:
        json.dump(state, f, indent=2)


def zones(region):
    found = [z["name"] for z in gcloud("compute", "zones", "list", as_json=True)
             if z["name"].startswith(region + "-") and z.get("status", "UP") == "UP"]
    if not found:
        raise GcloudError(f"no zones in region {region!r}")
    return sorted(found)


def create_vm(name, region, subnet, net, types, run, role, ttl, files):
    errors = []
    for machine in types:
        for zone in zones(region):
            try:
                gcloud(
                    "compute", "instances", "create", name, f"--zone={zone}", f"--machine-type={machine}",
                    # gVNIC: needed for the higher bandwidth limits. No "no-address": an ephemeral
                    # external IP for SSH; test traffic uses the internal one.
                    f"--network-interface=network={net},subnet={subnet},nic-type=GVNIC",
                    "--image-family=ubuntu-2404-lts-amd64", "--image-project=ubuntu-os-cloud",
                    "--boot-disk-size=20GB", "--boot-disk-type=pd-balanced",
                    "--no-service-account", "--no-scopes",
                    f"--labels=sct-bench=1,run={run},role={role},ttl={ttl}",
                    "--metadata=enable-oslogin=FALSE,block-project-ssh-keys=TRUE",
                    f"--metadata-from-file=ssh-keys={files['ssh']},startup-script={files[role]}",
                    # Google deletes the VM when the time is up, even if nobody else does.
                    f"--max-run-duration={ttl}h", "--instance-termination-action=DELETE",
                )
                return zone, machine
            except GcloudError as err:
                if not any(m in str(err).lower() for m in RETRYABLE):
                    raise
                errors.append(f"{machine} in {zone}: {str(err)[-160:]}")
                print(f"  {machine} in {zone} not possible, trying the next")
    raise GcloudError(f"no machine type/zone worked for {role} in {region}: " + " | ".join(errors[-4:]))


def up(args):
    b = plan(args)
    run = args.run
    net = PREFIX + run
    state = {"run": run, "network": net, "created_at": time.time(), "budget": b, "servers": []}
    save(args.state, state)  # first, so `down` works even if this stops halfway
    with open(args.key) as f:
        pub = f.read().strip()
    tmp = tempfile.mkdtemp()
    files = {"ssh": os.path.join(tmp, "ssh-keys")}
    with open(files["ssh"], "w") as f:
        f.write(f"{args.user}:{pub}\n")
    for role, _ in roles(args):
        files[role] = os.path.join(tmp, f"startup-{role}.sh")
        with open(files[role], "w") as f:
            f.write(WATCHDOG.replace("__LIMIT__", str(b["tx_limit_bytes"][role])))

    gcloud("compute", "networks", "create", net, "--subnet-mode=custom", f"--mtu={MTU}",
           f"--description=sct benchmark {run}, delete after use")
    regions = list(dict.fromkeys(r for _, r in roles(args)))
    subnets = {}
    for i, region in enumerate(regions):
        subnets[region] = f"{net}-{i}"
        gcloud("compute", "networks", "subnets", "create", subnets[region], f"--network={net}",
               f"--region={region}", f"--range={SUBNET_BASE}.{i}.0/24")
    gcloud("compute", "firewall-rules", "create", f"{net}-ssh", f"--network={net}",
           "--direction=INGRESS", "--allow=tcp:22", f"--source-ranges={args.ssh_source}")
    # Test traffic only between the VMs of this run, over their internal addresses.
    gcloud("compute", "firewall-rules", "create", f"{net}-internal", f"--network={net}",
           "--direction=INGRESS", "--allow=tcp,udp,icmp", f"--source-ranges={SUBNET_BASE}.0.0/16")

    for role, region in roles(args):
        name = f"{net}-{role}"
        zone, machine = create_vm(name, region, subnets[region], net, args.types.split(","), run,
                                  role, args.ttl, files)
        state["servers"].append({"role": role, "region": region, "zone": zone, "machine_type": machine,
                                 "name": name})
        save(args.state, state)
        print(f"created {role}: {machine} in {zone}")
    deadline = time.time() + 600
    for s in state["servers"]:
        while True:
            inst = gcloud("compute", "instances", "describe", s["name"], f"--zone={s['zone']}", as_json=True)
            nic = (inst.get("networkInterfaces") or [{}])[0]
            ext = ((nic.get("accessConfigs") or [{}])[0]).get("natIP")
            if inst.get("status") == "RUNNING" and ext and nic.get("networkIP"):
                break
            if time.time() > deadline:
                raise GcloudError(f"{s['role']} did not start within 10 minutes")
            time.sleep(POLL_S)
        s["ip"], s["internal_ip"] = ext, nic["networkIP"]
        save(args.state, state)
    print(f"{len(state['servers'])} VMs are up on network {net} (MTU {MTU})")


def instances(run=None):
    flt = f"labels.run={run}" if run else "labels.sct-bench=1"
    return [i for i in gcloud("compute", "instances", "list", f"--filter={flt}", as_json=True)
            if (i.get("labels") or {}).get("sct-bench") == "1"]


def zone_of(inst):
    return inst["zone"].rsplit("/", 1)[-1]


def delete_network(net):
    for rule in gcloud("compute", "firewall-rules", "list", as_json=True):
        if rule["name"].startswith(net + "-") and rule.get("network", "").endswith("/" + net):
            gcloud("compute", "firewall-rules", "delete", rule["name"], check=False)
    for sub in gcloud("compute", "networks", "subnets", "list", f"--network={net}", as_json=True):
        region = sub["region"].rsplit("/", 1)[-1]
        gcloud("compute", "networks", "subnets", "delete", sub["name"], f"--region={region}", check=False)
    gcloud("compute", "networks", "delete", net, check=False)


def down(args):
    run = args.run
    if not run:
        with open(args.state) as f:
            run = json.load(f)["run"]
    for _ in range(30):
        left = instances(run)
        if not left:
            break
        for inst in left:
            gcloud("compute", "instances", "delete", inst["name"], f"--zone={zone_of(inst)}", check=False)
        time.sleep(POLL_S)
    if instances(run):
        sys.exit(f"ERROR: VMs of {run} still exist. Delete them at https://console.cloud.google.com/compute/instances")
    print(f"no VMs left in {run}")
    net = PREFIX + run
    if any(n["name"] == net for n in gcloud("compute", "networks", "list", as_json=True)):
        delete_network(net)
        if any(n["name"] == net for n in gcloud("compute", "networks", "list", as_json=True)):
            sys.exit(f"ERROR: network {net} still exists (no cost, but delete it in the console)")
        print(f"deleted network {net}")


def age_hours(item):
    created = datetime.datetime.fromisoformat(item["creationTimestamp"].replace("Z", "+00:00"))
    return (datetime.datetime.now(datetime.timezone.utc) - created).total_seconds() / 3600


def janitor(args):
    live_runs = set()
    for inst in instances():
        labels = inst.get("labels") or {}
        ttl = int(labels.get("ttl", "3")) if labels.get("ttl", "3").isdigit() else 3
        age = age_hours(inst)
        expired = age >= ttl
        print(f"{labels.get('run')} {inst['name']} age {age:.1f} h, limit {ttl} h{' -> delete' if expired else ''}")
        if expired and not args.dry_run:
            gcloud("compute", "instances", "delete", inst["name"], f"--zone={zone_of(inst)}", check=False)
        else:
            live_runs.add(labels.get("run"))
    for net in gcloud("compute", "networks", "list", as_json=True):
        run = net["name"][len(PREFIX):]
        if net["name"].startswith(PREFIX) and run not in live_runs and age_hours(net) >= 1:
            print(f"network {net['name']} has no VMs -> delete")
            if not args.dry_run:
                delete_network(net["name"])


def cost(args):
    """Cost of a finished run from VM time and the bytes each VM sent (its NIC counter)."""
    with open(args.state) as f:
        state = json.load(f)
    tx = {}
    if args.tx and os.path.exists(args.tx):
        with open(args.tx) as f:
            tx = json.load(f)
    b = state["budget"]
    hours = (time.time() - state["created_at"]) / 3600 + 1 / 60
    usd, detail = 0.0, {}
    for s in state["servers"]:
        role = s["role"]
        sent = tx.get(role)
        estimated = not isinstance(sent, int)
        if estimated:  # powered off by the watchdog or unreachable: count its whole share
            sent = b["tx_limit_bytes"][role] + int(OVERSHOOT_GIB_PER_VM * 2**30)
        per_gib = b["usd_per_gib"]["sender" if role == "sender" else "receivers"]
        vm = hours * USD_PER_HOUR.get(s.get("machine_type"), UNKNOWN_TYPE_USD_PER_HOUR)
        traffic = sent / 2**30 * per_gib
        usd += vm + traffic
        detail[role] = {"machine_type": s.get("machine_type"), "sent_gib": round(sent / 2**30, 2),
                        "sent_estimated": estimated, "usd_vm": round(vm, 3), "usd_traffic": round(traffic, 3)}
    usd += b["usd_internet"]
    result = {"run": state["run"], "hours": round(hours, 3), "actual_usd": round(usd, 2),
              "upper_usd": b["upper_usd"], "servers": detail,
              "note": "upper estimate: list prices rounded up, traffic from NIC counters"}
    if args.out:
        with open(args.out, "w") as f:
            json.dump(result, f, indent=2)
    print(f"cost of {state['run']}: about ${result['actual_usd']:.2f} (upper bound was ${b['upper_usd']:.2f})")


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = p.add_subparsers(dest="cmd", required=True)
    for name in ("plan", "up"):
        s = sub.add_parser(name)
        s.add_argument("--from", dest="sender", default="europe-west3", help="sender region")
        s.add_argument("--to", default="us-east4", help="receiver regions, comma separated")
        s.add_argument("--types", default=MACHINE_TYPES, help="machine types in order of preference")
        s.add_argument("--ttl", type=int, default=3, help="hours until Google deletes the VMs")
        s.add_argument("--traffic-gb", type=float, default=200, help="GiB all VMs may send together")
        s.add_argument("--spent", type=float, default=0.0, help="already spent of the cap (ledger)")
        s.add_argument("--cap", type=float, default=50.0, help="total budget; the run is refused above it")
        s.add_argument("--plan-out", help="write the plan as JSON")
        if name == "up":
            s.add_argument("--key", required=True, help="SSH public key file")
            s.add_argument("--state", required=True)
            s.add_argument("--run", required=True, help="run-<id>: lowercase letters, digits, dashes")
            s.add_argument("--user", default="sctbench", help="SSH user created on the VMs")
            s.add_argument("--ssh-source", default="0.0.0.0/0", help="addresses allowed to SSH in")
    d = sub.add_parser("down")
    g = d.add_mutually_exclusive_group(required=True)
    g.add_argument("--state")
    g.add_argument("--run")
    c = sub.add_parser("cost")
    c.add_argument("--state", required=True)
    c.add_argument("--tx", help="JSON {role: bytes sent}")
    c.add_argument("--out")
    sub.add_parser("janitor").add_argument("--dry-run", action="store_true")
    args = p.parse_args()
    if getattr(args, "run", None) and not all(ch.isalnum() and not ch.isupper() or ch == "-" for ch in args.run):
        sys.exit("--run: lowercase letters, digits and dashes only")
    try:
        {"plan": plan, "up": up, "down": down, "janitor": janitor, "cost": cost}[args.cmd](args)
    except GcloudError as err:
        sys.exit(f"ERROR: {err}")


if __name__ == "__main__":
    main()
