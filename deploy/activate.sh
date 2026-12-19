#!/usr/bin/env bash
# Runs on the server for each deploy (from .github/workflows/deploy.yml):
#   activate.sh <deploy path> <release name>
#
# Layout under the deploy path:
#   releases/<sha>/  one folder per deploy; the newest five are kept
#   shared/.env      production settings, written by hand once
#   shared/storage/  uploads and logs, kept across deploys
#   current          symlink to the live release; systemd runs current/QuadTrackRust
#
# The systemd units are named after the deploy folder: /srv/quadtrack runs
# quadtrack.service and quadtrack-reverb.service.
set -euo pipefail

base=${1%/}
release="$base/releases/$2"
shared="$base/shared"
service=$(basename "$base")

if [ ! -f "$shared/.env" ]; then
    echo "Missing $shared/.env: create it first (see deploy/README.md)." >&2
    exit 1
fi

mkdir -p "$shared/storage/app/public" "$shared/storage/logs"

cd "$release"
rm -rf storage
ln -s "$shared/storage" storage
ln -sfn "$shared/.env" .env

# A failed migration stops here, and the old release stays live.
./QuadTrackRust migrate --force

ln -sfn "$release" "$base/current.new"
mv -Tf "$base/current.new" "$base/current"

# The units resolve the current symlink when they start, so a restart runs the new
# release. Needs the sudo rule in deploy/README.md.
sudo -n /usr/bin/systemctl restart "$service" "$service-reverb"

cd "$base/releases"
ls -1t | tail -n +6 | { grep -vxF "$2" || true; } | xargs -r rm -rf
