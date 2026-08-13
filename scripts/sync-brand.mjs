/* Copies the brand into the web app's public folder.
 *
 * There used to be two copies of every logo — `assets/brand/` and
 * `apps/web/public/brand/` — byte for byte the same, and nothing read the
 * first one. It has the README, so it is where anyone would go to change a
 * logo; the app serves the other. Change it in the obvious place and the site
 * keeps showing the old one, with nothing to notice.
 *
 * So: `assets/` is the source, `public/brand/` is generated and gitignored,
 * and there is exactly one file to edit. Next.js can only serve static files
 * from `public/`, which is why the copy has to exist at all.
 *
 *   node scripts/sync-brand.mjs
 */

import { copyFileSync, mkdirSync, readdirSync, rmSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const from = join(root, 'assets', 'brand');
const to = join(root, 'apps', 'web', 'public', 'brand');

// Removed first, so a file deleted from the source does not linger in the
// copy and go on being served.
rmSync(to, { recursive: true, force: true });
mkdirSync(to, { recursive: true });

const files = readdirSync(from).filter((f) => f.endsWith('.svg'));
for (const f of files) copyFileSync(join(from, f), join(to, f));

console.log(`brand: ${files.length} files → apps/web/public/brand`);
