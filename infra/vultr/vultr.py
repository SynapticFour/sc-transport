#!/usr/bin/env python3
"""Short-lived Vultr servers for sct benchmarks: check, create, delete.

  export VULTR_API_KEY=...
  python3 infra/vultr/vultr.py plan --from fra --to jnb,sgp      # creates nothing, shows prices
  python3 infra/vultr/vultr.py up   --from fra --to jnb,sgp --key ~/.ssh/key.pub --state s.json
  python3 infra/vultr/vultr.py down --state s.json               # ALWAYS
  python3 infra/vultr/vultr.py janitor                           # deletes forgotten runs

Bare metal (`--metal`, plans from /plans-metal, e.g. vbm-4c-32gb): no hypervisor between sct and
the NIC. Bare metal has no Vultr firewall groups; the hosts then rely on SSH keys and ufw.

A stopped Vultr server still costs money, only deletion ends billing. Everything created here
carries the tag "sct-bench"; `down` and `janitor` never touch anything without it.
"""
from __future__ import annotations

import argparse
import datetime
import json
import os
import sys
import time
import urllib.error
import urllib.request

API = os.environ.get("VULTR_API_URL", "https://api.vultr.com/v2")
TAG = "sct-bench"
# Cheapest first choice; the next one is used where a region does not offer it.
PLANS = "vc2-2c-4gb,vhp-2c-4gb-amd,vhp-2c-4gb-intel,vhf-2c-4gb"
OS_NAME = "Ubuntu 24.04 LTS x64"
CAP_HOURS = 672  # lowest monthly cap Vultr has used, so the estimate is an upper bound
EGRESS_USD_PER_GB = 0.01
POLL_S = float(os.environ.get("VULTR_POLL_S", "5"))


def call(method, path, body=None):
    key = os.environ.get("VULTR_API_KEY")
    if not key:
        sys.exit("VULTR_API_KEY is not set")
    req = urllib.request.Request(
        API + path, method=method, data=json.dumps(body).encode() if body is not None else None,
        headers={"Authorization": f"Bearer {key}", "Content-Type": "application/json",
                 "User-Agent": "sct-bench"})
    for attempt in range(5):
        try:
            with urllib.request.urlopen(req, timeout=30) as r:
                raw = r.read()
                return json.loads(raw) if raw else {}
        except urllib.error.HTTPError as err:
            if err.code == 404 and method == "DELETE":
                return {}
            # A POST may have worked despite a 5xx; repeating it could create a second server.
            if err.code == 429 or (err.code >= 500 and method != "POST"):
                time.sleep(POLL_S * (attempt + 1))
                continue
            detail = err.read().decode(errors="replace")[:300]
            hint = " (key wrong, or this IP is not on the key's access list)" if err.code == 401 else ""
            raise RuntimeError(f"Vultr {method} {path}: HTTP {err.code}{hint} {detail}") from None
    raise RuntimeError(f"Vultr {method} {path}: gave up after retries")


def listing(path, field):
    items, cursor = [], ""
    while True:
        page = call("GET", f"{path}?per_page=500" + (f"&cursor={cursor}" if cursor else ""))
        items += page.get(field) or []
        cursor = ((page.get("meta") or {}).get("links") or {}).get("next") or ""
        if not cursor:
            return items


# Instances and bare metal live under different API paths.
KINDS = {
    False: {"path": "/instances", "list": "instances", "one": "instance"},
    True: {"path": "/bare-metals", "list": "bare_metals", "one": "bare_metal"},
}


def choose(args):
    """One (region, plan, USD per hour) per server, or exits with the reason."""
    metal = getattr(args, "metal", False)
    if metal:
        plans = listing("/plans-metal", "plans_metal")
    else:
        plans = listing("/plans", "plans")
    prices = {p["id"]: p["monthly_cost"] / CAP_HOURS for p in plans}
    metal_locations = {p["id"]: set(p.get("locations") or []) for p in plans}
    cities = {r["id"]: f"{r['city']}, {r['country']}" for r in listing("/regions", "regions")}
    servers = []
    for role, region in [("sender", args.sender)] + [("receiver", r) for r in args.to.split(",") if r]:
        if region not in cities:
            sys.exit(f"unknown region {region!r}; available: {', '.join(sorted(cities))}")
        if metal:
            offered = {p for p, locs in metal_locations.items() if region in locs}
        else:
            offered = set(call("GET", f"/regions/{region}/availability").get("available_plans") or [])
        plan = next((p for p in args.plans.split(",") if p in offered and p in prices), None)
        if not plan:
            near = sorted((round(prices[p], 3), p) for p in offered if p in prices)
            sys.exit(f"none of the plans {args.plans} is available in {region}; offered: "
                     + (", ".join(f"{p} ${h}/h" for h, p in near) or "none"))
        servers.append({"role": role, "region": region, "city": cities[region], "plan": plan,
                        "usd_per_hour": prices[plan]})
    hourly = sum(s["usd_per_hour"] for s in servers)
    worst = hourly * args.ttl + args.traffic_gb * EGRESS_USD_PER_GB
    if metal and not getattr(args, "quiet_offers", False):
        for region in {s["region"] for s in servers}:
            near = sorted((round(prices[p], 3), p) for p, locs in metal_locations.items() if region in locs)
            print(f"bare metal in {region}: " + ", ".join(f"{p} ${h}/h" for h, p in near[:8]))
    for s in servers:
        print(f"{s['role']:9}{s['region']:5}{s['city']:24}{s['plan']:20}${s['usd_per_hour']:.4f}/h")
    print(f"Upper bound if it runs {args.ttl} h: ${worst:.2f} (limit ${args.max_usd:.2f})")
    if worst > args.max_usd:
        sys.exit("above --max-usd, nothing created")
    return servers


def save(path, state):
    with open(path, "w") as f:
        json.dump(state, f, indent=2)


def up(args):
    servers = choose(args)
    kind = KINDS[bool(args.metal)]
    os_id = next((o["id"] for o in listing("/os", "os") if o["name"] == OS_NAME), None)
    if os_id is None:
        sys.exit(f"Vultr no longer offers {OS_NAME!r}")
    run = args.run or f"run-{int(time.time())}"
    # Written first and after every step, so `down` works even if this stops halfway.
    state = {"run": run, "servers": [], "metal": bool(args.metal)}
    save(args.state, state)
    with open(args.key) as f:
        pub = f.read().strip()
    name = f"{TAG} {run}"
    key_id = call("POST", "/ssh-keys", {"name": name, "ssh_key": pub})["ssh_key"]["id"]
    group = None
    if not args.metal:
        group = call("POST", "/firewalls", {"description": name})["firewall_group"]["id"]

    def allow(proto, port, ip, size):
        if group is None:  # bare metal: no Vultr firewall
            return
        call("POST", f"/firewalls/{group}/rules",
             {"ip_type": "v4", "protocol": proto, "port": port, "subnet": ip, "subnet_size": size})

    # SSH with keys only; the controller's address is not known in advance on CI runners.
    allow("tcp", "22", "0.0.0.0", 0)
    for s in servers:
        body = {
            "region": s["region"], "plan": s["plan"], "os_id": os_id, "label": f"{name} {s['role']}",
            "hostname": f"sct-{s['role']}", "tags": [TAG, run, f"ttl-{args.ttl}"],
            "sshkey_id": [key_id], "enable_ipv6": False, "activation_email": False}
        if group is not None:
            body.update({"firewall_group_id": group, "backups": "disabled"})
        created = call("POST", kind["path"], body)[kind["one"]]
        state["servers"].append({**s, "id": created["id"]})
        save(args.state, state)
        print(f"created {s['role']} in {s['region']}")
    # Bare metal installs the OS on the hardware first; that takes longer.
    deadline = time.time() + (2700 if args.metal else 900)
    for s in state["servers"]:
        while True:
            inst = call("GET", f"{kind['path']}/{s['id']}")[kind["one"]]
            if inst["status"] == "active" and inst["main_ip"] not in ("", "0.0.0.0"):
                break
            if time.time() > deadline:
                raise RuntimeError(f"{s['role']} in {s['region']} did not start in time")
            time.sleep(POLL_S)
        s["ip"] = inst["main_ip"]
        # Test ports are open between the servers of this run only.
        for proto, port in (("udp", "9410"), ("tcp", "9411:9480"), ("tcp", "5201"), ("udp", "5201")):
            allow(proto, port, s["ip"], 32)
        save(args.state, state)
    print(f"{len(state['servers'])} servers are up")


def ours(wanted_run=None):
    """Instances and bare metal of ours: (item with "_path", run, ttl hours)."""
    for kind in KINDS.values():
        for i in listing(kind["path"], kind["list"]):
            tags = i.get("tags") or []
            if TAG in tags:
                run = next((t for t in tags if t.startswith("run-")), "")
                if wanted_run in (None, run):
                    i["_path"] = kind["path"]
                    yield i, run, next((int(t[4:]) for t in tags if t.startswith("ttl-") and t[4:].isdigit()), 3)


def drop_extras(match):
    for path, field, label in (("/firewalls", "firewall_groups", "description"), ("/ssh-keys", "ssh_keys", "name")):
        for item in listing(path, field):
            if (item.get(label) or "").startswith(TAG + " ") and match(item, item[label].split()[1]):
                call("DELETE", f"{path}/{item['id']}")
                print(f"deleted {path[1:]} of {item[label].split()[1]}")


def down(args):
    with open(args.state) as f:
        run = json.load(f)["run"]
    for _ in range(40):
        left = list(ours(run))
        if not left:
            break
        for inst, _, _ in left:
            try:
                call("DELETE", f"{inst['_path']}/{inst['id']}")
            except RuntimeError as err:  # e.g. still being installed
                print(f"retrying: {err}")
        time.sleep(POLL_S)
    if list(ours(run)):
        sys.exit(f"ERROR: servers of {run} still exist. Delete them at https://console.vultr.com/")
    print(f"no servers left in {run}")
    for _ in range(6):  # the firewall is released a moment after its servers
        try:
            drop_extras(lambda _item, r: r == run)
            break
        except RuntimeError as err:
            print(f"retrying: {err}")
            time.sleep(POLL_S)


def inspect(args):
    """Prints what Vultr says about the servers of a run: for diagnosing a failed run before `down`."""
    with open(args.state) as f:
        state = json.load(f)
    groups = set()
    for s in state.get("servers", []):
        if "id" not in s:
            continue
        kind = KINDS[bool(state.get("metal"))]
        i = call("GET", f"{kind['path']}/{s['id']}")[kind["one"]]
        print(f"{s['role']:9}{i.get('region')} status={i.get('status')} power={i.get('power_status')} "
              f"server={i.get('server_status')} os={i.get('os')} firewall={i.get('firewall_group_id') or 'none'}")
        if i.get("firewall_group_id"):
            groups.add(i["firewall_group_id"])
    for g in groups:
        for r in listing(f"/firewalls/{g}/rules", "firewall_rules"):
            source = "anywhere" if r.get("subnet_size") == 0 else f"one host (/{r.get('subnet_size')})"
            print(f"  rule {r.get('ip_type')} {r.get('protocol')} port={r.get('port')} "
                  f"from {source} action={r.get('action')}")


def age_hours(item):
    created = datetime.datetime.fromisoformat(item["date_created"].replace("Z", "+00:00"))
    return (datetime.datetime.now(datetime.timezone.utc) - created).total_seconds() / 3600


def janitor(args):
    alive = set()
    for inst, run, ttl in ours():
        age = age_hours(inst)
        expired = age >= ttl
        print(f"{run} {inst['region']} age {age:.1f} h, limit {ttl} h{' -> delete' if expired else ''}")
        if expired and not args.dry_run:
            call("DELETE", f"{inst['_path']}/{inst['id']}")
        else:
            alive.add(run)
    if not args.dry_run:
        time.sleep(POLL_S)
        drop_extras(lambda item, run: run not in alive and age_hours(item) >= 1)


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = p.add_subparsers(dest="cmd", required=True)
    for name in ("plan", "up"):
        s = sub.add_parser(name)
        s.add_argument("--from", dest="sender", default="fra", help="sender region")
        s.add_argument("--to", default="jnb", help="receiver regions, comma separated; empty = sender only")
        s.add_argument("--plans", default=PLANS, help="plans in order of preference")
        s.add_argument("--ttl", type=int, default=3, help="hours until the janitor deletes the run")
        s.add_argument("--max-usd", type=float, default=1.0)
        s.add_argument("--traffic-gb", type=float, default=30, help="expected traffic, for the estimate")
        s.add_argument("--metal", action="store_true", help="bare metal servers (plans from /plans-metal)")
        if name == "up":
            s.add_argument("--key", required=True, help="SSH public key file")
            s.add_argument("--state", required=True)
            s.add_argument("--run", help="run-<id>")
    sub.add_parser("down").add_argument("--state", required=True)
    sub.add_parser("inspect").add_argument("--state", required=True)
    sub.add_parser("janitor").add_argument("--dry-run", action="store_true")
    args = p.parse_args()
    try:
        {"plan": choose, "up": up, "down": down, "inspect": inspect, "janitor": janitor}[args.cmd](args)
    except RuntimeError as err:
        sys.exit(f"ERROR: {err}")


if __name__ == "__main__":
    main()
