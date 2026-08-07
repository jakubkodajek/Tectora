/* Guards the language boundary.
 *
 * The rule: code is English — identifiers, comments, doc comments, library
 * error messages. Czech stays only in the texts a roofer reads on screen.
 *
 * This checks the half that is easy to get wrong: a Czech COMMENT slipping
 * back in. String literals are left alone, because in the web app they are
 * legitimately Czech.
 *
 *   node scripts/check-language.mjs
 */

import { readdirSync, readFileSync, statSync } from 'node:fs';
import { extname, join, relative } from 'node:path';

const ROOT = process.cwd();

/** Directories that hold user-facing text or third-party code. */
const SKIP_DIRS = new Set(['node_modules', '.next', '.git', 'dist', 'docs', '.github']);

/** Czech diacritics. Their presence in a comment is decisive on its own. */
const DIACRITICS = /[ěščřžýáíéúůňťďĚŠČŘŽÝÁÍÉÚŮŇŤĎ]/;

/**
 * Czech words without diacritics. Deliberately short and unambiguous — a word
 * that also exists in English (`to`, `test`, `plan`) would only produce noise.
 */
const WORDS =
  /\b(nebo|kdyz|takze|proto|zatim|jinak|stejne|vsechny|kazdy|ktery|ktera|ktere|nema|neni|musi|nelze|zadny|pudorys|strecha|hreben|narozi|uzlabi|okap|vikyr|zakazka|pocet|soucet|plocha|sklon|vyska|sirka|delka|spocitat|ulozit|smazat|nacist|nastavit|publikuje|zdroj|soubor|vzorec|budova|stavba|jinak|proto|nutne|treba)\b/i;

function* walk(dir) {
  for (const entry of readdirSync(dir)) {
    if (SKIP_DIRS.has(entry)) continue;
    const full = join(dir, entry);
    if (statSync(full).isDirectory()) yield* walk(full);
    else if (['.ts', '.tsx', '.mjs', '.js'].includes(extname(entry))) yield full;
  }
}

/**
 * An English comment may still quote a Czech word — explaining *why* a check
 * no longer looks for "štít" is exactly the kind of comment worth having.
 * Quoted fragments are therefore removed before judging.
 */
const withoutQuotes = (line) => line.replace(/["'`„“][^"'`„”]*["'`„”]/g, '');

/** Is this line a comment? Only comments are judged. */
const isComment = (line) => {
  const t = line.trim();
  return (
    t.startsWith('//') ||
    t.startsWith('/*') ||
    t.startsWith('*') ||
    t.startsWith('{/*')
  );
};

const offences = [];
for (const file of walk(ROOT)) {
  const rel = relative(ROOT, file);
  const lines = readFileSync(file, 'utf8').split('\n');
  lines.forEach((line, i) => {
    if (!isComment(line)) return;
    const judged = withoutQuotes(line);
    if (DIACRITICS.test(judged) || WORDS.test(judged)) {
      offences.push(`${rel}:${i + 1}  ${line.trim().slice(0, 90)}`);
    }
  });
}

if (offences.length === 0) {
  console.log('✓ every comment is in English');
  process.exit(0);
}

console.error(`✗ ${offences.length} Czech comment(s):\n`);
for (const o of offences) console.error(`  ${o}`);
console.error(
  '\nCode is written in English. Czech belongs only in the texts a roofer\n' +
    'reads on screen — see the language section in README.md.',
);
process.exit(1);
