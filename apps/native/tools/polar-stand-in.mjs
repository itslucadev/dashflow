#!/usr/bin/env bun
// A local stand-in for Polar's public license key endpoints, for the native E2E suite. It replays the
// answers recorded from Polar's sandbox (fixtures/polar/sandbox-answers.json, docs/POLAR.md) and sets the
// test clock: the app adds the milliseconds in the clock file to the wall clock. It also stands in for the
// browser: a test build writes the links it would open to the browser file, one per line. And it stands in for
// iCloud's settings: a test build keeps them in the iCloud file, as JSON. And it
// stands in for a MacBook's lid, battery and heat: a test build reads them from the lid file while it exists.
//
//   bun tools/polar-stand-in.mjs --port 47321 --clock <file> [--browser <file>] [--icloud <file>] [--lid <file>] [--log <file>]
//
// A scenario drives it with POST requests that carry JSON:
//   /control/reset                                   answers, call log and clock back to the start
//   /control/answer {"with", "to", "times", "hold", "benefit"}
//       what an endpoint answers from now on; until then every call succeeds, as Dashflow Pro or, for
//       validate, as the plan the License Key was activated with
//       "with": a key of ANSWERS or FAILURES below, or the name of a recorded answer
//       "to": "activate", "validate" or "deactivate"; without it, each one that has such an answer
//       "times": only the next N calls, then success again
//       "hold": true keeps the answer back until /control/release
//       "benefit": another benefit ID in a success, such as one Dashflow does not know
//   /control/release {"count"}                       sends the oldest `count` answers held back (every one without
//       it), waiting for the first one, and replies once the app has had time to read them. While an answer
//       is held, a `clock +N` that reaches a timer waits for it, up to the request's timeout: until the
//       release, wait with `clock until state` instead
//   /control/clock {"days", "hours", "minutes"}      how far the test clock runs ahead of the wall clock
//   /control/copy {"kind": "image" | "pdf", "text"}   puts an image or PDF that shows the text on the pasteboard
//   /control/expect-mac-name                         409 unless this Mac's name labels every activate call
//   /control/expect-calls {"count", "to"}            409 with the call log unless exactly that many calls came
//   /control/expect-activations {"key", "count"}     409 unless Polar counts that many Activations of the key
//   /control/keychain {"key", "locked"}              whether the store that holds this License Key refuses to save;
//       a test drive's stand-in for the Keychain, a directory of Exact's. Reset and the end unlock it
//   /control/expect-opened {"urls"}                  409 unless exactly these links were opened, in this order
//   /control/icloud {<setting>: <value>}             another Mac changes these settings in iCloud
//   /control/expect-icloud {<setting>: <value>}      409 unless iCloud holds these values
//   /control/lid {"lid", "closed", "battery", "hot"}   a Mac with a lid (false: without), open unless closed, on a
//       battery with this charge in percent (without it: plugged in), and too warm or not
// GET /control/calls returns the call log.
//
// Successes keep count as Polar does: each activation of a key gets its own Activation ID, a fourth is
// refused, and an Activation that was removed (or never made since the reset) is not found. A request that
// breaks Polar's contract, or carries a token or an API version (ADR 0003), is refused whatever is scripted.
import { execFileSync } from "node:child_process";
import { randomUUID } from "node:crypto";
import {
  appendFileSync,
  existsSync,
  globSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { createServer } from "node:http";
import { homedir } from "node:os";
import path from "node:path";
import { setTimeout as wait } from "node:timers/promises";
import { fileURLToPath } from "node:url";
import { isDeepStrictEqual, parseArgs } from "node:util";

const { values: options } = parseArgs({
  options: {
    browser: { type: "string" },
    clock: { type: "string" },
    icloud: { type: "string" },
    lid: { type: "string" },
    log: { type: "string" },
    port: { default: "47321", type: "string" },
  },
});

if (!options.clock) {
  throw new Error("--clock <file> is required");
}

const ENDPOINTS = ["activate", "validate", "deactivate"];
const ACTIVATION_LIMIT = 3;

/** The sandbox organization in docs/POLAR.md. */
const ORGANIZATION = "67705f2f-7996-4d03-bf8f-8dc7b512e50e";

/** What each endpoint requires in the body. */
const REQUIRED = {
  activate: ["key", "organization_id", "label"],
  deactivate: ["key", "organization_id", "activation_id"],
  validate: ["key", "organization_id"],
};

const PREFIX = "/v1/customer-portal/license-keys/";

const recorded = new Map(
  JSON.parse(
    readFileSync(
      new URL("../fixtures/polar/sandbox-answers.json", import.meta.url),
      "utf-8"
    )
  ).answers.map((entry) => [entry.name, entry])
);

/** The recorded answer each endpoint gives, by its name in the fixture. */
const ANSWERS = {
  // Forbidden on activate, not found on validate.
  expired: {
    activate: "activate expired key",
    validate: "validate expired key",
  },
  // Forbidden.
  "limit-reached": { activate: "activate limit reached" },
  "not-found": {
    activate: "activate unknown key",
    deactivate: "deactivate removed Activation",
    validate: "validate unknown key",
  },
  // Forbidden on activate, not found on validate.
  revoked: {
    activate: "activate revoked key",
    validate: "validate revoked key",
  },
  success: {
    activate: "activate success Pro",
    deactivate: "deactivate success",
    validate: "validate success Pro",
  },
  "success-lifetime": {
    activate: "activate success Lifetime",
    deactivate: "deactivate success",
    validate: "validate success Lifetime",
  },
};

/** What Polar's fixture cannot hold. `drop` closes the connection without an answer. */
const FAILURES = {
  // A 404 without Polar's `error` field (a wrong path or a proxy), which is no verdict on a License Key.
  "foreign-not-found": { json: { detail: "Not Found" }, status: 404 },
  malformed: { status: 200, text: '{"id": ' },
  "no-connection": { drop: true },
  // Without a body, as Polar's organization API answers it. The license endpoints never did (docs/POLAR.md).
  "rate-limited": { headers: { "retry-after": "60" }, status: 429 },
  "server-error": { status: 500, text: "Internal Server Error" },
};

/** The recorded name behind `with` for `endpoint`, or undefined. */
const recordedName = (endpoint, name) => {
  if (Object.hasOwn(ANSWERS, name)) {
    return ANSWERS[name][endpoint];
  }

  return recorded.get(name)?.request.endpoint === endpoint ? name : undefined;
};

/** The Activation IDs in use, by License Key. */
let activations = new Map();

/** The scripted success each License Key was activated with, so a check confirms the same plan. */
let plans = new Map();

const activationsOf = (key) => {
  if (!activations.has(key)) {
    activations.set(key, new Set());
  }

  return activations.get(key);
};

/** A recorded answer as if it were given to this request: its own key, organization, label and Activation. */
const replay = (name, body, benefit) => {
  const { status, body: answer } = recorded.get(name);

  if (!answer) {
    return { status };
  }

  const json = structuredClone(answer);
  const license = json.license_key ?? json;

  if (license.key) {
    license.key = body.key;
    license.display_key = `****-${`${body.key}`.slice(-6)}`;
    license.organization_id = body.organization_id;
    license.benefit_id = benefit ?? license.benefit_id;
  }

  if (json.license_key) {
    json.id = randomUUID();
    json.label = body.label;
    activationsOf(body.key).add(json.id);
  }

  if (json.activation) {
    json.activation.id = body.activation_id;
  }

  return { json, status };
};

let script = new Map();
let calls = [];

/** Sends the answers held back. */
const held = [];

/** What the count of Activations makes of a call that would succeed: a recorded refusal, or undefined. */
const refusal = (endpoint, { key, activation_id }) => {
  const used = activationsOf(key);

  if (endpoint === "activate") {
    return used.size >= ACTIVATION_LIMIT ? "activate limit reached" : undefined;
  }

  if (activation_id === undefined || used.has(activation_id)) {
    return;
  }

  return `${endpoint} removed Activation`;
};

/** Why Polar would not even look at the License Key, or undefined. */
const invalid = (endpoint, body, headers) => {
  const banned = ["authorization", "polar-version"].find((h) => headers[h]);

  if (banned) {
    return { json: { detail: `${banned} must not be sent` }, status: 400 };
  }

  const missing = REQUIRED[endpoint].filter((field) => !body[field]);

  if (missing.length > 0) {
    const detail = missing.map((field) => ({ loc: ["body", field] }));

    return { json: { detail, error: "RequestValidationError" }, status: 422 };
  }

  if (body.organization_id !== ORGANIZATION) {
    return replay(ANSWERS["not-found"][endpoint], body);
  }
};

/** The secret stores that refuse to save. Exact resets the mode of the directory, so it is made immutable. */
const locked = new Set();

const lock = (directory, on) => {
  execFileSync("chflags", [on ? "uchg" : "nouchg", directory]);

  if (on) {
    locked.add(directory);
  } else {
    locked.delete(directory);
  }
};

const unlock = () => {
  for (const directory of locked) {
    lock(directory, false);
  }
};

const release = (count = held.length) => {
  for (const send of held.splice(0, count)) {
    send();
  }
};

const reset = () => {
  release();
  unlock();
  script = new Map();
  calls = [];
  activations = new Map();
  plans = new Map();
  rmSync(options.clock, { force: true });

  for (const file of [options.browser, options.icloud, options.lid]) {
    if (file) {
      rmSync(file, { force: true });
    }
  }
};

const refuse = (error) => ({ json: { error }, status: 400 });

const inICloud = () =>
  options.icloud && existsSync(options.icloud)
    ? JSON.parse(readFileSync(options.icloud, "utf-8"))
    : {};

const CONTROLS = {
  answer({ with: name, to, times = Number.POSITIVE_INFINITY, ...how }) {
    const endpoints = ENDPOINTS.filter(
      (e) =>
        (to === undefined || to === e) &&
        (Object.hasOwn(FAILURES, name) || recordedName(e, name))
    );

    if (endpoints.length === 0) {
      const names = [...Object.keys(ANSWERS), ...Object.keys(FAILURES)];

      return refuse(`no such answer; with: ${names.join(", ")}`);
    }

    for (const endpoint of endpoints) {
      script.set(endpoint, { name, times, ...how });
    }

    return { status: 204 };
  },
  clock({ days = 0, hours = 0, minutes = 0 }) {
    const ahead = ((days * 24 + hours) * 60 + minutes) * 60_000;

    if (!Number.isSafeInteger(ahead)) {
      return refuse("days, hours and minutes are numbers");
    }

    writeFileSync(options.clock, `${ahead}`);

    return { status: 204 };
  },
  copy({ kind, text }) {
    if (!["image", "pdf"].includes(kind) || !text) {
      return refuse("kind is image or pdf, and text is required");
    }

    const tool = fileURLToPath(
      new URL("copy-text-fixture.swift", import.meta.url)
    );

    execFileSync("swift", [tool, kind, text]);

    return { status: 204 };
  },
  "expect-activations"({ key, count }) {
    const used = activationsOf(key).size;

    return used === count
      ? { status: 204 }
      : { json: { calls, expected: count, got: used }, status: 409 };
  },
  "expect-calls"({ count, to }) {
    const seen = calls.filter((c) => to === undefined || c.endpoint === to);

    return seen.length === count
      ? { status: 204 }
      : { json: { calls, expected: count, got: seen.length }, status: 409 };
  },
  "expect-icloud"(expected) {
    const got = inICloud();

    return Object.entries(expected).every(([key, value]) => got[key] === value)
      ? { status: 204 }
      : { json: { expected, got }, status: 409 };
  },
  "expect-mac-name"() {
    const expected = execFileSync("scutil", ["--get", "ComputerName"], {
      encoding: "utf-8",
    }).trim();

    const labels = calls
      .filter((c) => c.endpoint === "activate")
      .map((c) => c.body.label);

    return labels.length > 0 && labels.every((label) => label === expected)
      ? { status: 204 }
      : { json: { expected, labels }, status: 409 };
  },
  "expect-opened"({ urls }) {
    if (!options.browser) {
      return refuse("started without --browser");
    }

    const opened = existsSync(options.browser)
      ? readFileSync(options.browser, "utf-8").split("\n").filter(Boolean)
      : [];

    return isDeepStrictEqual(opened, urls)
      ? { status: 204 }
      : { json: { expected: urls, opened }, status: 409 };
  },
  icloud(changed) {
    if (!options.icloud) {
      return refuse("started without --icloud");
    }

    writeFileSync(
      options.icloud,
      JSON.stringify({ ...inICloud(), ...changed })
    );

    return { status: 204 };
  },
  keychain({ key, locked: on }) {
    const stores = globSync(
      `${homedir()}/Library/Caches/exact/app.lucabecker.dashflow/agent/*/secrets/license`
    ).filter((file) => key && readFileSync(file, "utf-8").includes(key));

    if (stores.length === 0) {
      return refuse("no test drive has saved this License Key");
    }

    for (const file of stores) {
      lock(path.dirname(file), on);
    }

    return { status: 204 };
  },
  lid(mac) {
    writeFileSync(options.lid, JSON.stringify(mac));

    return { status: 204 };
  },
  async release({ count }) {
    for (let i = 0; held.length === 0 && i < 100; i += 1) {
      // oxlint-disable-next-line no-await-in-loop -- polls until the app's request has arrived
      await wait(50);
    }

    release(count);
    await wait(300);

    return { status: 204 };
  },
  reset() {
    reset();

    return { status: 204 };
  },
};

/** What the scenario wants `endpoint` to answer now, counting down its `times`. */
const scripted = (endpoint, key) => {
  const plan = endpoint === "validate" && plans.get(key);
  const entry = script.get(endpoint) ?? { name: plan || "success" };

  if (entry.times === 1) {
    script.delete(endpoint);
  } else if (entry.times) {
    entry.times -= 1;
  }

  return entry;
};

const answer = (method, route, body, headers) => {
  if (route === "/control/calls" && method === "GET") {
    return { json: calls, status: 200 };
  }

  const control = route.startsWith("/control/") && route.slice(9);

  if (control && method === "POST" && Object.hasOwn(CONTROLS, control)) {
    return CONTROLS[control](body);
  }

  const endpoint = route.startsWith(PREFIX) && route.slice(PREFIX.length);

  if (method !== "POST" || !ENDPOINTS.includes(endpoint)) {
    // A request the app should never make counts as a call, so `expect-calls` sees it.
    if (!control) {
      calls.push({ body, endpoint: `${method} ${route}` });
    }

    return { json: { detail: "Not Found" }, status: 404 };
  }

  const broken = invalid(endpoint, body, headers);

  if (broken) {
    calls.push({ answer: "invalid request", body, endpoint });

    return broken;
  }

  const { name, benefit, hold } = scripted(endpoint, body.key);
  let given = recordedName(endpoint, name);

  if (name.startsWith("success")) {
    given = refusal(endpoint, body) ?? given;
  }

  calls.push({ answer: given ?? name, body, endpoint });
  const reply = FAILURES[name] ?? replay(given, body, benefit);

  if (endpoint === "activate" && reply.status === 200) {
    plans.set(body.key, name);
  }

  if (endpoint === "deactivate" && reply.status === 204) {
    activationsOf(body.key).delete(body.activation_id);
  }

  return { ...reply, hold };
};

const parse = (text) => {
  try {
    return JSON.parse(text || "{}");
  } catch {
    return {};
  }
};

const server = createServer(async (request, response) => {
  const chunks = [];

  for await (const chunk of request) {
    chunks.push(chunk);
  }

  const body = parse(Buffer.concat(chunks).toString());
  const { headers, method, url } = request;

  const {
    status,
    headers: more,
    json,
    text,
    drop,
    hold,
  } = await answer(method, url, body, headers);

  if (options.log) {
    const line = { at: new Date().toISOString(), body, method, status, url };
    appendFileSync(options.log, `${JSON.stringify(line)}\n`);
  }

  if (hold) {
    const { promise, resolve } = Promise.withResolvers();
    held.push(resolve);
    await promise;
  }

  if (drop) {
    request.socket.destroy();

    return;
  }

  if (json || text) {
    response.setHeader("content-type", "application/json");
  }

  // Wins over the content type above.
  response.writeHead(status, more);
  response.end(json ? JSON.stringify(json) : text);
});

for (const signal of ["SIGINT", "SIGTERM"]) {
  process.on(signal, () => {
    unlock();
    process.exit();
  });
}

reset();

server.listen(Number(options.port), "127.0.0.1", () =>
  console.log(`Polar stand-in at http://127.0.0.1:${options.port}`)
);
