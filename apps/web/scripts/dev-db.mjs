/* A throwaway Postgres for local work.
 *
 * PGlite is Postgres compiled to WebAssembly. Exposed over a socket it speaks
 * the ordinary wire protocol, so the app connects to it exactly as it would to
 * Neon — same driver, same SQL, same migrations.
 *
 * It is for trying things out, not for keeping them: by default the data lives
 * in memory and is gone when this process ends. Pass a directory to keep it.
 *
 *   node scripts/dev-db.mjs            # in memory
 *   node scripts/dev-db.mjs .devdb     # kept on disk
 *
 * Then in .env.local:
 *   DATABASE_URL="postgresql://postgres@127.0.0.1:5432/postgres"
 */

import { PGlite } from '@electric-sql/pglite';
import { PGLiteSocketServer } from '@electric-sql/pglite-socket';
import { readFileSync, readdirSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const MIGRATIONS = join(here, '..', 'db', 'migrations');

const dataDir = process.argv[2];
const db = await PGlite.create(dataDir ? { dataDir } : {});

// Migrations are applied on every start. Drizzle writes them so that running
// them twice on an existing schema fails loudly rather than silently
// corrupting it, so an already-migrated database just reports that and moves on.
let applied = 0;
for (const file of readdirSync(MIGRATIONS).filter((f) => f.endsWith('.sql')).sort()) {
  const sql = readFileSync(join(MIGRATIONS, file), 'utf8');
  for (const stmt of sql.split('--> statement-breakpoint')) {
    const trimmed = stmt.trim();
    if (!trimmed) continue;
    try {
      await db.exec(trimmed);
      applied++;
    } catch (e) {
      if (!/already exists/i.test(String(e))) throw e;
    }
  }
}

// Next.js compiles server components and server actions into separate
// bundles, and each opens its own connection. With the default of one they
// keep resetting each other, and every query fails with nothing wrong in the
// SQL itself.
const server = new PGLiteSocketServer({
  db,
  port: 5432,
  host: '127.0.0.1',
  maxConnections: 20,
});
await server.start();

console.log(`Postgres na 127.0.0.1:5432 (${applied} příkazů schématu)`);
console.log(dataDir ? `Data: ${dataDir}` : 'Data jen v paměti — po ukončení zmizí.');
console.log('DATABASE_URL="postgresql://postgres@127.0.0.1:5432/postgres"');

for (const sig of ['SIGINT', 'SIGTERM']) {
  process.on(sig, async () => {
    await server.stop();
    await db.close();
    process.exit(0);
  });
}
