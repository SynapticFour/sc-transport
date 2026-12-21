"""vultr.py against a fake API: python3 -m unittest discover -s infra/vultr"""
import datetime
import http.server
import json
import os
import subprocess
import sys
import tempfile
import threading
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))


class Fake:
    def __init__(self):
        self.instances, self.firewalls, self.keys, self.rules, self.posts = {}, {}, {}, [], 0
        self.fail_post_at = None


def handler(fake):
    class H(http.server.BaseHTTPRequestHandler):
        def log_message(self, *a):
            pass

        def reply(self, code, body=None):
            self.send_response(code)
            self.end_headers()
            self.wfile.write(json.dumps(body).encode() if body is not None else b"")

        def do_GET(self):
            path = self.path.split("?")[0]
            fixed = {
                "/plans": {"plans": [{"id": "vc2-2c-4gb", "monthly_cost": 20}, {"id": "vhf-2c-4gb", "monthly_cost": 24}]},
                "/regions": {"regions": [{"id": "fra", "city": "Frankfurt", "country": "DE"},
                                         {"id": "jnb", "city": "Johannesburg", "country": "ZA"}]},
                "/regions/fra/availability": {"available_plans": ["vc2-2c-4gb"]},
                "/regions/jnb/availability": {"available_plans": ["vhf-2c-4gb"]},
                "/os": {"os": [{"id": 2284, "name": "Ubuntu 24.04 LTS x64"}]},
                "/instances": {"instances": list(fake.instances.values())},
                "/bare-metals": {"bare_metals": []},
                "/firewalls": {"firewall_groups": list(fake.firewalls.values())},
                "/ssh-keys": {"ssh_keys": list(fake.keys.values())},
            }
            if path.startswith("/instances/"):
                inst = fake.instances[path.split("/")[2]]
                inst["status"], inst["main_ip"] = "active", "192.0.2." + inst["id"]
                return self.reply(200, {"instance": inst})
            self.reply(200, fixed[path])

        def do_POST(self):
            body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
            fake.posts += 1
            if fake.posts == fake.fail_post_at:
                return self.reply(500, {"error": "boom"})
            now = datetime.datetime.now(datetime.timezone.utc).isoformat()
            item = {**body, "id": str(fake.posts), "date_created": now}
            if self.path == "/instances":
                item.update(status="pending", main_ip="0.0.0.0")
                fake.instances[item["id"]] = item
                return self.reply(202, {"instance": item})
            if self.path == "/firewalls":
                fake.firewalls[item["id"]] = item
                return self.reply(201, {"firewall_group": item})
            if self.path == "/ssh-keys":
                fake.keys[item["id"]] = item
                return self.reply(201, {"ssh_key": item})
            fake.rules.append(body)
            self.reply(201, {"firewall_rule": body})

        def do_DELETE(self):
            _, kind, ident = self.path.split("/")
            {"instances": fake.instances, "firewalls": fake.firewalls, "ssh-keys": fake.keys}[kind].pop(ident, None)
            self.reply(204)

    return H


class VultrTest(unittest.TestCase):
    def setUp(self):
        self.fake = Fake()
        self.server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), handler(self.fake))
        threading.Thread(target=self.server.serve_forever, daemon=True).start()
        self.tmp = tempfile.TemporaryDirectory()
        self.state = os.path.join(self.tmp.name, "state.json")
        self.pub = os.path.join(self.tmp.name, "key.pub")
        with open(self.pub, "w") as f:
            f.write("ssh-ed25519 AAAA test")
        # Something of the user's that must survive everything.
        self.fake.instances["own"] = {"id": "own", "tags": ["web"], "region": "fra", "date_created": "2020-01-01T00:00:00+00:00"}
        self.fake.keys["own"] = {"id": "own", "name": "laptop", "date_created": "2020-01-01T00:00:00+00:00"}

    def tearDown(self):
        self.server.shutdown()
        self.server.server_close()
        self.tmp.cleanup()

    def cli(self, *args):
        env = dict(os.environ, VULTR_API_KEY="k", VULTR_POLL_S="0.01",
                   VULTR_API_URL=f"http://127.0.0.1:{self.server.server_port}")
        return subprocess.run([sys.executable, os.path.join(HERE, "vultr.py"), *args], env=env,
                              capture_output=True, text=True, timeout=60)

    def up(self, *extra):
        return self.cli("up", "--key", self.pub, "--state", self.state, "--run", "run-1", *extra)

    def assert_only_own_left(self):
        self.assertEqual(list(self.fake.instances), ["own"])
        self.assertEqual(list(self.fake.keys), ["own"])
        self.assertEqual(self.fake.firewalls, {})

    def test_plan_creates_nothing_and_falls_back_to_an_available_plan(self):
        r = self.cli("plan")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("vhf-2c-4gb", r.stdout)
        self.assertEqual(self.fake.posts, 0)

    def test_cost_limit_stops_before_creating(self):
        r = self.up("--max-usd", "0.10")
        self.assertNotEqual(r.returncode, 0)
        self.assertEqual(self.fake.posts, 0)

    def test_up_and_down(self):
        r = self.up()
        self.assertEqual(r.returncode, 0, r.stderr)
        with open(self.state) as f:
            self.assertEqual([s["role"] for s in json.load(f)["servers"]], ["sender", "receiver"])
        world = [x for x in self.fake.rules if x["subnet"] == "0.0.0.0"]
        self.assertEqual([x["port"] for x in world], ["22"])
        self.assertEqual(self.cli("down", "--state", self.state).returncode, 0)
        self.assert_only_own_left()

    def test_down_cleans_up_after_a_failed_start(self):
        self.fake.fail_post_at = 5  # key, firewall, rule, first server, second server fails
        self.assertNotEqual(self.up().returncode, 0)
        self.assertEqual(len(self.fake.instances), 2)
        self.assertEqual(self.cli("down", "--state", self.state).returncode, 0)
        self.assert_only_own_left()

    def test_janitor_deletes_only_expired_runs(self):
        self.up()
        self.cli("janitor")
        self.assertEqual(len(self.fake.instances), 3)
        for group in (self.fake.instances, self.fake.firewalls, self.fake.keys):
            for item in group.values():
                item["date_created"] = "2020-01-01T00:00:00+00:00"
        self.cli("janitor", "--dry-run")
        self.assertEqual(len(self.fake.instances), 3)
        self.assertEqual(self.cli("janitor").returncode, 0)
        self.assert_only_own_left()


if __name__ == "__main__":
    unittest.main()
