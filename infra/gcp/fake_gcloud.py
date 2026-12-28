#!/usr/bin/env python3
"""A stand-in for the few gcloud commands gcp.py uses, for tests. State in $FAKE_GCLOUD_STATE.

$FAKE_GCLOUD_FAIL: machine types whose creation fails with a quota error.
Every call is appended to $FAKE_GCLOUD_STATE.log as one JSON line.
"""
import datetime
import json
import os
import sys

STATE = os.environ["FAKE_GCLOUD_STATE"]
ZONES = ["europe-west3-a", "europe-west3-b", "us-east4-a", "us-east4-c", "africa-south1-a"]


def load():
    if os.path.exists(STATE):
        with open(STATE) as f:
            return json.load(f)
    return {"networks": {}, "subnets": {}, "firewalls": {}, "instances": {}}


def parse(argv):
    pos, opts = [], {}
    for a in argv:
        if a.startswith("--"):
            k, _, v = a[2:].partition("=")
            opts[k] = v
        else:
            pos.append(a)
    return pos, opts


def now():
    return datetime.datetime.now(datetime.timezone.utc).isoformat()


def main():
    argv = sys.argv[1:]
    with open(STATE + ".log", "a") as f:
        f.write(json.dumps(argv) + "\n")
    pos, opts = parse(argv)
    st = load()
    out = None
    key = tuple(pos[:3]) if pos[1] != "networks" or pos[2] != "subnets" else tuple(pos[:4])
    if pos[:3] == ["compute", "zones", "list"]:
        out = [{"name": z, "status": "UP"} for z in ZONES]
    elif pos[:4] == ["compute", "networks", "subnets", "create"]:
        st["subnets"][pos[4]] = {"name": pos[4], "network": opts["network"], "region": "regions/" + opts["region"],
                                 "range": opts["range"]}
    elif pos[:4] == ["compute", "networks", "subnets", "list"]:
        out = [s for s in st["subnets"].values() if s["network"] == opts["network"]]
    elif pos[:4] == ["compute", "networks", "subnets", "delete"]:
        st["subnets"].pop(pos[4], None)
    elif key == ("compute", "networks", "create"):
        st["networks"][pos[3]] = {"name": pos[3], "mtu": int(opts["mtu"]), "creationTimestamp": now()}
    elif key == ("compute", "networks", "list"):
        out = list(st["networks"].values())
    elif key == ("compute", "networks", "delete"):
        net = pos[3]
        if any(s["network"] == net for s in st["subnets"].values()) or \
                any(r["network"].endswith("/" + net) for r in st["firewalls"].values()) or \
                any(i["network"] == net for i in st["instances"].values()):
            sys.stderr.write("ERROR: resource is in use\n")
            sys.exit(1)
        st["networks"].pop(net, None)
    elif key == ("compute", "firewall-rules", "create"):
        st["firewalls"][pos[3]] = {"name": pos[3], "network": "global/networks/" + opts["network"],
                                   "sourceRanges": opts["source-ranges"].split(","), "allowed": opts["allow"]}
    elif key == ("compute", "firewall-rules", "list"):
        out = list(st["firewalls"].values())
    elif key == ("compute", "firewall-rules", "delete"):
        st["firewalls"].pop(pos[3], None)
    elif key == ("compute", "instances", "create"):
        if opts["machine-type"] in os.environ.get("FAKE_GCLOUD_FAIL", "").split(","):
            sys.stderr.write(f"ERROR: Quota 'C3_CPUS' exceeded. Limit: 0.0 in region\n")
            sys.exit(1)
        labels = dict(kv.split("=") for kv in opts["labels"].split(","))
        nic = dict(kv.split("=") for kv in opts["network-interface"].split(","))
        n = len(st["instances"]) + 1
        st["instances"][pos[3]] = {
            "name": pos[3], "zone": "projects/p/zones/" + opts["zone"], "status": "RUNNING", "labels": labels,
            "machineType": opts["machine-type"], "network": nic["network"], "nicType": nic.get("nic-type"), "creationTimestamp": now(),
            "maxRunDuration": opts.get("max-run-duration"), "terminationAction": opts.get("instance-termination-action"),
            "networkInterfaces": [{"networkIP": f"10.77.0.{n}", "accessConfigs": [{"natIP": f"203.0.113.{n}"}]}]}
    elif key == ("compute", "instances", "describe"):
        out = st["instances"][pos[3]]
    elif key == ("compute", "instances", "list"):
        k, _, v = opts.get("filter", "").partition("=")
        label = k.split(".", 1)[1] if k.startswith("labels.") else None
        out = [i for i in st["instances"].values() if label is None or i["labels"].get(label) == v]
    elif key == ("compute", "instances", "delete"):
        st["instances"].pop(pos[3], None)
    else:
        sys.stderr.write(f"fake gcloud: unsupported {argv}\n")
        sys.exit(2)
    with open(STATE, "w") as f:
        json.dump(st, f)
    if out is not None:
        print(json.dumps(out))


if __name__ == "__main__":
    main()
