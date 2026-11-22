import assert from "node:assert/strict";
import { spawn, execFileSync } from "node:child_process";
import {
  mkdirSync,
  writeFileSync,
  readFileSync,
  existsSync,
  unlinkSync,
} from "node:fs";
import path from "node:path";
import { setTimeout as wait } from "node:timers/promises";

import { open } from "../../../../exact/scripts/agent-session.mjs";

const native = path.resolve(import.meta.dir, "..");
const dir = path.resolve(native, "../../captures/parity/2026-11-14-emoji");
mkdirSync(dir, { recursive: true });
const bundle = "/tmp/DashflowParityPad.app/Contents";
mkdirSync(path.join(bundle, "MacOS"), { recursive: true });
writeFileSync(
  path.join(bundle, "Info.plist"),
  `<?xml version="1.0"?><plist version="1.0"><dict><key>CFBundleIdentifier</key><string>app.lucabecker.dashflow.parity-pad</string><key>CFBundleName</key><string>ParityPad</string><key>CFBundleExecutable</key><string>ParityPad</string><key>CFBundlePackageType</key><string>APPL</string><key>NSHighResolutionCapable</key><true/></dict></plist>`
);
execFileSync("swiftc", [
  path.resolve(native, "tools/parity-pad.swift"),
  "-o",
  path.join(bundle, "MacOS/ParityPad"),
]);
const backup = "/tmp/dashflow-emoji-clipboard.json";
const output = "/tmp/dashflow-parity-pad.txt";
execFileSync("swift", [
  path.resolve(native, "tools/preserve-clipboard.swift"),
  "save",
  backup,
]);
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
  [output],
  { stdio: "ignore" }
);
await wait(400);
const options = {
  app: native,
  bind: ["global-shortcuts"],
  chrome: "platform",
  env: { EXACT_AGENT_ACTIVATE: "1" },
  host: "macos",
  size: [758, 64],
  storage: `emoji-parity-${Date.now()}`,
};
let s = await open(options);
let passed = false;
let snap;
let lay;
const checks = [];
const state = () => s.state();
const settle = async () => {
  await s.clock("data");
  await s.clock("+180 real");
  await s.clock("data");
};
const tray = async (id) => {
  await s.tap("tray");
  await s.tap(id);
  await settle();
};
const category = async (id) => {
  await s.tap("character-category");
  await settle();
  await s.tap(`category-${id}`);
  await settle();
};
try {
  await settle();
  await tray("tray-characters");
  const initial = await state();
  writeFileSync(
    path.join(dir, "initial-state.json"),
    JSON.stringify({
      category: initial.slots.category,
      count: initial.resources.characters.count,
      mode: initial.slots.mode,
      query: initial.slots.toolQuery,
    })
  );
  const c = initial.resources.characters;
  assert.equal(c.count, 2136);
  assert.equal(c.rows[0].title, "Smileys & People");
  assert.equal(c.rows[0].count, 559);
  snap = await state();
  assert.equal(snap.derives.activeColumns, 8);
  lay = await s.layout("character-😀");
  const first = lay.node.absolute;
  lay = await s.layout("character-😃");
  const second = lay.node.absolute;
  assert.ok(Math.abs(first.y - 76) < 0.1);
  assert.ok(Math.abs(first.w - 82.75) < 0.1);
  assert.ok(Math.abs(first.h - 82.75) < 0.1);
  assert.ok(Math.abs(second.x - first.x - first.w - 8) < 0.1);
  checks.push(
    "Eight 82.75pt square cells, 8pt gaps, real section title and 559-item count match Tinycast"
  );
  await s.screenshot(path.join(dir, "dashflow-after.png"), true);
  const wid = execFileSync(
    "swift",
    [
      "-e",
      'import CoreGraphics;for r in CGWindowListCopyWindowInfo(.optionOnScreenOnly,kCGNullWindowID) as! [[String:Any]] where r[kCGWindowOwnerName as String] as? String == "Dashflow" {let b=r[kCGWindowBounds as String] as! [String:Any];if (b["Width"] as? Double ?? 0)>700 {print(r[kCGWindowNumber as String]!);break}}',
    ],
    { encoding: "utf-8" }
  ).trim();
  execFileSync("screencapture", [
    "-x",
    "-o",
    `-l${wid}`,
    path.join(dir, "dashflow-native.png"),
  ]);
  await s.type("tool-search", { key: "ArrowDown" });
  snap = await state();
  assert.equal(snap.derives.currentCharacter, "🙂");
  await s.type("tool-search", { key: "ArrowUp" });
  snap = await state();
  assert.equal(snap.derives.currentCharacter, "😀");
  await settle();
  writeFileSync(
    path.join(dir, "scroll-debug.json"),
    JSON.stringify(
      await s.tap("emoji-grid", { into: { block: "center", key: "sp-row-69" } })
    )
  );
  await settle();
  await s.screenshot(path.join(dir, "scroll-debug.png"), true);
  await s.tap("character-🫆");
  await s.type("tool-search", { key: "ArrowDown" });
  snap = await state();
  assert.equal(snap.derives.currentCharacter, "🦮");
  await s.type("tool-search", { key: "ArrowUp" });
  snap = await state();
  assert.equal(snap.derives.currentCharacter, "🫆");
  checks.push(
    "Vertical arrows preserve the column across the final partial Smileys row and the Animals section"
  );
  await s.type("tool-search", { key: "Meta+p" });
  await settle();
  lay = await s.layout("emoji-menu");
  const menuBounds = lay.node.absolute;
  assert.equal(menuBounds.w, 220);
  assert.equal(menuBounds.h, 236);
  await s.type("emoji-menu-search", "Arrows");
  await s.type("emoji-menu-search", { key: "Enter" });
  await settle();
  snap = await state();
  assert.equal(snap.slots.category, "xa");
  snap = await state();
  assert.equal(snap.resources.characters.rows[0].title, "Arrows");
  await s.screenshot(path.join(dir, "dashflow-arrows.png"), true);
  checks.push(
    "Searchable category menu opens with Cmd+P and filters the actual grid"
  );
  await category("all");
  await s.type("tool-search", "grinning face");
  await settle();
  snap = await state();
  assert.equal(snap.resources.characters.entries[0].id, "😀");
  await s.type("tool-search", { key: "Meta+." });
  await settle();
  await category("pinned");
  snap = await state();
  assert.ok(
    snap.resources.characters.entries.some((ch) => ch.id === "😀" && ch.pinned)
  );
  await category("all");
  await s.type("tool-search", "grinning face");
  await settle();
  await s.type("tool-search", { key: "Meta+Enter" });
  await settle();
  assert.equal(execFileSync("/usr/bin/pbpaste", { encoding: "utf-8" }), "😀");
  snap = await state();
  assert.equal(snap.slots.opened, false);
  checks.push(
    "Cmd+. pins; Cmd+Enter copies the selected glyph and closes the picker as Tinycast does"
  );
  await tray("tray-characters");
  await category("pinned");
  snap = await state();
  assert.equal(snap.resources.characters.entries[0].id, "😀");
  await category("all");
  await s.type("tool-search", "waving hand");
  await settle();
  await s.tap("emoji-app-menu");
  await s.tap("emoji-settings");
  await settle();
  await s.tap("emoji-columns-6");
  await s.type("emoji-tone", "3");
  await s.type("emoji-alias", "faces");
  await s.screenshot(path.join(dir, "dashflow-emoji-settings.png"), true);
  await s.type("tinycast-settings", { key: "Escape" });
  await settle();
  snap = await state();
  assert.equal(snap.derives.activeColumns, 6);
  await s.tap("tool-back");
  await s.type("search", "faces");
  await settle();
  snap = await state();
  assert.ok(snap.derives.entries.some((e) => e.id === "tool:characters"));
  await s.tap("entry-tool:characters");
  await settle();
  checks.push(
    "The command alias in Tinycast-style settings opens the real emoji picker"
  );
  await s.type("tool-search", "waving hand");
  await settle();
  snap = await state();
  assert.equal(snap.resources.characters.entries[0].glyph, "👋🏽");
  checks.push(
    "Shared settings apply six columns and Medium skin tone to the live picker"
  );
  await s.type("tool-search", { key: "Meta+-" });
  await settle();
  snap = await state();
  assert.equal(snap.derives.activeColumns, 7);
  await s.type("tool-search", { key: "Meta+0" });
  await settle();
  snap = await state();
  assert.equal(snap.derives.activeColumns, 6);
  checks.push(
    "Cmd+minus changes the session density; Cmd+0 restores the saved column count"
  );
  execFileSync("/usr/bin/open", ["-a", "/tmp/DashflowParityPad.app"]);
  await wait(200);
  await tray("tray-characters");
  await s.type("tool-search", "waving hand");
  await settle();
  snap = await state();
  assert.equal(snap.slots.pasteTargetName, "ParityPad");
  assert.equal(readFileSync(output, "utf-8"), "");
  await s.type("tool-search", { key: "Alt+Enter" });
  await settle();
  await wait(200);
  snap = await state();
  writeFileSync(
    path.join(dir, "paste-debug.json"),
    JSON.stringify({
      clipboard: execFileSync("/usr/bin/pbpaste", { encoding: "utf-8" }),
      reply: snap.slots.characterPasted,
      target: snap.slots.pasteTargetName,
    })
  );
  assert.equal(readFileSync(output, "utf-8"), "👋🏽");
  snap = await state();
  assert.equal(snap.slots.opened, true);
  checks.push(
    "Option+Enter delivers exactly one toned Unicode glyph to a real external NSTextView while keeping the picker open"
  );
  await s.type("tool-search", { key: "Alt+Enter" });
  await settle();
  await wait(150);
  assert.equal(readFileSync(output, "utf-8"), "👋🏽👋🏽");
  await s.tap("character-👋", { dblclick: true });
  await settle();
  await wait(150);
  assert.equal(readFileSync(output, "utf-8"), "👋🏽👋🏽👋🏽");
  snap = await state();
  assert.equal(snap.slots.opened, false);
  checks.push(
    "Repeated Option+Enter and double-click each paste once; double-click closes the picker"
  );
  await s.close();
  s = await open(options);
  await settle();
  await tray("tray-characters");
  await category("pinned");
  snap = await state();
  assert.equal(snap.resources.characters.entries[0].id, "😀");
  snap = await state();
  assert.equal(snap.slots.emojiColumns, 6);
  snap = await state();
  assert.equal(snap.slots.tone, 3);
  checks.push(
    "Pins, skin tone and saved grid density survive a native app restart"
  );
  passed = true;
} finally {
  writeFileSync(
    path.join(dir, "e2e.json"),
    JSON.stringify(
      {
        checks,
        command:
          "CARGO_INCREMENTAL=0 EXACT_FEEDBACK=0 bun tools/review-emoji.mjs",
        result: passed ? "passed" : "failed",
      },
      null,
      2
    )
  );
  writeFileSync(path.join(dir, "journal.json"), JSON.stringify(await s.logs()));
  await s.close();
  pad.kill("SIGTERM");
  const current = execFileSync("/usr/bin/pbpaste", { encoding: "utf-8" });
  if (["😀", "👋🏽"].includes(current)) {
    execFileSync("swift", [
      path.resolve(native, "tools/preserve-clipboard.swift"),
      "restore",
      backup,
    ]);
  } else if (existsSync(backup)) {
    unlinkSync(backup);
  }
}
console.log(JSON.stringify({ checks, result: "passed" }));
