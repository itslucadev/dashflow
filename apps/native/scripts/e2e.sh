#!/bin/sh
# Runs the macOS E2E scenarios: `sh scripts/e2e.sh [self-built|official]`, both without an argument.
# - self-built: the app as anyone builds it, without the license check. All scenarios but the license ones.
# - official: the app with the license check on (its own target directory, so neither build replaces the
#   other), talking to a local Polar stand-in. Only the scenarios named for it below.
# Both runs share the stand-in, so the self-built one can prove that it is never asked, and its test clock.
# No link reaches the real browser and no setting iCloud: the test builds use files the stand-in reads.
#
# The clipboard scenarios write test strings to the system pasteboard;
# a running installed Dashflow would capture them into the real history and sync them to every Mac.
# So it is quit for the run and relaunched afterwards (it does not capture what changed while quit).
# The pasteboard is saved before the run and restored before the relaunch. What the person copies meanwhile
# is saved too, and stays when it is the last copy: only the run's own copies are replaced, which
# start with $own or, without a text, carry the pasteboard type app.lucabecker.dashflow.e2e.
set -u
builds=${1:-self-built official}
app=/Applications/Dashflow.app
running() { ps -axo comm= | grep -qx "$app/Contents/MacOS/Dashflow"; }
was_running=0
if running; then
  was_running=1
  osascript -e 'tell application id "app.lucabecker.dashflow" to quit' >/dev/null
  i=0
  while running; do
    i=$((i + 1))
    if [ "$i" -gt 30 ]; then echo "installed Dashflow did not quit" >&2; exit 1; fi
    sleep 0.5
  done
fi
scratch=$(mktemp -d)
own=DASHFLOW-E2E
pasteboard=
watcher=
stand_in=
finish() {
  if [ -n "$stand_in" ]; then kill "$stand_in" 2>/dev/null; fi
  if [ -n "$watcher" ]; then kill "$watcher" 2>/dev/null; fi
  if [ -n "$pasteboard" ]; then
    swift tools/preserve-clipboard.swift restore "$pasteboard" "$own" \
      || { echo "the clipboard was not restored; its backup: $pasteboard" >&2; scratch=; }
  fi
  if [ -n "$scratch" ]; then rm -rf "$scratch"; fi
  if [ "$was_running" = 1 ]; then open -g "$app"; fi
}
trap finish EXIT
trap 'exit 130' INT TERM
mkdir -p .exact/artifacts/sync-backup .exact/artifacts/license
rm -f .exact/artifacts/license/*.dashflow
swift tools/preserve-clipboard.swift save "$scratch/pasteboard.json" || exit 1
pasteboard=$scratch/pasteboard.json
swift tools/preserve-clipboard.swift watch "$pasteboard" "$own" &
watcher=$!
started=$scratch/started
touch "$started"

# The scenarios name this address in full, so the port is fixed.
polar=http://127.0.0.1:47321
clock=$scratch/clock
browser=$scratch/browser
icloud=$scratch/icloud.json
lid=$scratch/lid.json
rm -f .exact/artifacts/polar-stand-in.jsonl
bun tools/polar-stand-in.mjs --port "${polar##*:}" --clock "$clock" \
  --browser "$browser" --icloud "$icloud" --lid "$lid" --log .exact/artifacts/polar-stand-in.jsonl > "$scratch/stand-in.log" 2>&1 &
stand_in=$!
i=0
until curl -fs "$polar/control/calls" >/dev/null 2>&1; do
  i=$((i + 1))
  if [ "$i" -gt 50 ] || ! kill -0 "$stand_in" 2>/dev/null; then
    echo "the Polar stand-in did not start:" >&2; cat "$scratch/stand-in.log" >&2; exit 1
  fi
  sleep 0.1
done
if ! kill -0 "$stand_in" 2>/dev/null; then
  echo "another program answers at $polar" >&2; exit 1
fi

export DASHFLOW_TEST_OVERRIDES=1 DASHFLOW_POLAR_URL="$polar" DASHFLOW_TEST_CLOCK="$clock" DASHFLOW_TEST_BROWSER="$browser" DASHFLOW_TEST_ICLOUD="$icloud" DASHFLOW_TEST_LID="$lid"
# The License Keys of the scenarios may only be in Exact's secret store, which stands in for the Keychain.
license_leaks() {
  key=DASHFLOW-E2E00000
  backup=.exact/artifacts/license/e2e.dashflow
  data=${TMPDIR:-/tmp}/dashflow-tools-tests
  settings=$(find "$data" -path '*/config/settings.json' -newer "$started")
  if [ -z "$settings" ] || ! unzip -tq "$backup" >/dev/null; then
    echo "License Key leaks: no settings file or no backup to look into"; return 1
  fi
  if unzip -p "$backup" | grep -aq "$key"; then echo "License Key leaks: in the backup"; return 1; fi
  found=$(find "$data" -type f -newer "$started" -exec grep -al "$key" {} +)
  if [ -n "$found" ]; then echo "License Key leaks: in $found"; return 1; fi
  echo "License Key leaks: none in the backup, the settings file and the app's data"
}
status=0
for build in $builds; do
  case $build in
    self-built)
      env -u DASHFLOW_LICENSE_CHECK bun exact.mjs test macos \
        app.test.contract clipboard.test.contract self-built.test.contract awake.test.contract \
        > .exact/artifacts/e2e.log 2>&1 || status=1
      ;;
    official)
      DASHFLOW_LICENSE_CHECK=1 CARGO_TARGET_DIR="$PWD/target/official" bun exact.mjs test macos \
        license.test.contract license-check.test.contract license-manage.test.contract \
        history-limit.test.contract text-search.test.contract pinboards.test.contract \
        pro-services.test.contract \
        > .exact/artifacts/e2e-official.log 2>&1 || status=1
      license_leaks >> .exact/artifacts/e2e-official.log || status=1
      ;;
    *) echo "unknown build: $build" >&2; exit 2 ;;
  esac
done
exit $status
