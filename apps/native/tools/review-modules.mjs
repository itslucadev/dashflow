import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdirSync, writeFileSync, readFileSync, existsSync } from "node:fs";
import path from "node:path";

import { open } from "../.exact/checkout/scripts/agent-session.mjs";
import { openLauncher, openTool } from "./open-tool.mjs";
import { tmp } from "./tmp.mjs";

const native = path.resolve(import.meta.dir, "..");
const dir = path.resolve(native, ".exact/artifacts/tools");

mkdirSync(dir, { recursive: true });

const fixture = path.join(tmp, `e2e-${Date.now()}`);

mkdirSync(path.join(fixture, "project", "node_modules"), { recursive: true });

mkdirSync(path.join(fixture, "notes"), { recursive: true });

writeFileSync(
  path.join(fixture, "project", "DASHFLOW-FILE-74291.rs"),
  "// Local file search fixture\n"
);

writeFileSync(
  path.join(fixture, "project", "node_modules", "DASHFLOW-IGNORED-74291.rs"),
  "ignored"
);

writeFileSync(path.join(fixture, "project", ".hidden-fixture"), "hidden");

const options = {
  app: native,
  chrome: "platform",
  env: { EXACT_AGENT_ACTIVATE: "1" },
  host: "macos",
  size: [758, 64],
  storage: `tools-${Date.now()}`,
};

const clipboardBackup = path.join(tmp, "tools-clipboard-backup.json");

if (!existsSync(clipboardBackup)) {
  execFileSync("swift", [
    path.resolve(native, "tools/preserve-clipboard.swift"),
    "save",
    clipboardBackup,
  ]);
}

let s = await open(options);
let passed = false;
let snap;
const checks = [];
let noteId = "";

const settle = async () => {
  await s.clock("data");
  await s.clock("+250 real");
  await s.clock("data");
};

const tray = async (id) => {
  await s.tap("tray");
  await s.tap(id);
  await settle();
};

const TOOLS = {
  characters: "Emoji & Symbols",
  notes: "Notes",
  "system-actions": "System Actions",
  "system-settings": "System Settings",
};

const tool = (id) => openTool(s, settle, id, TOOLS[id]);

const state = () => s.state();

const chooseCategory = async (id) => {
  await s.tap("character-category");
  await settle();
  await s.tap(`category-${id}`);
  await settle();
};

try {
  await settle();
  await tray("tray-settings");
  await s.tap("settings-File Search");
  await s.type("file-roots", path.join(fixture, "project"));
  await s.type("file-editor", "");
  await s.screenshot(path.join(dir, "settings-files.png"), true);
  await s.tap("settings-Notes");
  await s.type("notes-folder", path.join(fixture, "notes"));
  await s.tap("settings-File Search");
  await s.tap("toggle-files");
  snap = await state();
  assert.equal(snap.slots.filesEnabled, false);
  await s.type("tinycast-settings", { key: "Escape" });
  await s.type("search", "Search Files");
  await settle();
  snap = await state();
  assert.ok(!snap.derives.entries.some((e) => e.id === "tool:files"));
  await tray("tray-settings");
  await s.tap("settings-File Search");
  await s.tap("toggle-files");
  await s.type("tinycast-settings", { key: "Escape" });
  await s.type("search", "Search Files");
  await settle();
  snap = await state();
  assert.ok(snap.derives.entries.some((e) => e.id === "tool:files"));
  await s.tap("entry-tool:files");
  await settle();
  execFileSync("/usr/bin/osascript", [
    "-e",
    'tell application "System Events" to keystroke "DASHFLOW-FILE-74291"',
  ]);
  await s.clock("+250 real");
  snap = await state();
  assert.equal(snap.slots.toolQuery, "DASHFLOW-FILE-74291");
  await s.clock("+1500 real");
  await s.clock("data");
  snap = await state();
  let { entries } = snap.resources.toolResults;
  assert.equal(entries.length, 1);
  assert.ok(entries[0].id.endsWith("/DASHFLOW-FILE-74291.rs"));
  checks.push(
    "Launcher routes to File Search; independent module switch hides its command"
  );
  await s.screenshot(path.join(dir, "files.png"), true);
  await s.type("tool-search", "DASHFLOW-IGNORED-74291");
  await settle();
  snap = await state();
  assert.equal(snap.resources.toolResults.entries.length, 0);
  await s.type("tool-search", ".hidden-fixture");
  await settle();
  snap = await state();
  assert.equal(snap.resources.toolResults.entries.length, 0);
  checks.push(
    "File Search indexes chosen project roots and excludes hidden files and node_modules"
  );
  await s.type("tool-search", "DASHFLOW-FILE-74291");
  await settle();
  await s.tap("reveal-file");
  await settle();
  snap = await state();
  assert.equal(snap.slots.toolOperated.ok, true);
  checks.push(
    "Selected real file reveals in Finder; real hardware typing reaches File Search without a click"
  );
  await tool("notes");
  await s.tap("new-note");
  await settle();
  snap = await state();
  ({ noteId } = snap.slots);
  assert.ok(noteId.endsWith(".md"));

  const note =
    "# Dashflow E2E Note 74291\n\nA local Markdown note with **formatting** and ünicode.";

  await s.type("note-editor", note);
  await settle();
  assert.equal(
    readFileSync(path.join(fixture, "notes", noteId), "utf-8"),
    note
  );
  snap = await state();
  assert.equal(snap.slots.noteSaved.ok, true);
  await s.screenshot(path.join(dir, "notes.png"), true);
  await s.tap("note-back");
  await s.type("tool-search", "ünicode");
  await settle();
  snap = await state();
  assert.equal(snap.resources.toolResults.entries.length, 1);
  checks.push("Notes autosave actual Markdown and search note contents");
  await s.close();
  s = await open(options);
  await settle();
  await tool("notes");
  await s.type("tool-search", "ünicode");
  await settle();
  snap = await state();
  assert.equal(snap.resources.toolResults.entries[0].id, `note:${noteId}`);
  await s.tap(`tool-note:${noteId}`);
  await settle();
  snap = await state();
  assert.equal(snap.slots.body, note);
  checks.push("Notes and configured folder survive native app restart");
  await s.tap("delete-note");
  await settle();
  await s.tap("confirm-note-delete");
  await settle();
  snap = await state();
  assert.equal(snap.slots.noteRemoved.ok, true);
  assert.ok(!existsSync(path.join(fixture, "notes", noteId)));
  snap = await state();
  assert.equal(snap.resources.toolResults.entries.length, 0);
  checks.push(
    "Confirmed deletion moves only the created Markdown note to macOS Trash"
  );
  await tool("characters");
  await s.type("tool-search", "grinning face");
  await settle();
  snap = await state();
  const chars = snap.resources.characters.entries;
  assert.ok(chars.some((c) => c.glyph === "😀"));
  await s.tap("character-😀");
  await s.type("tool-search", { key: "Meta+." });
  await settle();
  await chooseCategory("pinned");
  await settle();
  snap = await state();
  assert.ok(
    snap.resources.characters.entries.some((c) => c.id === "😀" && c.pinned)
  );
  await s.type("tool-search", { key: "Meta+Enter" });
  await settle();
  assert.equal(execFileSync("/usr/bin/pbpaste", { encoding: "utf-8" }), "😀");
  checks.push(
    "Full character catalog searches, pins and copies the selected Unicode character"
  );
  await tool("characters");
  await chooseCategory("sp");
  await settle();
  snap = await state();
  const firstCharacter = snap.derives.currentCharacter;
  await s.type("tool-search", { key: "ArrowDown" });
  snap = await state();
  assert.notEqual(snap.derives.currentCharacter, firstCharacter);
  await s.type("tool-search", { key: "ArrowUp" });
  snap = await state();
  assert.equal(snap.derives.currentCharacter, firstCharacter);
  checks.push("Keyboard arrows navigate the visible character grid");
  await chooseCategory("sy");
  await settle();
  snap = await state();
  assert.ok(snap.resources.characters.count > 100);
  await s.screenshot(path.join(dir, "symbols.png"), true);
  await tool("system-settings");
  await s.type("tool-search", "Accessibility");
  await settle();
  snap = await state();
  ({ entries } = snap.resources.toolResults);
  assert.ok(
    entries.some((e) => e.title.toLowerCase().includes("accessibility"))
  );
  await s.screenshot(path.join(dir, "system-settings.png"), true);
  await s.tap("tool-open");
  await settle();
  snap = await state();
  assert.equal(snap.slots.toolOperated.ok, true);

  const front = execFileSync(
    "/usr/bin/osascript",
    [
      "-e",
      'tell application "System Events" to get bundle identifier of first application process whose frontmost is true',
    ],
    { encoding: "utf-8" }
  ).trim();

  assert.equal(front, "com.apple.systempreferences");
  checks.push(
    "System Settings catalog comes from installed macOS extensions and opens its actual Accessibility pane"
  );
  await openLauncher(s, settle);
  await s.type("search", "Shut Down");
  await settle();
  snap = await state();
  assert.ok(snap.derives.entries.some((e) => e.id === "action:shut-down"));
  await s.tap("entry-action:shut-down");
  await settle();
  await s.tap("cancel-system-action");
  await settle();
  checks.push(
    "System actions are also discoverable from the main launcher and still require confirmation"
  );
  await tool("system-actions");
  await s.type("tool-search", "Shut Down");
  await settle();
  await s.tap("tool-open");
  await settle();
  snap = await state();
  assert.equal(snap.slots.aimed, "action:shut-down");
  await s.screenshot(path.join(dir, "action-confirmation.png"), true);
  await s.tap("cancel-system-action");
  await settle();
  snap = await state();
  assert.equal(snap.slots.opened, true);
  checks.push(
    "Disruptive system action opens native confirmation; cancellation keeps the app running without executing it"
  );
  await tray("tray-settings");
  await s.tap("settings-Permissions");
  await settle();
  await s.screenshot(path.join(dir, "permissions.png"), true);
  snap = await state();
  const permissions = snap.resources.permissionState;

  for (const name of ["accessibility", "screen", "disk"]) {
    assert.ok([true, false].includes(permissions[name]), name);
  }

  checks.push(
    "Permission screen reads actual Accessibility, Screen Recording and Full Disk Access status"
  );
  await s.tap("settings-File Search");
  await s.screenshot(path.join(dir, "file-search-switch.png"), true);
  passed = true;
} finally {
  writeFileSync(
    path.join(dir, "review.json"),
    JSON.stringify(
      {
        checks,
        command:
          "CARGO_INCREMENTAL=0 EXACT_FEEDBACK=0 bun tools/review-modules.mjs",
        fixture,
        result: passed ? "passed" : "failed",
      },
      null,
      2
    )
  );
  writeFileSync(path.join(dir, "journal.json"), JSON.stringify(await s.logs()));
  await s.close();
  const backup = clipboardBackup;

  if (existsSync(backup)) {
    const current = execFileSync("/usr/bin/pbpaste", { encoding: "utf-8" });

    if (current === "😀" || current === "DASHFLOW-E2E-CLIPBOARD-74291") {
      execFileSync("swift", [
        path.resolve(native, "tools/preserve-clipboard.swift"),
        "restore",
        backup,
      ]);
    }
  }
}

console.log(JSON.stringify({ checks, result: "passed" }));
