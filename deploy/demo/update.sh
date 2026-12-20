#!/usr/bin/env bash
# Move the demo to another pinned image version, then reset it (fresh data on the new version).
#   ./update.sh 0.1.4
set -euo pipefail
DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
version="${1:?usage: ./update.sh <version>   e.g. ./update.sh 0.1.4}"
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+([-.][0-9A-Za-z.]+)?$ ]] || { echo "not a version: $version" >&2; exit 1; }
[ "$version" != latest ] || { echo "pin a version, not latest" >&2; exit 1; }
image="$(grep -E '^RUSTECK_IMAGE=' "$DIR/.env" | tail -n 1 | cut -d= -f2-)"
image="${image:-ghcr.io/rusteck/rusteck-admin}"
# Fail before touching anything if the tag doesn't exist.
docker pull "$image:$version"
previous="$(grep -E '^RUSTECK_VERSION=' "$DIR/.env" | tail -n 1 | cut -d= -f2- || true)"
if grep -qE '^RUSTECK_VERSION=' "$DIR/.env"; then
  sed -i.bak -E "s/^RUSTECK_VERSION=.*/RUSTECK_VERSION=$version/" "$DIR/.env"
else
  echo "RUSTECK_VERSION=$version" >> "$DIR/.env"
fi
echo "RUSTECK_VERSION: ${previous:-unset} -> $version (old .env kept as .env.bak)"
exec "$DIR/reset.sh"
