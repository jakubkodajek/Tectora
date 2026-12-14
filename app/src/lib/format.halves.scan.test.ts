// Review 2026-12-13 r2 UI-101: every figure the UI formats with Intl is first
// rounded by the core's rule (`roundTo` / `round2`, halves away from zero on
// the binary value), so a dialog that explains a figure shows the same last
// digit as Results, the plan and the export (1.005 m² reads 1,00 everywhere,
// not 1,01 in one place). This scan lists each `.format(...)` of an
// `Intl.NumberFormat` in app/src; each rounds its argument, or is written
// down below with why it does not need to.
import { describe, expect, it } from "vitest";
import { plain } from "./format";

const sources = import.meta.glob(["../**/*.svelte", "../**/*.ts", "!../**/*.test.ts", "!../dev/**"], { query: "?raw", import: "default", eager: true }) as Record<string, string>;
const files = Object.fromEntries(Object.entries(sources).map(([k, v]) => [k.replace(/^\.\.?\//, "").replace(/^lib\//, ""), v]));

/** Files whose Intl formatting is not of a figure: why. */
const EXEMPT: Record<string, string> = {
  // The field's own text: what the user typed or the stored input value, never a calculated figure.
  "numeric.svelte.ts": "input field text",
  // Numbers read back from a core refusal's English sentence, shown as written there.
  "errors.ts": "numbers quoted from a core message",
};

/** The argument of every `.format(` call in `src`, parentheses balanced. */
function formatArgs(src: string): string[] {
  const out: string[] = [];
  let at = src.indexOf(".format(");
  while (at >= 0) {
    let i = at + ".format(".length;
    let depth = 1;
    const start = i;
    for (; i < src.length && depth > 0; i++) {
      if (src[i] === "(") depth++;
      else if (src[i] === ")") depth--;
    }
    out.push(src.slice(start, i - 1));
    at = src.indexOf(".format(", i);
  }
  return out;
}

describe("Intl figures round as the core does (UI-101)", () => {
  it("rounds before every Intl format of a figure", () => {
    const bad: string[] = [];
    for (const [file, src] of Object.entries(files)) {
      if (!src.includes("Intl.NumberFormat") || EXEMPT[file]) continue;
      for (const arg of formatArgs(src)) {
        if (!/\b(roundTo|round2)\(/.test(arg)) bad.push(`${file}: .format(${arg.trim()})`);
      }
    }
    expect(bad).toEqual([]);
  });

  it("plain rounds a half as the core does", () => {
    expect(plain(1.005, "cs", 2)).toBe("1,00");
  });
});
