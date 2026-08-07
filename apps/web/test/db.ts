/* A real Postgres for the tests.
 *
 * PGlite is Postgres compiled to WebAssembly, running inside this process.
 * That matters: the permission rules are expressed as SQL, and a hand-written
 * fake would only prove that the fake agrees with itself. Here the same
 * migrations run against the same engine that will run in production.
 *
 * Each test file gets its own in-memory database, so tests cannot leak state
 * into one another.
 */

import { PGlite } from '@electric-sql/pglite';
import { drizzle } from 'drizzle-orm/pglite';
import { readFileSync, readdirSync } from 'node:fs';
import { join } from 'node:path';
import * as schema from '../db/schema';

const MIGRATIONS = join(import.meta.dirname, '..', 'db', 'migrations');

export type TestDb = ReturnType<typeof drizzle<typeof schema>>;

export async function makeTestDb(): Promise<TestDb> {
  const client = new PGlite();
  const db = drizzle(client, { schema });

  // The migrations are applied by hand rather than through drizzle-kit: the
  // migrator wants a file journal and a lock table, and all we need here is
  // the schema those files describe.
  const files = readdirSync(MIGRATIONS)
    .filter((f) => f.endsWith('.sql'))
    .sort();

  for (const f of files) {
    const sql = readFileSync(join(MIGRATIONS, f), 'utf8');
    // Drizzle separates statements with this marker.
    for (const stmt of sql.split('--> statement-breakpoint')) {
      const trimmed = stmt.trim();
      if (trimmed) await client.exec(trimmed);
    }
  }

  return db;
}

/** A user, ready to act. */
export async function makeUser(
  db: TestDb,
  email: string,
  name = email.split('@')[0],
) {
  const [u] = await db
    .insert(schema.users)
    .values({ email, name })
    .returning();
  return { userId: u.id, email: u.email };
}
