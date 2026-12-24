#!/usr/bin/env bun
// Dashflow-only recording of the Settings window: General -> Modules -> iCloud (no reference: Tinycast has no iCloud pane).
//   bun tools/record-icloud-settings.mjs --pid <pid> [--out <dir>]   (settings window must be open; tools dir = <out>/tools)
import { spawn, spawnSync } from "node:child_process";
import { once } from "node:events";
import { mkdirSync, writeFileSync } from "node:fs";
import path from "node:path";
import { setTimeout as sleep } from "node:timers/promises";

const argEntries = [];
const argv = process.argv.slice(2);

for (const [i, v] of argv.entries()) {
  if (v.startsWith("--")) {
    argEntries.push([v.slice(2), argv[i + 1]]);
  }
}

const args = Object.fromEntries(argEntries);

const out = path.resolve(
  args.out ??
    path.join(
      import.meta.dirname,
      "../../../captures/parity/2026-11-20-shelf-icloud"
    )
);

const tools = path.join(out, "tools");
const pid = Number(args.pid);
const win = { h: 700, w: 900, x: 306, y: 95 };

const open = () => {
  try {
    return JSON.parse(
      spawnSync(path.join(tools, "winfo"), ["Dashflow"], { encoding: "utf-8" })
        .stdout
    ).some((w) => w.pid === pid && w.w === win.w && w.h === win.h);
  } catch {
    return false;
  }
};

const move = (x, y) =>
  spawnSync(path.join(tools, "mouse"), ["move", String(x), String(y)]);

const click = (x, y) =>
  spawnSync(path.join(tools, "mouse"), ["left", String(x), String(y)]);

// sidebar targets are absolute screen coordinates: General (384,230), Modules (384,262), iCloud (384,294)
const steps = [
  {
    label: "click sidebar General (first click activates window)",
    run: () => click(384, 230),
    t: 1.5,
  },
  { label: "click sidebar General", run: () => click(384, 230), t: 2.2 },
  { label: "click sidebar Modules", run: () => click(384, 262), t: 3.2 },
  { label: "click sidebar iCloud", run: () => click(384, 294), t: 4.8 },
  {
    label: "move pointer over the iCloud Sync toggle (no click)",
    run: () => move(1158, 219),
    t: 6.5,
  },
  {
    label: "move pointer to the empty content area",
    run: () => move(800, 600),
    t: 8,
  },
  { label: "move pointer over the sidebar", run: () => move(384, 460), t: 9.5 },
];

const DURATION = 18;

mkdirSync(path.join(out, "video"), { recursive: true });

if (!open()) {
  console.error("settings window not open");
  process.exit(2);
}

const mov = path.join(out, "video", "dashflow-icloud-settings.mov");

const rec = spawn(
  "screencapture",
  [
    "-x",
    "-C",
    "-k",
    "-v",
    `-V${DURATION}`,
    `-R${win.x},${win.y},${win.w},${win.h}`,
    mov,
  ],
  { stdio: "ignore" }
);

const t0 = Date.now();
const timeline = [];

const runStep = async (i) => {
  const s = steps[i];

  if (!s) {
    return;
  }

  const wait = s.t * 1000 - (Date.now() - t0);

  if (wait > 0) {
    await sleep(wait);
  }

  if (!open()) {
    timeline.push({
      label: s.label,
      skipped: "settings window not visible, aborted",
      t: s.t,
    });

    return;
  }

  s.run();
  timeline.push({
    actual: Number(((Date.now() - t0) / 1000).toFixed(2)),
    label: s.label,
    t: s.t,
  });
  await runStep(i + 1);
};

await runStep(0);

await once(rec, "exit");

writeFileSync(
  path.join(out, "video", "dashflow-icloud-settings-timeline.json"),
  JSON.stringify(
    { durationSeconds: DURATION, pid, steps: timeline, window: win },
    null,
    2
  )
);

console.log(JSON.stringify(timeline));
