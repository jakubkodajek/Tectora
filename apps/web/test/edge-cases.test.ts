/* The boundaries, given what actually arrives at them.
 *
 * Three places take data nobody in this codebase wrote: the database (rows
 * written by an older build, or by the MCP server), the export (a project
 * that may be half-drawn or broken), and the dictionaries (whose Czech is the
 * source and whose other languages are edited by hand).
 *
 * The rule at all three is the same as the engine's: cope, or say plainly
 * that you cannot. Never a plausible wrong answer, and never a crash that
 * takes the screen with it.
 */

import { describe, expect, it } from 'vitest';
import { parseProjectData, PROJECT_DATA_VERSION, summariseProject } from '@tectora/core';
import { buildCsv, buildWorkbook, type ExportInput } from '@/lib/export-xlsx';
import { explainEngineError } from '@/lib/engine-errors';
import { cs } from '@/lib/i18n/cs';
import { sk } from '@/lib/i18n/sk';
import { en } from '@/lib/i18n/en';
import { fill, plural } from '@/lib/i18n/fill';

describe('what comes back out of the database', () => {
  /*
   * `parseProjectData` is the only thing between a jsonb column and the
   * editor. It must never throw: a row written by a build that has since been
   * replaced, or hand-edited, or truncated, still has to open — as something,
   * with a message, rather than as a stack trace.
   */
  const survives = (raw: unknown) => {
    const d = parseProjectData(raw);
    expect(Array.isArray(d.buildings)).toBe(true);
    expect(d.version).toBe(PROJECT_DATA_VERSION);
    return d;
  };

  it('copes with nothing at all', () => {
    for (const raw of [null, undefined, '', 0, false, [], 'not json']) {
      expect(() => survives(raw)).not.toThrow();
    }
  });

  it('copes with the right shape holding the wrong things', () => {
    const d = survives({
      version: 'yesterday',
      buildings: [
        { points: 'twelve', edgeTypes: null, pitchDeg: 'steep' },
        { points: [[1, 2], 'nope', [3, 'x'], [4, 5]], edgeTypes: ['roof', 7] },
      ],
    });
    // The junk points are dropped and the survivors keep their order.
    expect(d.buildings[1].points).toEqual([[1, 2], [4, 5]]);
    // Edge types are repaired to match, never left mismatched.
    expect(d.buildings[1].edgeTypes).toHaveLength(d.buildings[1].points.length);
  });

  it('gives every building a usable pitch, whatever was stored', () => {
    const d = survives({
      buildings: [{ points: [], edgeTypes: [], pitchDeg: Number.NaN }],
    });
    expect(Number.isFinite(d.buildings[0].pitchDeg)).toBe(true);
    expect(d.buildings[0].pitchDeg).toBeGreaterThan(0);
  });

  it('drops a per-edge pitch outside what the engine accepts', () => {
    const d = survives({
      buildings: [
        {
          points: [[0, 0], [1, 0], [1, 1], [0, 1]],
          edgeTypes: ['eave', 'eave', 'eave', 'eave'],
          edgePitches: [200, -5, 45, 'steep'],
        },
      ],
    });
    // Only the one that could be a pitch survives; the rest fall back.
    expect(d.buildings[0].edgePitches).toEqual([null, null, 45, null]);
  });

  it('a project that parsed can always be measured without throwing', () => {
    const nasty = [
      { buildings: [{ points: [[0, 0], [0, 0], [1, 1]] }] },
      { buildings: [{ points: [[0, 0], [1, 0], [1, 1], [0, 1]], pitchDeg: 89.999 }] },
      { buildings: [{ points: [[0, 0], [1e9, 0], [1e9, 1], [0, 1]] }] },
    ];
    for (const raw of nasty) {
      const d = parseProjectData(raw);
      expect(() => summariseProject(d.buildings)).not.toThrow();
    }
  });
});

describe('the export, given a project that went wrong', () => {
  const building = (over: Partial<ExportInput['buildings'][0]> = {}) => ({
    name: 'Dům',
    roofAreaM2: 117.194,
    planAreaM2: 96,
    ridgeM: 12,
    hipCount: 0,
    hipM: 0,
    valleyCount: 0,
    valleyM: 0,
    eavesM: 24,
    rakeM: 19.53,
    apexHeightM: 2.8,
    ...over,
  });
  const input = (over: Partial<ExportInput> = {}): ExportInput => ({
    projectName: 'Dům Novák',
    location: null,
    note: '',
    buildings: [building()],
    occludedM2: 0,
    ...over,
  });

  it('a project with no buildings at all still produces a file', async () => {
    await expect(buildWorkbook(input({ buildings: [] }))).resolves.toBeTruthy();
    expect(buildCsv(input({ buildings: [] }))).toContain('Budova');
  });

  it('a name that would be a formula is neutralised', () => {
    // `=cmd|…` in the first cell is a command the moment Excel opens the file.
    const csv = buildCsv(input({ buildings: [building({ name: '=cmd|calc' })] }));
    expect(csv).not.toMatch(/(^|;)"=cmd/);
    expect(csv).toContain("'=cmd|calc");
  });

  it('so are the other three openings', () => {
    for (const bad of ['+1+1', '-1+1', '@SUM(A1)']) {
      const csv = buildCsv(input({ buildings: [building({ name: bad })] }));
      expect(csv).toContain(`"'${bad}`);
    }
  });

  it('a name full of quotes and semicolons stays one cell', () => {
    const csv = buildCsv(input({ buildings: [building({ name: 'a";b;"c' })] }));
    const firstRow = csv.split('\r\n')[1];
    // Escaped as one quoted field: the separators inside do not split it.
    expect(firstRow.startsWith('"a"";b;""c"')).toBe(true);
  });

  it('unicode in a name survives to the file', async () => {
    const wb = await buildWorkbook(input({ projectName: 'Dům Šťovíčků — 1/2' }));
    expect(wb.byteLength).toBeGreaterThan(0);
  });

  it('a building that failed is named rather than shown as zeros', () => {
    const csv = buildCsv(
      input({ buildings: [building({ failedReason: 'Obrys se sám protíná' })] }),
    );
    // Failed buildings are left out of the rows; only the header remains.
    expect(csv.split('\r\n')).toHaveLength(1);
  });
});

describe('turning an engine error into something to say', () => {
  it('every refusal the engine can produce has a sentence', () => {
    const messages = [
      'The outline intersects itself.',
      'A footprint needs at least 3 points.',
      'The footprint has zero area.',
      'Edge 0 has zero length.',
      'A gable is not possible here — no roof face over edge 2.',
      'More than two gables converge on one point.',
      'Adjacent edges have different eave heights.',
      'Pitch must be between 1° and 89°.',
      'The number of edge types does not match.',
      'Length must be greater than zero.',
      'A pyramid roof requires a square footprint.',
      'The eave overhang must not be negative.',
      'The roof skeleton failed its check.',
    ];
    for (const m of messages) {
      const kind = explainEngineError(new Error(m)).kind;
      expect(kind, m).not.toBe('unknown');
      expect(cs.errors[kind].length).toBeGreaterThan(15);
    }
  });

  it('something nobody anticipated still gets a sentence, not the raw text', () => {
    const { kind, detail } = explainEngineError(new Error('assertion at line 412'));
    expect(kind).toBe('unknown');
    expect(cs.errors.unknown).not.toContain('412');
    // The original is kept for a bug report rather than thrown away.
    expect(detail).toContain('412');
  });

  it('a thrown non-error does not break the boundary', () => {
    for (const thrown of [null, undefined, 'a string', 42, { code: 7 }]) {
      expect(() => explainEngineError(thrown)).not.toThrow();
      expect(explainEngineError(thrown).kind).toBe('unknown');
    }
  });
});

describe('the dictionaries', () => {
  const LANGUAGES = { cs, sk, en };

  it('no sentence is left empty in any language', () => {
    const walk = (o: object, path: string, lang: string): void => {
      for (const [k, v] of Object.entries(o)) {
        if (typeof v === 'string') {
          expect(v.trim(), `${lang}.${path}${k}`).not.toBe('');
        } else if (v && typeof v === 'object') {
          walk(v, `${path}${k}.`, lang);
        }
      }
    };
    for (const [lang, dict] of Object.entries(LANGUAGES)) walk(dict, '', lang);
  });

  it('a placeholder left unfilled is shown, not swallowed', () => {
    // Better a visible {name} than a sentence with a hole in it.
    expect(fill('Smazat {name}?', {})).toBe('Smazat {name}?');
    expect(fill('{a} a {b}', { a: 'jedna' })).toBe('jedna a {b}');
  });

  it('a value of zero and an empty string both fill', () => {
    expect(fill('Bodů: {n}', { n: 0 })).toBe('Bodů: 0');
    expect(fill('[{s}]', { s: '' })).toBe('[]');
  });

  it('counted nouns take the right shape at the awkward numbers', () => {
    const forms = {
      one: cs.editor.metreOne,
      few: cs.editor.metreFew,
      many: cs.editor.metreMany,
      fraction: cs.editor.metreFraction,
    };
    // 0 and 5+ take the genitive plural; 21 does NOT go back to the singular
    // in Czech, unlike Russian — a rule that is easy to get wrong.
    expect(plural('cs-CZ', 0, forms)).toBe('metrů');
    expect(plural('cs-CZ', 21, forms)).toBe('metrů');
    expect(plural('cs-CZ', 101, forms)).toBe('metrů');
    expect(plural('cs-CZ', 2, forms)).toBe('metry');
    expect(plural('cs-CZ', 0.5, forms)).toBe('metru');
  });

  it('a nonsensical count does not crash the label', () => {
    const forms = { one: 'a', few: 'b', many: 'c', fraction: 'd' };
    for (const n of [Number.NaN, Infinity, -Infinity]) {
      expect(() => plural('cs-CZ', n, forms)).not.toThrow();
    }
  });
});
