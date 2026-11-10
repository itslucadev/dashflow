import type { Session } from "@dashflow/auth";
import type { Database } from "@dashflow/db";

export type Context = {
  session: Session | null;
  db: Database;
};
