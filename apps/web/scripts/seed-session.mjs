/* Creates a user and a signed-in session directly in the database.
 *
 * For local work when Google credentials are not set up. Auth.js keeps
 * database sessions as plain rows, so a session made this way is
 * indistinguishable from one made by signing in — which is the point: the
 * application code needs no development back door.
 *
 *   node scripts/seed-session.mjs [email]
 *
 * Then set the printed cookie in the browser.
 */

import { randomUUID } from 'node:crypto';
import { drizzle } from 'drizzle-orm/postgres-js';
import postgres from 'postgres';
import { eq } from 'drizzle-orm';
import { sessions, users } from '../db/schema.ts';

const url = process.env.DATABASE_URL;
if (!url) {
  console.error('Chybí DATABASE_URL.');
  process.exit(1);
}

const email = process.argv[2] ?? 'jakub@tectora.cz';

const client = postgres(url, { max: 1 });
const db = drizzle(client);

let [user] = await db.select().from(users).where(eq(users.email, email));
if (!user) {
  [user] = await db
    .insert(users)
    .values({ email, name: email.split('@')[0], emailVerified: new Date() })
    .returning();
}

const token = randomUUID();
await db.insert(sessions).values({
  sessionToken: token,
  userId: user.id,
  expires: new Date(Date.now() + 30 * 24 * 3600 * 1000),
});

console.log(`Uživatel: ${user.email} (${user.id})`);
console.log(`Cookie:   authjs.session-token=${token}`);
await client.end();
