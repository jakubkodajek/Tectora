import { describe, expect, it } from 'vitest';
import { cs } from '@/lib/i18n/cs';
import { sk } from '@/lib/i18n/sk';
import { en } from '@/lib/i18n/en';
import { fill, plural } from '@/lib/i18n/fill';

/* What the type system cannot say about a translation.
 *
 * `Dictionary` already forces every language to have the same keys — a missing
 * one is a build error. What it cannot see is the inside of a string: Czech
 * says "Uloženo v {time}" and nothing stops English from saying "Saved" and
 * quietly dropping the time. That failure is invisible until someone switches
 * the language and finds a sentence with a hole in it.
 */

const LANGUAGES = { cs, sk, en } as const;

/** Every leaf as `path -> value`, so two dictionaries can be compared flat. */
function flatten(node: unknown, prefix = ''): Map<string, string> {
  const out = new Map<string, string>();
  for (const [key, value] of Object.entries(node as Record<string, unknown>)) {
    const path = prefix ? `${prefix}.${key}` : key;
    if (typeof value === 'string') out.set(path, value);
    else for (const [k, v] of flatten(value, path)) out.set(k, v);
  }
  return out;
}

const placeholders = (s: string): string[] =>
  [...s.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort();

describe('the dictionaries', () => {
  const czech = flatten(cs);

  for (const [lang, dictionary] of Object.entries(LANGUAGES)) {
    describe(lang, () => {
      const flat = flatten(dictionary);

      it('has exactly the keys Czech has', () => {
        expect([...flat.keys()].sort()).toEqual([...czech.keys()].sort());
      });

      it('never leaves a string empty', () => {
        const empty = [...flat].filter(([, v]) => v.trim() === '').map(([k]) => k);
        expect(empty, 'a key with nothing behind it').toEqual([]);
      });

      it('keeps the same placeholders as Czech', () => {
        for (const [key, value] of flat) {
          expect(placeholders(value), `${lang}: ${key}`).toEqual(
            placeholders(czech.get(key) ?? ''),
          );
        }
      });
    });
  }
});

describe('fill', () => {
  it('substitutes what it is given', () => {
    expect(fill('Uloženo v {time}', { time: '9:41' })).toBe('Uloženo v 9:41');
  });

  it('leaves a placeholder it has no value for', () => {
    // Better a visible {name} than a silent "undefined" in front of a roofer.
    expect(fill('Zakázka {name}', {})).toBe('Zakázka {name}');
  });

  it('fills the same placeholder twice', () => {
    expect(fill('{a} a {a}', { a: 'x' })).toBe('x a x');
  });
});

describe('counted nouns', () => {
  it('Czech takes all three shapes, and a fourth for a decimal', () => {
    const forms = {
      one: cs.editor.metreOne,
      few: cs.editor.metreFew,
      many: cs.editor.metreMany,
      fraction: cs.editor.metreFraction,
    };
    expect(plural('cs-CZ', 1, forms)).toBe('metr');
    expect(plural('cs-CZ', 3, forms)).toBe('metry');
    expect(plural('cs-CZ', 5, forms)).toBe('metrů');
    expect(plural('cs-CZ', 0, forms)).toBe('metrů');
    // The one the precise-entry field actually produces most of the time.
    expect(plural('cs-CZ', 3.5, forms)).toBe('metru');
  });

  it('Slovak follows the same pattern with its own words', () => {
    const forms = {
      one: sk.editor.metreOne,
      few: sk.editor.metreFew,
      many: sk.editor.metreMany,
      fraction: sk.editor.metreFraction,
    };
    expect(plural('sk-SK', 1, forms)).toBe('meter');
    expect(plural('sk-SK', 2, forms)).toBe('metre');
    expect(plural('sk-SK', 9, forms)).toBe('metrov');
  });

  it('English has one plural and is not made to invent more', () => {
    const forms = {
      one: en.editor.metreOne,
      few: en.editor.metreFew,
      many: en.editor.metreMany,
      fraction: en.editor.metreFraction,
    };
    expect(plural('en-GB', 1, forms)).toBe('metre');
    expect(plural('en-GB', 3, forms)).toBe('metres');
    expect(plural('en-GB', 2.5, forms)).toBe('metres');
  });
});
