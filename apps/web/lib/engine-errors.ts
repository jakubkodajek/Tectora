/* Turns an engine error into something the interface can act on.
 *
 * `@tectora/core` is a library, so it reports in English and in its own terms
 * ("the outline intersects itself", "a face does not grow from exactly one
 * eave edge"). That is right for a library, but useless on a building site.
 *
 * This is the boundary — but it stops one step short of the words. It maps the
 * message onto a `kind`, and the dictionaries turn that into a sentence. Two
 * reasons: the sentence has to exist in every language, and the editor has to
 * be able to *recognise* a reason. It reverts gables when a gable is what went
 * wrong, and deciding that by looking for the word "štít" would quietly stop
 * working the moment someone switched the interface to English.
 *
 * An unrecognised message never reaches the screen raw — it could name
 * internals, and it would be in the wrong language.
 */

/** Which of the engine's refusals this is. `unknown` is the honest fallback. */
export type EngineErrorKind =
  | 'selfIntersects'
  | 'tooFewPoints'
  | 'zeroArea'
  | 'zeroLength'
  | 'gable'
  | 'tooManyGables'
  | 'eaveHeights'
  | 'pitchRange'
  | 'edgeTypeCount'
  | 'dimensions'
  | 'squareNeeded'
  | 'overhang'
  | 'tooComplex'
  | 'unknown';

const RULES: { match: RegExp; kind: EngineErrorKind }[] = [
  { match: /intersects itself/i, kind: 'selfIntersects' },
  { match: /at least 3 (points|vertices)/i, kind: 'tooFewPoints' },
  { match: /zero area/i, kind: 'zeroArea' },
  { match: /zero length/i, kind: 'zeroLength' },
  { match: /gable is not possible here|no roof face over edge/i, kind: 'gable' },
  { match: /More than two gables converge/i, kind: 'tooManyGables' },
  { match: /different eave heights/i, kind: 'eaveHeights' },
  { match: /[Pp]itch (must be|of edge)/i, kind: 'pitchRange' },
  { match: /number of edge types/i, kind: 'edgeTypeCount' },
  { match: /Length must be greater|Width must be greater/i, kind: 'dimensions' },
  { match: /pyramid roof requires a square/i, kind: 'squareNeeded' },
  { match: /overhang must not be negative/i, kind: 'overhang' },
  {
    // The self-check caught something. The user cannot fix the cause, only
    // the shape — so say that, and do not pretend we know more.
    match:
      /failed its check|do not cover the footprint|does not grow from exactly one|Expected \d+ roof faces/i,
    kind: 'tooComplex',
  },
];

/**
 * What went wrong, as a kind and the original text.
 *
 * The original is kept in `detail` so it can go into a bug report without
 * being displayed by default.
 */
export function explainEngineError(e: unknown): {
  kind: EngineErrorKind;
  detail: string;
} {
  const detail = e instanceof Error ? e.message : String(e);
  return { kind: RULES.find((r) => r.match.test(detail))?.kind ?? 'unknown', detail };
}
