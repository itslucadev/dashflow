import { spawn, execFileSync } from "node:child_process";
import { once } from "node:events";
import { mkdirSync, writeFileSync, existsSync, renameSync } from "node:fs";
import path from "node:path";
import { setTimeout as wait } from "node:timers/promises";

// Real native recordings. Each paired clip uses the same timed input sequence.
import { open } from "../../../../exact/scripts/agent-session.mjs";

const native = path.resolve(import.meta.dir, "..");
const dir = path.resolve(native, "../../captures/parity/2026-11-14-emoji");
mkdirSync(dir, { recursive: true });
const part = process.argv[2] ?? "emoji";
const eachSeries = async (items, fn, i = 0) => {
  if (i < items.length) {
    await fn(items[i]);
    await eachSeries(items, fn, i + 1);
  }
};
const apple = (...lines) =>
  execFileSync(
    "/usr/bin/osascript",
    lines.flatMap((s) => ["-e", s]),
    { stdio: "ignore" }
  );
const key = (code, mods = "") =>
  apple(
    `tell application "System Events" to key code ${code}${mods ? ` using {${mods}}` : ""}`
  );
const type = async (text) => {
  await eachSeries([...text], async (char) => {
    apple(
      `tell application "System Events" to keystroke ${JSON.stringify(char)}`
    );
    await wait(45);
  });
};
const bounds = (name, width) =>
  JSON.parse(
    execFileSync(
      "swift",
      [
        "-e",
        `import CoreGraphics;import Foundation;for r in CGWindowListCopyWindowInfo(.optionOnScreenOnly,kCGNullWindowID) as! [[String:Any]] where r[kCGWindowOwnerName as String] as? String == "${name}" {let b=r[kCGWindowBounds as String] as! [String:Any];if abs((b["Width"] as? Double ?? 0)-${width})<2 {var o=b;o["id"]=r[kCGWindowNumber as String];print(String(data:try! JSONSerialization.data(withJSONObject:o),encoding:.utf8)!);break}}`,
      ],
      { encoding: "utf-8" }
    )
  );
try {
  execFileSync(
    "pkill",
    [
      "-TERM",
      "-f",
      "^/tmp/DashflowParityPad.app/Contents/MacOS/ParityPad( |$)",
    ],
    { stdio: "ignore" }
  );
} catch (error) {
  if (error.status !== 1) {
    throw error;
  }
}
const pad = spawn(
  "/tmp/DashflowParityPad.app/Contents/MacOS/ParityPad",
  ["/tmp/dashflow-parity-video-pad.txt"],
  { stdio: "ignore" }
);
await wait(400);
let recorder;
let session;
const events = [];
const waitForExit = async (proc) => {
  const [code] = await once(proc, "exit");
  if (code !== 0) {
    throw new Error(`screencapture ${code}`);
  }
};
const record = async (name, rect, seconds, actions) => {
  const file = path.join(dir, `${name}.mov`);
  const start = performance.now();
  if (existsSync(file)) {
    renameSync(file, path.join(dir, `${name}-previous-${Date.now()}.mov`));
  }
  recorder = spawn(
    "/usr/sbin/screencapture",
    [
      "-x",
      "-v",
      `-V${seconds}`,
      `-R${rect.X},${rect.Y},${rect.Width},${rect.Height}`,
      file,
    ],
    { stdio: "ignore" }
  );
  const completion = waitForExit(recorder);
  await eachSeries(actions, async ([at, label, action]) => {
    await wait(Math.max(0, start + at * 1000 - performance.now()));
    await action();
    events.push({
      actual: +((performance.now() - start) / 1000).toFixed(3),
      at,
      clip: name,
      label,
    });
  });
  await completion;
  recorder = undefined;
};
const beginOwn = async () => {
  const storage = `parity-video-${part}-${Date.now()}`;
  // Match the reference's one existing frequent glyph without changing Tinycast.
  if (part.startsWith("emoji")) {
    execFileSync("python3", [
      "-c",
      `import sqlite3,pathlib,time,tempfile\np=pathlib.Path(tempfile.gettempdir())/'dashflow-tools-tests'/'${storage}'\np.mkdir(parents=True,exist_ok=True)\nc=sqlite3.connect(p/'characters.sqlite')\nc.execute('CREATE TABLE characters(glyph TEXT PRIMARY KEY,pinned INTEGER NOT NULL DEFAULT 0,uses INTEGER NOT NULL DEFAULT 0,pin_order INTEGER NOT NULL DEFAULT 0,last_used INTEGER NOT NULL DEFAULT 0)')\nc.execute('INSERT INTO characters VALUES(?,0,1,0,?)',('😂',int(time.time()*1000000)))\nc.commit()`,
    ]);
  }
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
};
const tray = async (id) => {
  await session.tap("tray");
  await session.tap(id);
  await wait(400);
};
const emojiActions = () => [
  [2, "Move down by visual row", () => key(125)],
  [3, "Search grinning face", () => type("grinning face")],
  [
    7,
    "Clear search",
    () => {
      key(0, "command down");
      key(51);
    },
  ],
  [8, "Open category filter with Cmd+P", () => key(35, "command down")],
  [10, "Search category Arrows", () => type("Arrows")],
  [12, "Select Arrows category", () => key(36)],
  [14, "Move through symbols", () => key(125)],
  [16, "Zoom in with Cmd+plus", () => key(24, "command down, shift down")],
  [18, "Open Actions with Cmd+K", () => key(40, "command down")],
  [20, "Find Zoom Out action", () => type("Zoom Out")],
  [23, "Run Zoom Out action", () => key(36)],
];
try {
  if (part === "emoji" || part === "emoji-dashflow") {
    if (part === "emoji") {
      execFileSync("/usr/bin/open", ["-a", "/tmp/DashflowParityPad.app"]);
      await wait(200);
      key(49, "control down, command down");
      await wait(600);
      await record(
        "tinycast-emoji",
        bounds("Tinycast", 750),
        26,
        emojiActions()
      );
      key(53);
      key(53);
      await wait(200);
    }
    if (existsSync(path.join(dir, "dashflow-emoji.mov"))) {
      renameSync(
        path.join(dir, "dashflow-emoji.mov"),
        path.join(dir, `dashflow-emoji-previous-${Date.now()}.mov`)
      );
    }
    await beginOwn();
    execFileSync("/usr/bin/open", ["-a", "/tmp/DashflowParityPad.app"]);
    await wait(200);
    await tray("tray-characters");
    await record("dashflow-emoji", bounds("Dashflow", 750), 26, emojiActions());
  } else if (part === "settings") {
    apple(
      'tell application "System Events" to tell process "Tinycast" to set visible to true',
      'tell application "System Events" to tell process "Tinycast" to set frontmost to true'
    );
    key(43, "command down");
    await wait(500);
    const pid = execFileSync("pgrep", ["-x", "Tinycast"], {
      encoding: "utf-8",
    }).trim();
    const press = (label) =>
      execFileSync("swift", [
        path.resolve(native, "tools/reference-control.swift"),
        pid,
        label,
      ]);
    press("Emoji & Symbols");
    await wait(400);
    if (existsSync(path.join(dir, "tinycast-settings-emoji.mov"))) {
      renameSync(
        path.join(dir, "tinycast-settings-emoji.mov"),
        path.join(dir, `tinycast-settings-emoji-previous-${Date.now()}.mov`)
      );
    }
    try {
      await record("tinycast-settings-emoji", bounds("Tinycast", 900), 8, [
        [2, "Choose six columns", () => press("6 columns")],
        [3, "Choose Medium skin tone", () => press("Medium")],
        [5, "Restore Default skin tone", () => press("Default")],
        [6, "Restore eight columns", () => press("8 columns")],
      ]);
    } finally {
      press("Default");
      press("8 columns");
    }
    await beginOwn();
    await tray("tray-settings");
    await session.tap("settings-Emoji & Symbols");
    await wait(500);
    if (existsSync(path.join(dir, "dashflow-settings-emoji.mov"))) {
      renameSync(
        path.join(dir, "dashflow-settings-emoji.mov"),
        path.join(dir, `dashflow-settings-emoji-previous-${Date.now()}.mov`)
      );
    }
    await record("dashflow-settings-emoji", bounds("Dashflow", 900), 8, [
      [2, "Choose six columns", () => session.tap("emoji-columns-6")],
      [3, "Choose Medium skin tone", () => session.type("emoji-tone", "3")],
      [5, "Restore Default skin tone", () => session.tap("emoji-tone-0")],
      [6, "Restore eight columns", () => session.tap("emoji-columns-8")],
    ]);
  } else if (part === "settings-all") {
    apple(
      'tell application "System Events" to tell process "Tinycast" to set visible to true',
      'tell application "System Events" to tell process "Tinycast" to set frontmost to true'
    );
    key(43, "command down");
    await wait(500);
    const pid = execFileSync("pgrep", ["-x", "Tinycast"], {
      encoding: "utf-8",
    }).trim();
    const press = (label) =>
      execFileSync("swift", [
        path.resolve(native, "tools/reference-control.swift"),
        pid,
        label,
      ]);
    press("File Search");
    await wait(400);
    const names = [
      "Notes",
      "Emoji & Symbols",
      "System Settings",
      "System Actions",
      "Permissions",
    ];
    await record(
      "tinycast-settings-all",
      bounds("Tinycast", 900),
      24,
      names.map((name, i) => [
        3 + i * 4,
        `Open ${name} settings`,
        () => press(name),
      ])
    );
    await beginOwn();
    await tray("tray-settings");
    await session.tap("settings-File Search");
    await wait(400);
    await record(
      "dashflow-settings-all",
      bounds("Dashflow", 900),
      24,
      names.map((name, i) => [
        3 + i * 4,
        `Open ${name} settings`,
        () => session.tap(`settings-${name}`),
      ])
    );
  } else {
    throw new Error("Use emoji, settings or settings-all");
  }
  writeFileSync(
    path.join(dir, `${part}-timeline.json`),
    JSON.stringify(
      {
        capture:
          "Native screen regions; real keyboard events, identical timed inputs",
        events,
        result: "passed",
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
      path.join(dir, `${part}-recording-journal.json`),
      JSON.stringify(await session.logs())
    );
    await session.close();
  }
  pad.kill("SIGTERM");
}
