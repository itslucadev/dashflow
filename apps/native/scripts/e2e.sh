#!/bin/sh
# Runs the macOS E2E scenarios. The clipboard scenarios write test strings to the system pasteboard;
# a running installed Dashflow would capture them into the real history and sync them to every Mac.
# So it is quit for the run and relaunched afterwards (it does not capture what changed while quit).
set -u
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
restart() { if [ "$was_running" = 1 ]; then open -g "$app"; fi; }
trap restart EXIT
mkdir -p .exact/artifacts
bun exact.mjs test macos > .exact/artifacts/e2e.log 2>&1
