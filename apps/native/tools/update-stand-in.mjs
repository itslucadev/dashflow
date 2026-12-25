// Two copies of a built Official Build and the feed that leads from one to the other, to try a real update by hand or in an E2E run:
//   DASHFLOW_TEST_OVERRIDES=1 DASHFLOW_LICENSE_CHECK=1 CARGO_TARGET_DIR=$PWD/target/official bun exact.mjs mac
//   bun tools/update-stand-in.mjs <built Dashflow.app> <empty folder>      then open <folder>/Dashflow.app (0.1.0)
// Everything is made for this run: the signing key (never stored), version 0.2.0 and a bundle identifier of their own, so the installed
// Dashflow and its data stay out of it. GET /control/<mode> changes what the feed's server does: normal, slow, broken, forged, gone.
import { execFileSync, spawnSync } from "node:child_process";
import { generateKeyPairSync, sign } from "node:crypto";
import { mkdirSync, readFileSync } from "node:fs";
import path from "node:path";

const [app, folder] = process.argv.slice(2);

if (!app || !folder) {
  throw new Error("Usage: update-stand-in.mjs <Dashflow.app> <folder>");
}

const port = 47_322;
const origin = `http://127.0.0.1:${port}`;
const { privateKey, publicKey } = generateKeyPairSync("ed25519");

const publicText = publicKey
  .export({ format: "der", type: "spki" })
  .subarray(-32)
  .toString("base64");

const identity = /[0-9A-F]{40}/u.exec(
  spawnSync("security", ["find-identity", "-v", "-p", "codesigning"], {
    encoding: "utf-8",
  }).stdout
)?.[0];

const copy = (to, version, build) => {
  const plist = path.join(to, "Contents/Info.plist");
  execFileSync("ditto", [app, to]);

  const values = {
    CFBundleIdentifier: "app.lucabecker.dashflow.update-test",
    CFBundleShortVersionString: version,
    CFBundleVersion: build,
    SUFeedURL: `${origin}/appcast.xml`,
    SUPublicEDKey: publicText,
  };

  for (const [key, value] of Object.entries(values)) {
    execFileSync("plutil", ["-replace", key, "-string", value, plist]);
  }

  execFileSync("plutil", [
    "-replace",
    "SUEnableAutomaticChecks",
    "-bool",
    "YES",
    plist,
  ]);
  execFileSync(
    "codesign",
    ["--force", "--sign", identity ?? "-", "--timestamp=none", to],
    { stdio: "ignore" }
  );
};

mkdirSync(path.join(folder, "next"), { recursive: true });

copy(path.join(folder, "Dashflow.app"), "0.1.0", "1");

copy(path.join(folder, "next/Dashflow.app"), "0.2.0", "2");

const zip = path.join(folder, "Dashflow-0.2.0.zip");

execFileSync("ditto", [
  "-c",
  "-k",
  "--sequesterRsrc",
  "--keepParent",
  path.join(folder, "next/Dashflow.app"),
  zip,
]);

const bytes = readFileSync(zip);
const signature = sign(null, bytes, privateKey).toString("base64");
let mode = "normal";

const feed = () => `<?xml version="1.0" encoding="utf-8"?>
<rss version="2.0" xmlns:sparkle="http://www.andymatuschak.org/xml-namespaces/sparkle"><channel><title>Dashflow</title>
${
  mode === "gone"
    ? ""
    : `<item><title>0.2.0</title><sparkle:version>2</sparkle:version><sparkle:shortVersionString>0.2.0</sparkle:shortVersionString>
<enclosure url="${origin}/Dashflow-0.2.0.zip" length="${bytes.length}" type="application/octet-stream" sparkle:edSignature="${mode === "forged" ? signature.replace(/^.{4}/u, "AAAA") : signature}"/></item>`
}
</channel></rss>`;

/** Like a slow connection: about four seconds for the whole archive. */
const slowly = () => {
  const step = Math.ceil(bytes.length / 80);
  let at = 0;

  return new ReadableStream({
    async pull(controller) {
      await Bun.sleep(50);

      if (at >= bytes.length) {
        controller.close();

        return;
      }

      controller.enqueue(bytes.subarray(at, at + step));
      at += step;
    },
  });
};

Bun.serve({
  fetch(request) {
    const { pathname } = new URL(request.url);
    console.log(`${mode} ${pathname}`);

    if (pathname.startsWith("/control/")) {
      mode = pathname.slice("/control/".length);

      return new Response(mode);
    }

    if (pathname === "/appcast.xml") {
      return new Response(feed(), {
        headers: { "content-type": "application/xml" },
      });
    }

    if (mode === "broken") {
      return new Response("", { status: 503 });
    }

    return new Response(mode === "slow" ? slowly() : bytes, {
      headers: { "content-length": String(bytes.length) },
    });
  },
  hostname: "127.0.0.1",
  port,
});

console.log(`ready: ${path.join(folder, "Dashflow.app")}`);
