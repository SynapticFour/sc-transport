"""gcp.py against a fake gcloud: python3 -m unittest discover -s infra/gcp"""
import json
import os
import subprocess
import sys
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import gcp  # noqa: E402


class GcpTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.fake_state = os.path.join(self.tmp.name, "fake.json")
        self.state = os.path.join(self.tmp.name, "state.json")
        self.pub = os.path.join(self.tmp.name, "key.pub")
        with open(self.pub, "w") as f:
            f.write("ssh-ed25519 AAAA test")
        # Something of the user's that must survive everything.
        with open(self.fake_state, "w") as f:
            json.dump({"networks": {"default": {"name": "default", "mtu": 1460, "creationTimestamp": "2020-01-01T00:00:00+00:00"}},
                       "subnets": {}, "firewalls": {"default-allow-ssh": {"name": "default-allow-ssh", "network": "global/networks/default",
                                                                          "sourceRanges": ["0.0.0.0/0"], "allowed": "tcp:22"}},
                       "instances": {"web": {"name": "web", "zone": "projects/p/zones/europe-west3-a", "labels": {"app": "web"},
                                             "network": "default", "creationTimestamp": "2020-01-01T00:00:00+00:00",
                                             "networkInterfaces": [{}]}}}, f)

    def tearDown(self):
        self.tmp.cleanup()

    def cli(self, *args, fail=""):
        fake = os.path.join(HERE, "fake_gcloud.py")
        env = dict(os.environ, GCLOUD=fake, FAKE_GCLOUD_STATE=self.fake_state, FAKE_GCLOUD_FAIL=fail,
                   GCP_POLL_S="0.01")
        env.pop("GCP_PROJECT", None)
        return subprocess.run([sys.executable, os.path.join(HERE, "gcp.py"), *args], env=env,
                              capture_output=True, text=True, timeout=60)

    def world(self):
        with open(self.fake_state) as f:
            return json.load(f)

    def calls(self):
        with open(self.fake_state + ".log") as f:
            return [json.loads(line) for line in f]

    def up(self, *extra, fail=""):
        return self.cli("up", "--key", self.pub, "--state", self.state, "--run", "run-1", *extra, fail=fail)

    def assert_only_own_left(self):
        w = self.world()
        self.assertEqual(list(w["instances"]), ["web"])
        self.assertEqual(list(w["networks"]), ["default"])
        self.assertEqual(list(w["firewalls"]), ["default-allow-ssh"])
        self.assertEqual(w["subnets"], {})

    def test_plan_creates_nothing_and_respects_the_cap(self):
        r = self.cli("plan", "--spent", "0", "--cap", "50")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertFalse(os.path.exists(self.fake_state + ".log"))
        plan = os.path.join(self.tmp.name, "plan.json")
        r = self.cli("plan", "--spent", "45", "--cap", "50", "--plan-out", plan)
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("REFUSED", r.stderr)
        self.assertFalse(os.path.exists(plan), "a refused run must not be charged")

    def test_refused_run_creates_nothing(self):
        r = self.up("--spent", "49.5", "--cap", "50")
        self.assertNotEqual(r.returncode, 0)
        self.assertFalse(os.path.exists(self.fake_state + ".log"))

    def test_up_builds_a_private_jumbo_network_and_down_removes_it(self):
        r = self.up("--ssh-source", "198.51.100.7/32")
        self.assertEqual(r.returncode, 0, r.stderr)
        w = self.world()
        self.assertEqual(w["networks"]["sct-bench-run-1"]["mtu"], 8896)
        self.assertEqual(w["firewalls"]["sct-bench-run-1-ssh"]["sourceRanges"], ["198.51.100.7/32"])
        self.assertEqual(w["firewalls"]["sct-bench-run-1-internal"]["sourceRanges"], ["10.77.0.0/16"])
        vms = [i for i in w["instances"].values() if i["labels"].get("sct-bench") == "1"]
        self.assertEqual(len(vms), 2)
        self.assertTrue(all(v["maxRunDuration"] == "3h" and v["terminationAction"] == "DELETE" for v in vms))
        with open(self.state) as f:
            servers = json.load(f)["servers"]
        self.assertTrue(all(s["internal_ip"].startswith("10.77.") and s["ip"] for s in servers))
        create = [c for c in self.calls() if c[:3] == ["compute", "instances", "create"]][0]
        self.assertTrue(all(v["nicType"] == "GVNIC" for v in vms))
        self.assertIn("--no-service-account", create)
        self.assertEqual(self.cli("down", "--run", "run-1").returncode, 0)
        self.assert_only_own_left()

    def test_watchdog_limits_split_the_traffic_budget(self):
        r = self.up("--traffic-gb", "100")
        self.assertEqual(r.returncode, 0, r.stderr)
        with open(self.state) as f:
            limits = json.load(f)["budget"]["tx_limit_bytes"]
        self.assertAlmostEqual(limits["sender"], 90 * 2**30, delta=2)
        self.assertAlmostEqual(limits["receiver1"], 10 * 2**30, delta=2)
        script = [c for c in self.calls() if c[:3] == ["compute", "instances", "create"]][0]
        startup = [a for a in script if a.startswith("--metadata-from-file=")][0].split("startup-script=")[1]
        self.assertTrue(startup.endswith("startup-sender.sh"))

    def test_falls_back_to_the_next_machine_type_on_quota(self):
        r = self.up(fail="c3-standard-4")
        self.assertEqual(r.returncode, 0, r.stderr)
        with open(self.state) as f:
            self.assertEqual({s["machine_type"] for s in json.load(f)["servers"]}, {"n2-standard-4"})
        self.cli("down", "--run", "run-1")
        self.assert_only_own_left()

    def test_down_cleans_up_after_a_failed_start(self):
        r = self.up(fail="c3-standard-4,n2-standard-4,e2-standard-4")
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("sct-bench-run-1", self.world()["networks"])
        self.assertEqual(self.cli("down", "--run", "run-1").returncode, 0)
        self.assert_only_own_left()

    def test_janitor_deletes_only_expired_runs(self):
        self.up()
        self.cli("janitor")
        self.assertEqual(len(self.world()["instances"]), 3)
        w = self.world()
        for group in ("instances", "networks"):
            for item in w[group].values():
                item["creationTimestamp"] = "2020-01-01T00:00:00+00:00"
        with open(self.fake_state, "w") as f:
            json.dump(w, f)
        self.cli("janitor", "--dry-run")
        self.assertEqual(len(self.world()["instances"]), 3)
        self.assertEqual(self.cli("janitor").returncode, 0)
        self.assert_only_own_left()

    def test_cost_counts_unreachable_vms_at_their_limit(self):
        self.up("--traffic-gb", "100")
        tx = os.path.join(self.tmp.name, "tx.json")
        out = os.path.join(self.tmp.name, "cost.json")
        with open(tx, "w") as f:
            json.dump({"sender": 50 * 2**30}, f)  # receiver did not answer
        self.assertEqual(self.cli("cost", "--state", self.state, "--tx", tx, "--out", out).returncode, 0)
        with open(out) as f:
            c = json.load(f)
        self.assertEqual(c["servers"]["sender"]["sent_gib"], 50.0)
        self.assertTrue(c["servers"]["receiver1"]["sent_estimated"])
        self.assertLess(c["actual_usd"], c["upper_usd"])

    def test_rates_follow_the_price_table(self):
        self.assertEqual(gcp.rate("europe-west3", "us-east4"), 0.05)
        self.assertEqual(gcp.rate("europe-west3", "africa-south1"), 0.11)
        self.assertEqual(gcp.rate("europe-west3", "asia-southeast3"), gcp.UNKNOWN_RATE)


if __name__ == "__main__":
    unittest.main()


class LedgerTest(unittest.TestCase):
    def test_counts_measured_cost_or_the_upper_bound(self):
        import ledger
        with tempfile.TemporaryDirectory() as tmp:
            book = os.path.join(tmp, "gcp", "ledger.csv")
            self.assertEqual(ledger.spent(book), 0.0)
            measured = os.path.join(tmp, "a", "fra-us")
            os.makedirs(measured)
            with open(os.path.join(tmp, "a", "gcp-plan.json"), "w") as f:
                json.dump({"upper_usd": 13.0}, f)
            with open(os.path.join(measured, "gcp-cost.json"), "w") as f:
                json.dump({"upper_usd": 13.0, "actual_usd": 4.2}, f)
            crashed = os.path.join(tmp, "b")
            os.makedirs(crashed)
            with open(os.path.join(crashed, "gcp-plan.json"), "w") as f:
                json.dump({"upper_usd": 9.5}, f)
            ledger.append(book, "run-a", os.path.join(tmp, "a"))
            ledger.append(book, "run-b", crashed)
            ledger.append(book, "run-c", os.path.join(tmp, "missing"))
            self.assertEqual(ledger.spent(book), 13.7)
