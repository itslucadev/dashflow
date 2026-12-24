// Activates, replaces and removes throwaway License Keys in the real Keychain, with a relaunch after each step.
// Only through keychain-check.sh, which isolates it from the installed app. Exit 1 when a line is not as expected.
import { spawnSync } from "node:child_process";
import { setTimeout as wait } from "node:timers/promises";

const { open } = await import("../.exact/checkout/scripts/agent-session.mjs");
const id = "app.lucabecker.dashflow.keychaincheck";
const app = await Bun.file("app.json").json();

if (app.id !== id || app.app.id !== id || !process.env.DASHFLOW_DATA_DIR) {
  throw new Error("not isolated from the installed app");
}

const expect = (what, got) => {
  console.log(`${what}: ${got}`);

  if (!got) {
    process.exitCode = 1;
  }
};

/** Attributes only, so no secret is printed and macOS asks nothing. */
const stored = () =>
  spawnSync("security", ["find-generic-password", "-s", id, "-a", "license"])
    .status === 0;

const launch = async () => {
  const session = await open({
    app: process.cwd(),
    bind: ["global-shortcuts"],
    chrome: "platform",
    env: { EXACT_AGENT: "live", EXACT_STORE: "real" },
    host: "macos",
    size: [758, 64],
    storage: "keychain-check",
    timing: "platform",
  });

  await wait(1000);
  await session.tap("tray");
  await wait(300);
  await session.tap("tray-settings");
  await wait(1200);
  await session.tap("settings-License");
  await wait(600);

  return session;
};

const shows = async (session, text) =>
  JSON.stringify(await session.tree()).includes(text);

const key = (end) => `DASHFLOW-E2E00000-0000-4000-8000-0000${end}`;

expect("no item before", !stored());

let session = await launch();

expect("Free at first launch", await shows(session, "Dashflow Free"));

await session.type("license-key", key("KEYC0008"));

await session.tap("license-activate");

await wait(1500);

expect("Pro after activating", await shows(session, "****-YC0008"));

await session.close();

expect("item saved", stored());

session = await launch();

expect("Pro after a relaunch", await shows(session, "****-YC0008"));

await session.tap("license-replace");

await wait(400);

await session.type("license-key", key("KEYC0009"));

await session.tap("license-activate");

await wait(2000);

expect("replaced", await shows(session, "****-YC0009"));

await session.close();

session = await launch();

expect("replaced after a relaunch", await shows(session, "****-YC0009"));

expect("old key gone", !(await shows(session, "****-YC0008")));

await session.tap("license-remove");

await wait(800);

await session.tap("confirm-license-remove");

await wait(2000);

expect("Free after removing", await shows(session, "Dashflow Free"));

expect("item removed", !stored());

await session.close();

session = await launch();

expect("Free after a relaunch", await shows(session, "Dashflow Free"));

expect("no key after a relaunch", !(await shows(session, "****-")));

await session.close();
