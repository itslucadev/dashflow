// Checks Keep Awake against macOS itself: the menu bar panel, and what `pmset` and the process list then say.
// The Mac needs no lid; one is pretended to macOS's real switch (DASHFLOW_TEST_LID). It builds nothing and leaves
// the installed Dashflow alone. With --record it first works the panel with the real pointer for about half a
// minute and films it; that needs an unlocked screen. From apps/native:
//   DASHFLOW_TEST_OVERRIDES=1 bun exact.mjs mac && bun tools/review-awake.mjs [--record]
// Results, and with --record a video, are in captures/parity/2026-12-29-keep-awake. Exit 1 when a check fails.
import { execFileSync, spawn } from "node:child_process";
import { once } from "node:events";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import { setTimeout as wait } from "node:timers/promises";

import { open } from "../.exact/checkout/scripts/agent-session.mjs";

const native = path.resolve(import.meta.dir, "..");
const dir = path.resolve(native, "../../captures/parity/2026-12-29-keep-awake");
const scratch = mkdtempSync(path.join(os.tmpdir(), "dashflow-awake-"));
const lid = path.join(scratch, "lid.json");
const clock = path.join(scratch, "clock");
const pointer = path.join(scratch, "status-menu");
const checks = [];

let app;

const started = performance.now();

mkdirSync(dir, { recursive: true });

const run = (file, args) => execFileSync(file, args, { encoding: "utf-8" });

const check = (what, ok, seen) => {
  const at = +((performance.now() - started) / 1000).toFixed(1);

  checks.push({ at, ok, seen, what });
  console.log(`${ok ? "ok  " : "FAIL"} ${what}${ok ? "" : `: ${seen}`}`);
};

const launch = async () => {
  const session = await open({
    app: native,
    chrome: "platform",
    env: {
      DASHFLOW_TEST_BROWSER: path.join(scratch, "browser"),
      DASHFLOW_TEST_CLOCK: clock,
      DASHFLOW_TEST_LID: lid,
    },
    host: "macos",
    size: [758, 64],
    storage: `awake-${Date.now()}`,
    timing: "platform",
  });

  await wait(700);

  // This checkout's Dashflow that is no guard.
  const own = run("ps", ["-axo", "pid=,ppid=,command="])
    .split("\n")
    .filter((line) => line.includes(`${native}/target/`))
    .map((line) => line.trim().split(/\s+/u).map(Number));

  const [pid] = own.find(([, parent]) => !own.some(([p]) => p === parent));

  return { pid, session };
};

/** Ends a session whose app may be gone already. */
const closed = async (session) => {
  await Promise.allSettled([session?.close()]);
};

const settle = async () => {
  await app.session.clock("data");
  await app.session.clock("+400 real");
  await app.session.clock("data");
};

/** Taps one control of the panel, opening it first. */
const tap = async (id) => {
  const { slots } = await app.session.state();

  if (!(slots.opened && slots.mode === "menu")) {
    await app.session.tap("tray");
    await settle();
  }

  await app.session.tap(id);
  await settle();
};

const point = (pid, ...steps) => run(pointer, [`${pid}`, ...steps]);

/** What macOS holds for the process, as `pmset` lists it. */
const assertions = (pid) => {
  const lines = run("pmset", ["-g", "assertions"]).split("\n");

  return lines.flatMap((line, i) =>
    line.includes(`pid ${pid}(`)
      ? [
          {
            kind: /Prevent\w+/u.exec(line)[0],
            left: Number(
              /fire in (?<seconds>\d+)/u.exec(lines[i + 1])?.groups.seconds ?? 0
            ),
          },
        ]
      : []
  );
};

/** The guards that hold the lid's switch: children of `pid`, or orphans of this checkout. */
const guards = (pid) =>
  run("ps", ["-axo", "pid=,ppid=,command="])
    .split("\n")
    .filter((line) => line.includes(`${native}/target/`))
    .map((line) => line.trim().split(/\s+/u).map(Number))
    .filter(([own]) => own !== pid);

const released = async (what, pid) => {
  const from = performance.now();

  while (
    (assertions(pid).length > 0 || guards(pid).length > 0) &&
    performance.now() - from < 8000
  ) {
    // oxlint-disable-next-line no-await-in-loop -- polls until macOS has let go
    await wait(50);
  }

  const left = { assertions: assertions(pid), guards: guards(pid) };

  check(
    `${what}: no power assertion and no guard is left`,
    left.assertions.length === 0 && left.guards.length === 0,
    JSON.stringify({ ...left, ms: Math.round(performance.now() - from) })
  );
};

const eachInTurn = async ([first, ...rest], act) => {
  if (first) {
    await act(first);
    await eachInTurn(rest, act);
  }
};

const DURATIONS = [
  ["1 Hour", 60],
  ["15 Minutes", 15],
  ["30 Minutes", 30],
  ["2 Hours", 120],
  ["4 Hours", 240],
  ["8 Hours", 480],
  ["12 Hours", 720],
  ["Indefinitely", 0],
];

const HOLDS = ["PreventUserIdleDisplaySleep", "PreventUserIdleSystemSleep"];

let recorder;

try {
  writeFileSync(lid, JSON.stringify({ battery: 80 }));
  app = await launch();

  const { pid } = app;

  if (process.argv.includes("--record")) {
    run("swiftc", [
      path.join(native, "tools/status-menu.swift"),
      "-o",
      pointer,
    ]);

    const [x, y, width, height] = /frame (?<box>.*)/u
      .exec(point(pid, "open", "wait", "0.6", "list", "open"))
      .groups.box.split(" ")
      .map(Number);

    // screencapture does not write over an earlier video.
    rmSync(path.join(dir, "keep-awake.mov"), { force: true });
    recorder = spawn(
      "/usr/sbin/screencapture",
      [
        "-x",
        "-v",
        "-C",
        `-R${x - 40},0,${width + 80},${y + height + 40}`,
        path.join(dir, "keep-awake.mov"),
      ],
      { stdio: ["pipe", "ignore", "ignore"] }
    );
    await wait(1500);
    point(pid, "open", "wait", "1", "click", "Keep Awake", "wait", "1");
    check("The pointer switches it on", assertions(pid).length === 2, "");
    point(pid, "click", "15 Minutes", "wait", "0.8", "drag", "0.2", "0.61");
    point(pid, "wait", "0.8", "drag", "0.61", "0.95", "wait", "1");
    check(
      "The pointer's last duration has no end",
      assertions(pid).length === 2 &&
        assertions(pid).every((a) => a.left === 0),
      JSON.stringify(assertions(pid))
    );
    point(pid, "click", "Stay Awake with Lid Closed", "wait", "1");
    point(pid, "open", "wait", "0.8", "open", "wait", "0.8");
    point(pid, "click", "Stay Awake with Lid Closed", "wait", "0.6");
    point(pid, "drag", "0.95", "0.05", "wait", "1", "click", "Settings");
    await wait(1500);
    recorder.kill("SIGINT");
    await once(recorder, "exit");
    recorder = undefined;
    check("The slider's Off ends it", assertions(pid).length === 0, "");
  }

  check("Off, Dashflow holds nothing", assertions(pid).length === 0, "");

  await tap("tray-awake-60");
  await tap("tray-awake-off");
  await tap("tray-awake");
  check(
    "Switched on, it keeps the Mac and its display awake for an hour",
    JSON.stringify(
      assertions(pid)
        .map((a) => a.kind)
        .toSorted()
    ) === JSON.stringify(HOLDS) &&
      assertions(pid).every((a) => a.left > 3580 && a.left <= 3600),
    JSON.stringify(assertions(pid))
  );

  await eachInTurn(DURATIONS, async ([title, minutes]) => {
    if (minutes !== 60) {
      await tap(`tray-awake-${minutes}`);
    }

    const held = assertions(pid);
    const seconds = minutes * 60;

    check(
      minutes === 0
        ? "Indefinitely: no end"
        : `${title}: macOS ends it by itself after that`,
      held.length === 2 &&
        held.every((a) => a.left <= seconds && a.left >= seconds - 20),
      JSON.stringify(held)
    );
  });

  await tap("tray-awake-lid");
  check(
    "With the lid setting, one guard runs",
    guards(pid).length === 1 && guards(pid)[0][1] === pid,
    JSON.stringify(guards(pid))
  );

  await tap("tray-awake");
  await released("Switched off", pid);

  await tap("tray-awake-15");
  writeFileSync(clock, `${15 * 60_000}`);
  await released("Its time is up", pid);
  rmSync(clock);

  const arm = async () => {
    await tap("tray-awake");

    if (guards(app.pid).length === 0) {
      await tap("tray-awake-lid");
    }

    return assertions(app.pid).length === 2 && guards(app.pid).length === 1;
  };

  check("On again with the lid setting", await arm(), "");
  process.kill(guards(pid)[0][0], "SIGKILL");
  await wait(6000);
  check(
    "A guard that was killed is replaced",
    guards(pid).length === 1,
    JSON.stringify(guards(pid))
  );
  await app.session.tap("tray-quit").catch(() => null);
  await released("Dashflow quit", pid);
  await closed(app.session);

  app = await launch();
  check("Started again and on", await arm(), "");
  process.kill(app.pid, "SIGKILL");
  await released("Dashflow crashed (SIGKILL)", app.pid);

  // The guard alone: it answers 0 when the kernel took both the hold and the release.
  const [bundle] = run("find", [
    path.join(native, "target/clients"),
    "-path",
    "*.app/Contents/MacOS/Dashflow",
  ]).split("\n");

  const guard = spawn(bundle, [], {
    env: { ...process.env, DASHFLOW_LID_GUARD: "1" },
    stdio: ["pipe", "pipe", "ignore"],
  });

  await once(guard.stdout, "data");
  guard.kill("SIGTERM");
  await wait(300);
  check("A guard asked to terminate stays", guard.exitCode === null, "");
  guard.stdin.end();

  const [code] = await once(guard, "exit");

  check("The kernel took the hold and the release", code === 0, code);
} finally {
  recorder?.kill("SIGINT");
  await closed(app?.session);
  rmSync(scratch, { force: true, recursive: true });

  const passed = checks.length > 0 && checks.every((c) => c.ok);

  writeFileSync(
    path.join(dir, "review.json"),
    `${JSON.stringify({ checks, result: passed ? "passed" : "failed" }, null, 2)}\n`
  );
  process.exitCode = passed ? 0 : 1;
}
