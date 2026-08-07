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
