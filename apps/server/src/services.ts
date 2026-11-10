import { createAuth } from "@dashflow/auth";
import { createDb } from "@dashflow/db";

import { ENV, desktopOrigins } from "./env.server";

export const db = createDb(ENV);
export const auth = createAuth(ENV, db, desktopOrigins);
