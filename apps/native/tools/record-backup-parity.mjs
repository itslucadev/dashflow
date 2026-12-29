// Tinycast Backup pane vs Dashflow Sync & Backup: identical timed inputs on both native apps,
// then a Dashflow-only clip of a real external edit of the settings file.
//   bun tools/record-backup-parity.mjs        (Tinycast must be running; never overlap UI runs)
import { spawn, execFileSync } from "node:child_process";
import { once } from "node:events";
import { mkdirSync, writeFileSync, readFileSync, rmSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import { setTimeout as wait } from "node:timers/promises";

import { open } from "../.exact/checkout/scripts/agent-session.mjs";

const native = path.resolve(import.meta.dir, "..");

const dir = path.resolve(
  native,
  "../../captures/parity/2026-11-22-sync-backup/video"
);

mkdirSync(dir, { recursive: true });

const scrollTool = path.resolve(
  native,
  "../../captures/parity/2026-11-20-shelf-icloud/tools/scroll"
);

const apple = (...lines) =>
  execFileSync(
    "/usr/bin/osascript",
    lines.flatMap((s) => ["-e", s]),
    { stdio: "ignore" }
  );

const bounds = (name, width) =>
  JSON.parse(
    execFileSync(
      "swift",
      [
        "-e",
        `import CoreGraphics;import Foundation;for r in CGWindowListCopyWindowInfo(.optionOnScreenOnly,kCGNullWindowID) as! [[String:Any]] where r[kCGWindowOwnerName as String] as? String == "${name}" {let b=r[kCGWindowBounds as String] as! [String:Any];if abs((b["Width"] as? Double ?? 0)-${width})<2 {print(String(data:try! JSONSerialization.data(withJSONObject:b),encoding:.utf8)!);break}}`,
      ],
      { encoding: "utf-8" }
    )
  );

const scroll = (rect, lines) =>
  execFileSync(scrollTool, [
    String(rect.X + rect.Width * 0.62),
    String(rect.Y + rect.Height * 0.55),
    String(lines),
  ]);

const events = [];
let recorder;

const record = async (name, rect, seconds, actions) => {
  // screencapture keeps an existing file, so a rerun would leave the old clip.
  rmSync(path.join(dir, `${name}.mov`), { force: true });
  const start = performance.now();
  recorder = spawn(
    "/usr/sbin/screencapture",
    [
      "-x",
      "-v",
      `-V${seconds}`,
      `-R${rect.X},${rect.Y},${rect.Width},${rect.Height}`,
      path.join(dir, `${name}.mov`),
    ],
    { stdio: "ignore" }
  );
  const done = once(recorder, "exit");

  // Each input waits for the one before: they are timed against the clip, not run together.
  const play = async ([step, ...rest]) => {
    if (!step) {
      return;
    }

    const [at, label, action] = step;
    await wait(Math.max(0, start + at * 1000 - performance.now()));
    await action();
    events.push({
      actual: +((performance.now() - start) / 1000).toFixed(3),
      at,
      clip: name,
      label,
    });
    await play(rest);
  };

  await play(actions);
  await done;
  recorder = undefined;
};

// The same inputs in both apps: Backup pane, untick and re-tick two export items, scroll to
// Settings File and back.
const inputs = (go, tick, rect) => [
  [1.5, "Open the backup pane", () => go()],
  [4, "Untick Notes", () => tick("notes")],
  [5.5, "Untick Launcher Learning", () => tick("learning")],
  [7, "Tick Notes", () => tick("notes")],
  [8.5, "Tick Launcher Learning", () => tick("learning")],
  [10, "Scroll down to Settings File", () => scroll(rect, -80)],
  [13, "Scroll back up", () => scroll(rect, 80)],
];

let session;

try {
  apple(
    'tell application "System Events" to tell process "Tinycast" to set visible to true',
    'tell application "System Events" to tell process "Tinycast" to set frontmost to true',
    'tell application "System Events" to key code 43 using {command down}'
  );
  await wait(600);

  const pid = execFileSync("pgrep", ["-x", "Tinycast"], {
    encoding: "utf-8",
  }).trim();

  const press = (label, role) =>
    execFileSync("swift", [
      path.resolve(native, "tools/reference-control.swift"),
      pid,
      label,
      ...(role ? [role] : []),
    ]);

  press("General", "AXStaticText");
  await wait(400);
  const label = { learning: "Launcher Learning", notes: "Notes" };
  const tinycast = bounds("Tinycast", 900);

  try {
    await record(
      "tinycast-backup",
      tinycast,
      16,
      inputs(
        () => press("Backup"),
        (part) => press(label[part], "AXCheckBox"),
        tinycast
      )
    );
  } finally {
    press("General", "AXStaticText");
  }

  const storage = `parity-video-backup-${Date.now()}`;
  session = await open({
    app: native,
    bind: ["global-shortcuts"],
    chrome: "platform",
    env: { EXACT_AGENT_ACTIVATE: "1" },
    host: "macos",
    size: [758, 64],
    storage,
    timing: "platform",
  });
  await wait(400);
  await session.tap("tray");
  await session.tap("tray-settings");
  // The settings window lays out after it opens.
  await wait(1200);
  await session.tap("settings-General");
  await wait(500);
  const dashflow = bounds("Dashflow", 900);
  await record(
    "dashflow-backup",
    dashflow,
    16,
    inputs(
      async () => {
        // Like Tinycast's helper, bring the low sidebar row into view first.
        execFileSync(scrollTool, [
          String(dashflow.X + 110),
          String(dashflow.Y + dashflow.Height * 0.6),
          "-30",
        ]);
        await wait(300);
        await session.tap("settings-Sync & Backup");
      },
      (part) => session.tap(`export-part-${part}`),
      dashflow
    )
  );

  // Dashflow only: a real edit of the settings file in another process applies in the app.
  const file = path.join(
    os.tmpdir(),
    "dashflow-tools-tests",
    storage,
    "config/settings.json"
  );

  const edit = (change) => {
    const json = JSON.parse(readFileSync(file, "utf-8"));
    change(json);
    writeFileSync(file, `${JSON.stringify(json, null, 2)}\n`);
  };

  await record("dashflow-settings-file", dashflow, 16, [
    [1, "Scroll down to Settings File", () => scroll(dashflow, -80)],
    [
      2.5,
      "Turn on Sync settings file",
      () => session.tap("toggle-settings-file"),
    ],
    [4.5, "Open General", () => session.tap("settings-General")],
    [
      6.5,
      "External edit: appearance dark, animations off",
      () =>
        edit((j) => {
          j.appearance = "dark";
          j.animationsEnabled = false;
        }),
    ],
    [
      11,
      "External edit: back to system, animations on",
      () =>
        edit((j) => {
          j.appearance = "system";
          j.animationsEnabled = true;
        }),
    ],
  ]);
  writeFileSync(
    path.join(dir, "backup-timeline.json"),
    JSON.stringify(
      {
        capture:
          "Native screen regions. Tinycast via real mouse events on AX positions, Dashflow via the Exact agent session; scroll via real wheel events",
        events,
        settingsFile: file,
      },
      null,
      2
    )
  );
} finally {
  if (recorder) {
    recorder.kill("SIGINT");
  }

  if (session) {
    writeFileSync(
      path.join(dir, "backup-recording-journal.json"),
      JSON.stringify(await session.logs())
    );
    await session.close();
  }
}
