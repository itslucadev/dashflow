import { mkdirSync } from "node:fs";
import os from "node:os";
import path from "node:path";

// Per-user private scratch dir. macOS $TMPDIR is owned by the user with mode 0700,
// so other local users cannot pre-create files or apps here (unlike shared /tmp).
// The path is stable so scripts share the parity pad and crash-recovery clipboard backups.
export const tmp = path.join(os.tmpdir(), "dashflow-tools");

mkdirSync(tmp, { mode: 0o700, recursive: true });

export const padApp = path.join(tmp, "DashflowParityPad.app");
export const padBinary = path.join(padApp, "Contents/MacOS/ParityPad");
export const padPattern = `^${padBinary.replaceAll(/[.*+?^${}()|[\]\\]/gu, String.raw`\$&`)}( |$)`;
