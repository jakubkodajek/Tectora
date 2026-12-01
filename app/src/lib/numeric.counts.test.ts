// Audit r25 UI-2406: a field that counts things (sides, segments, copies)
// refuses a fraction itself ("whole number"), so 5,5 never reaches the core
// as an unexpected error and 1,5 copies is never quietly rounded.
import { describe, expect, it } from "vitest";

const files = import.meta.glob(["./**/*.svelte"], { query: "?raw", import: "default", eager: true }) as Record<string, string>;

/** Every `use:numeric={{ … }}` options text whose value counts something. */
function countFields(): { file: string; opts: string }[] {
  const out: { file: string; opts: string }[] = [];
  for (const [file, src] of Object.entries(files)) {
    for (const m of src.matchAll(/use:numeric=\{\{([^]*?)\}\}/g)) {
      const value = /value:\s*([^,]+),/.exec(m[1])?.[1] ?? "";
      if (/\b(sides|segments|copies)\b/.test(value)) out.push({ file, opts: m[1] });
    }
  }
  return out;
}

describe("count fields take whole numbers only (audit r25 UI-2406)", () => {
  it("finds the count fields of the standard roof, round roof, tower, transform and dormers", () => {
    const where = new Set(countFields().map((f) => f.file.replace("./", "")));
    for (const f of ["editor/StandardRoofForm.svelte", "editor/RoundRoofForm.svelte", "editor/TowerDialog.svelte", "editor/TransformForm.svelte", "editor/DormerBar.svelte", "editor/DormerDialog.svelte", "editor/ArcForm.svelte"]) {
      expect(where, f).toContain(f);
    }
  });
  it("every one of them sets integer: true", () => {
    const missing = countFields().filter((f) => !/\binteger:\s*true\b/.test(f.opts));
    expect(missing.map((f) => `${f.file}: ${f.opts.trim().slice(0, 60)}`)).toEqual([]);
  });
});
