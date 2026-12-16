import os

try:
    import requests
except Exception:  # pragma: no cover
    class _MissingRequests:
        def _missing(self, *args, **kwargs):
            raise RuntimeError("requests dependency is required for sct-rucio plugin")

        get = _missing
        post = _missing
        patch = _missing
        delete = _missing

    requests = _MissingRequests()

try:
    from rucio.transfertool.transfertool import TransferTool
except Exception:  # pragma: no cover
    class TransferTool:  # lightweight fallback for local linting/imports
        external_name = "sct"


class SctTransferTool(TransferTool):
    """
    sc-transport transfer tool plugin for Rucio.
    Calls sct-daemon REST API to submit and monitor transfers.
    The daemon requires a bearer token, read from SCT_DAEMON_API_TOKEN.
    """

    external_name = "sct"

    def __init__(self, external_host, **kwargs):
        self.api_base = f"http://{external_host}:7273/v1"

    @staticmethod
    def _headers():
        token = os.environ.get("SCT_DAEMON_API_TOKEN", "")
        return {"Authorization": f"Bearer {token}"} if token else {}

    def submit(self, transfers, job_params, timeout=None):
        transfer_ids = []
        for t in transfers:
            payload = {
                "source": getattr(t, "source_url", str(t)),
                "destination": getattr(t, "dest_url", "/tmp"),
                "priority": int(job_params.get("priority", 5)),
            }
            r = requests.post(
                f"{self.api_base}/transfer",
                json=payload,
                headers=self._headers(),
                timeout=timeout or 30,
            )
            r.raise_for_status()
            transfer_ids.append(r.json()["transfer_id"])
        return transfer_ids

    def query(self, transfer_ids, default_result=None):
        out = {}
        for transfer_id in transfer_ids:
            r = requests.get(f"{self.api_base}/transfer/{transfer_id}", headers=self._headers(), timeout=10)
            if r.status_code == 404:
                out[transfer_id] = default_result or {"state": "SUBMISSION_FAILED"}
                continue
            r.raise_for_status()
            status = r.json()["status"]
            state = {
                "queued": "SUBMITTED",
                "active": "SUBMITTING",
                "completed": "DONE",
                "failed": "FAILED",
                "cancelled": "CANCELED",
            }.get(status, "SUBMITTED")
            out[transfer_id] = {"state": state}
        return out

    def cancel(self, transfer_ids, timeout=None):
        for transfer_id in transfer_ids:
            requests.delete(
                f"{self.api_base}/transfer/{transfer_id}",
                headers=self._headers(),
                timeout=timeout or 30,
            ).raise_for_status()
        return True

    def update_priority(self, transfer_id, priority):
        requests.patch(
            f"{self.api_base}/transfer/{transfer_id}",
            json={"priority": int(priority)},
            headers=self._headers(),
            timeout=30,
        ).raise_for_status()
        return True


class SctRSEProtocol:
    """
    Direktes RSE-Protokoll für Rucio (Alternative zum TransferTool).
    Nutzt sct-cli direkt via subprocess statt REST API.
    Empfohlen für einfache Deployments ohne sct-daemon.
    """

    def __init__(self, protocol_attr, rse_settings, auth_token=None):
        self.hostname = protocol_attr["hostname"]
        self.port = protocol_attr.get("port", 9410)
        self.prefix = protocol_attr.get("prefix", "/")
        self._sct_bin = os.environ.get("SCT_BIN", "sct")

    def get(self, path, dest, transfer_timeout=None):
        """Download: sct receive --from host:port --file path --out dest"""
        import subprocess

        cmd = [
            self._sct_bin,
            "receive",
            "--from",
            f"{self.hostname}:{self.port}",
            "--file",
            path.lstrip("/"),
            "--out",
            dest,
            "--resume",
        ]
        r = subprocess.run(cmd, capture_output=True, timeout=transfer_timeout or 3600)
        if r.returncode != 0:
            raise RuntimeError(
                f"sct receive failed (rc={r.returncode}): "
                f"{r.stderr.decode(errors='replace')}"
            )

    def put(self, source, target, source_dir=None, transfer_timeout=None):
        """Upload: sct send --to host:port --file source"""
        import subprocess

        cmd = [
            self._sct_bin,
            "send",
            "--to",
            f"{self.hostname}:{self.port}",
            "--file",
            source,
            "--compression",
            "zstd",
        ]
        r = subprocess.run(cmd, capture_output=True, timeout=transfer_timeout or 3600)
        if r.returncode != 0:
            raise RuntimeError(
                f"sct send failed (rc={r.returncode}): "
                f"{r.stderr.decode(errors='replace')}"
            )

    def exists(self, path):
        return False  # Delegation an Rucio Replica-Catalog

    def stat(self, path):
        raise NotImplementedError

    def rename(self, path, new_path):
        raise NotImplementedError

    def delete(self, path):
        raise NotImplementedError
