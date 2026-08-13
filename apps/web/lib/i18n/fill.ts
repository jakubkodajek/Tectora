/**
 * Fills `{placeholders}` in a translated string.
 *
 * Deliberately tiny: the alternative is a formatting library for what amounts
 * to a handful of substitutions in the whole application. It lives apart from
 * the provider so that it — and the dictionaries — can be read without pulling
 * React in.
 */
export function fill(
  template: string,
  values: Record<string, string | number>,
): string {
  return template.replace(/\{(\w+)\}/g, (whole, key: string) =>
    key in values ? String(values[key]) : whole,
  );
}

/**
 * Picks the right shape of a counted noun.
 *
 * `Intl.PluralRules` knows the rule for every language we ship, so this asks
 * it rather than hard-coding "if n === 1". Czech and Slovak answer with
 * `one`, `few` or `other`; English only ever says `one` or `other`, which is
 * why its dictionary repeats itself — and that is fine, a language with one
 * plural should not have to pretend otherwise.
 *
 * A decimal is its own case in Czech and Slovak ("3,5 metru"), and the rules
 * report it separately from the integers, so it is decided on the value
 * rather than on the rounded count.
 */
export function plural(
  locale: string,
  n: number,
  forms: { one: string; few: string; many: string; fraction: string },
): string {
  if (!Number.isFinite(n)) return forms.many;
  if (!Number.isInteger(n)) return forms.fraction;
  switch (new Intl.PluralRules(locale).select(n)) {
    case 'one':
      return forms.one;
    case 'few':
      return forms.few;
    default:
      return forms.many;
  }
}
