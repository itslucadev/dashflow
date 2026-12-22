#!/bin/sh
# Checks the license against the real Keychain, which a test drive never touches: a throwaway key and bundle ID, so
# no item, preference or file of the installed app is read or written. From apps/native:
#   sh tools/keychain-check.sh
# A clean clone needs what every build needs first: `bun exact.mjs --help`, then `bun install`.
# Builds first, then takes the native UI lock. Exit 1 when a line of the check says false; "item deleted: 44" means that
# the check left none. The build log is .exact/artifacts/keychain-build.log.
set -u
cd "$(dirname "$0")/.." || exit 1
id=app.lucabecker.dashflow.keychaincheck
polar=http://127.0.0.1:47321
git diff --quiet app.json || { echo "app.json has changes" >&2; exit 1; }
lock= stand_in= tmp= status=1
finish() {
  git checkout -q app.json
  if [ -n "$stand_in" ]; then kill "$stand_in" 2>/dev/null; fi
  if [ -n "$tmp" ]; then clean; fi
  if [ -n "$lock" ]; then rmdir /tmp/dashflow-native-ui.lock; fi
  exit "$status"
}
clean() {
  security delete-generic-password -s $id -a license >/dev/null 2>&1; echo "item deleted: $?"
  defaults delete $id 2>/dev/null
  for left in "Application Support/$id" "Application Support/exact/$id" "Preferences/$id.plist" "Caches/exact/$id"; do
    rm -rf "$HOME/Library/${left:?}"
  done
  # Exact's lock files for this bundle ID's secrets, named by its hash.
  leases="$HOME/Library/Application Support/exact/secret-leases/$(printf '%s' "$id" | shasum -a 256 | cut -d' ' -f1)"
  ls "$leases" 2>/dev/null | wc -l | sed 's/^ */lease files deleted: /'
  rm -rf "$leases" "$tmp"
}
trap finish EXIT
trap 'exit 130' INT TERM
sed -i '' "s/\"app.lucabecker.dashflow\"/\"$id\"/" app.json
export EXACT_FEEDBACK=0 DASHFLOW_TEST_OVERRIDES=1 DASHFLOW_POLAR_URL="$polar" DASHFLOW_LICENSE_CHECK=1 \
  CARGO_TARGET_DIR="$PWD/target/official"
mkdir -p .exact/artifacts
bun exact.mjs mac > .exact/artifacts/keychain-build.log 2>&1 || { tail -20 .exact/artifacts/keychain-build.log >&2; exit 1; }
until mkdir /tmp/dashflow-native-ui.lock 2>/dev/null; do sleep 2; done
lock=1
tmp=$(mktemp -d)
export DASHFLOW_DATA_DIR="$tmp/data" DASHFLOW_TEST_CLOCK="$tmp/clock" DASHFLOW_TEST_BROWSER="$tmp/browser" \
  DASHFLOW_TEST_ICLOUD="$tmp/icloud.json"
bun tools/polar-stand-in.mjs --clock "$tmp/clock" &
stand_in=$!
sleep 1
kill -0 "$stand_in" 2>/dev/null || { echo "the Polar stand-in did not start" >&2; exit 1; }
bun tools/keychain-check.mjs && status=0
