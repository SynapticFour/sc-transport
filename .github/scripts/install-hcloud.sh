#!/bin/bash
# Installs the hcloud CLI from its GitHub release (pinned) into /usr/local/bin.
set -euo pipefail
VERSION="${HCLOUD_CLI_VERSION:-latest}"
tmp="$(mktemp -d)"
if [ "$VERSION" = latest ]; then
  gh release download -R hetznercloud/cli -p 'hcloud-linux-amd64.tar.gz' -D "$tmp"
else
  gh release download "$VERSION" -R hetznercloud/cli -p 'hcloud-linux-amd64.tar.gz' -D "$tmp"
fi
tar -xzf "$tmp/hcloud-linux-amd64.tar.gz" -C "$tmp"
sudo install -m 0755 "$tmp/hcloud" /usr/local/bin/hcloud
hcloud version
