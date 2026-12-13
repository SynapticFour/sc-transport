#!/bin/bash
# Delete the servers, firewall and SSH key of the last Hetzner run. ALWAYS run after a test.
set -euo pipefail
STATE="${SCT_STATE:-/tmp/sct-wan.env}"
# shellcheck disable=SC1090
source "$STATE"
: "${HCLOUD_RUN:?state file is not from infra/hetzner/start_wan_test.sh}"
for name in $(hcloud server list -l run="$HCLOUD_RUN" -o noheader -o columns=name); do
  hcloud server delete "$name"
done
# A firewall stays attached for a few seconds after its servers are gone; retry.
for _ in 1 2 3 4 5 6; do
  [ -z "$(hcloud firewall list -l run="$HCLOUD_RUN" -o noheader -o columns=name)" ] && break
  hcloud firewall delete "$HCLOUD_RUN" >/dev/null 2>&1 || sleep 10
done
hcloud ssh-key delete "$HCLOUD_RUN" >/dev/null 2>&1 || true
left="$(hcloud server list -l run="$HCLOUD_RUN" -o noheader | wc -l)"
[ "$left" -eq 0 ] || { echo "ERROR: $left server(s) of run $HCLOUD_RUN still exist" >&2; exit 1; }
echo "Deleted run $HCLOUD_RUN. Check: hcloud server list -l purpose=sct-wan-test"
