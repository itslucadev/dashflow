#!/usr/bin/env bun
// Records ONE app's clipboard shelf (real, non-agent launch) while a fixed input timeline runs.
// Run it once per app with the same timeline; export-shelf-parity.py stacks the two recordings.
//
//   bun tools/record-shelf-parity.mjs --app clippy|dashflow --pid <pid> [--out <dir>]
//
// Why not record-parity.mjs: that script drives an agent session, and under an agent session Exact
// paints menus itself instead of opening the real NSMenu, so the context popover would not match.
// The shelf must be open and visible before starting. Every step is guarded: if the shelf window of
// that pid is gone the run stops (no blind clicks into other apps).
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
const here = import.meta.dirname;

const out = path.resolve(
  args.out ??
    path.join(here, "../../../captures/parity/2026-11-20-shelf-icloud")
);

const tools = path.join(out, "tools");
const { app } = args;
const pid = Number(args.pid);

if (!["clippy", "dashflow"].includes(app) || !pid) {
  throw new Error("usage: --app clippy|dashflow --pid <pid>");
}

// Panel geometry (points) and per-app click targets, relative to the panel's top-left.
const G = {
  clippy: {
    card1: [158, 223],
    panel: { h: 374, w: 1488, x: 12, y: 596 },
    plus: [1422, 43],
    winName: "Clippy",
  },
  dashflow: {
    card1: [160, 209],
    panel: { h: 374, w: 1480, x: 16, y: 592 },
    plus: [1434, 43],
    winName: "Dashflow",
  },
}[app];

const abs = ([dx, dy]) => [G.panel.x + dx, G.panel.y + dy];

const sh = (cmd, a) => spawnSync(cmd, a, { encoding: "utf-8" });

const key = (script) =>
  sh("osascript", ["-e", `tell application "System Events" to ${script}`]);

const shelfOpen = () => {
  const r = sh(path.join(tools, "winfo"), [G.winName]);

  try {
    return JSON.parse(r.stdout).some((w) => w.pid === pid && w.w === G.panel.w);
  } catch {
    return false;
  }
};

// The timeline: same keys, same times for both apps. `t` is seconds after the recording started.
const steps = [
  {
    label: "type 'pa' (type-to-search)",
    run: () => key('keystroke "pa"'),
    t: 1.5,
  },
  {
    label: "select all + delete (clear search)",
    run: () => {
      key("key code 0 using command down");
      key("key code 51");
    },
    t: 3.5,
  },
  { label: "Right arrow", run: () => key("key code 124"), t: 5 },
  { label: "Right arrow", run: () => key("key code 124"), t: 5.8 },
  { label: "Left arrow", run: () => key("key code 123"), t: 6.6 },
  { label: "Tab (next board)", run: () => key("key code 48"), t: 8 },
  {
    label: "Shift+Tab (previous board)",
    run: () => key("key code 48 using shift down"),
    t: 9.5,
  },
  {
    label: "right-click first card (context menu)",
    run: () =>
      sh(path.join(tools, "mouse"), ["right", ...abs(G.card1).map(String)]),
    t: 11,
  },
  { label: "Escape (close menu)", run: () => key("key code 53"), t: 13.5 },
  {
    label: "click '+' (new board)",
    run: () =>
      sh(path.join(tools, "mouse"), ["left", ...abs(G.plus).map(String)]),
    t: 15,
  },
  {
    label: "Escape (cancel new board)",
    run: () => key("key code 53"),
    t: 17.5,
  },
];

const DURATION = 20;

mkdirSync(path.join(out, "video"), { recursive: true });

const mov = path.join(out, "video", `${app}-shelf.mov`);

if (!shelfOpen()) {
  console.error("shelf not open for pid", pid);
  process.exit(2);
}

const { x, y, w, h } = G.panel;

const rec = spawn(
  "screencapture",
  ["-x", "-C", "-k", "-v", `-V${DURATION}`, `-R${x},${y},${w},${h}`, mov],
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

  if (!shelfOpen()) {
    timeline.push({
      label: s.label,
      skipped: "shelf not visible, aborted",
      t: s.t,
    });

    return;
  }

  const at = (Date.now() - t0) / 1000;
  s.run();
  timeline.push({ actual: Number(at.toFixed(2)), label: s.label, t: s.t });
  await runStep(i + 1);
};

await runStep(0);

await once(rec, "exit");

writeFileSync(
  path.join(out, "video", `${app}-timeline.json`),
  JSON.stringify(
    { app, durationSeconds: DURATION, panel: G.panel, pid, steps: timeline },
    null,
    2
  )
);

console.log(JSON.stringify(timeline, null, 1));
