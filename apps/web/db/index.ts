import { neon } from '@neondatabase/serverless';
import { drizzle as drizzleNeon } from 'drizzle-orm/neon-http';
import { drizzle as drizzlePg } from 'drizzle-orm/postgres-js';
import postgres from 'postgres';
import * as schema from './schema';

/**
 * Database connection.
 *
 * The driver is picked from the URL, because the two speak different
 * protocols and neither can stand in for the other:
 *
 *   a Neon host   → neon-http. Talks over HTTP, so it works in a serverless
 *                   or edge runtime where a TCP pool makes no sense.
 *   anything else → postgres-js. The ordinary wire protocol, which is what a
 *                   local Postgres, a container or another hosted provider
 *                   speaks.
 *
 * Pinning the app to one vendor's protocol would mean it could not run against
 * a plain Postgres at all — not locally, not in tests, not anywhere else — and
 * that is too high a price for one import.
 *
 * It connects ON THE FIRST QUERY. Without that the app could neither be built
 * nor started for a design review, and yet the interface and the whole
 * calculation work perfectly well without a database.
 */

/** Is the database configured? Tells whether we are running on demo data. */
export function hasDatabase(): boolean {
  return Boolean(process.env.DATABASE_URL);
}

export class NoDatabaseError extends Error {
  constructor() {
    super(
      'Databáze není nastavená. Doplň DATABASE_URL do .env.local — ' +
        'návod je v apps/web/README.md.',
    );
  }
}

type Db =
  | ReturnType<typeof drizzleNeon<typeof schema>>
  | ReturnType<typeof drizzlePg<typeof schema>>;

/** Only Neon's own hosts understand its HTTP protocol. */
const isNeon = (url: string): boolean => /\.neon\.tech(\/|:|$)/.test(url);

let cached: Db | null = null;

function connect(): Db {
  if (cached) return cached;
  const url = process.env.DATABASE_URL;
  if (!url) throw new NoDatabaseError();

  cached = isNeon(url)
    ? drizzleNeon(neon(url), { schema })
    : drizzlePg(
        postgres(url, {
          // One connection is enough: a serverless invocation handles a single
          // request, and a long-lived dev server does not need a pool either.
          max: 1,
          // Prepared statements are bound to a session, which is exactly what a
          // connection pooler in transaction mode — and a socket bridge — do not
          // guarantee. Leaving them on makes every query fail there with nothing
          // wrong in the SQL itself.
          prepare: false,
        }),
        { schema },
      );

  return cached;
}

/**
 * The real client, no proxy in the way.
 *
 * Auth.js's Drizzle adapter inspects the instance to work out which dialect it
 * is talking to, and a Proxy defeats that — it reports "Unsupported database
 * type". Anything that reflects over the client rather than merely calling it
 * has to be handed the genuine article.
 *
 * Throws when the database is not configured, so only call it behind
 * `hasDatabase()`.
 */
export const getDb = (): Db => connect();

/**
 * Behaves like an ordinary Drizzle client, it just connects on first use.
 * The import itself therefore never throws.
 */
export const db = new Proxy({} as Db, {
  get(_target, prop) {
    const real = connect() as unknown as Record<string | symbol, unknown>;
    const value = real[prop];
    return typeof value === 'function' ? value.bind(real) : value;
  },
});

export { schema };
