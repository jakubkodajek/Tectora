// Source scans of the roof check's component and its wiring in the editor
// (fix round 1 of roof-check, target/work/roof-check/fix-r1.md; contract in
// fix-r1-tests.md). The repo has no component harness for vitest; the
// behaviour itself is covered by app/e2e/roofcheck.e2e.ts. Register new
// code here instead of renaming it past the scan (lesson 2026-11-28).
import { describe, expect, it } from "vitest";

const sources = import.meta.glob(["./RoofCheck.svelte", "./Editor.svelte"], { query: "?raw", import: "default", eager: true }) as Record<string, string>;
const src = (f: string) => sources[f] ?? "";

describe("roof check failure details", () => {
  const view = src("./RoofCheck.svelte");

  it("shows the core's code of a roof that is not calculated in monospace (ERR-003)", () => {
    // The row of a `not_calculated` (and `calc_error`) item carries its
    // `detail` in a <code>, as the other error UI does.
    expect(view).toMatch(/<code[^>]*>\s*\{item\.detail\}\s*<\/code>/);
  });

  it("shows the detail of a failed check, not only its code (ERR-004)", () => {
    expect(view).toMatch(/check\.error\.detail/);
  });
});

describe("a row press selects the wall like a plan pick (UI-001)", () => {
  const editor = src("./Editor.svelte");

  /** The attribute value `{…}` that starts at `from` (the opening brace), braces balanced. */
  function braced(text: string, from: number): string {
    let depth = 0;
    for (let i = from; i < text.length; i++) {
      if (text[i] === "{") depth++;
      else if (text[i] === "}" && --depth === 0) return text.slice(from + 1, i);
    }
    return "";
  }

  it("routes the Results row's onselect through inputClosed() and selectItem(null)", () => {
    const tag = editor.indexOf("<Results ");
    expect(tag, "the Results element").toBeGreaterThan(-1);
    const at = editor.indexOf("onselect={", tag);
    expect(at, "its onselect").toBeGreaterThan(-1);
    const handler = braced(editor, at + "onselect=".length);
    // Either inline or through a named function of the editor.
    const named = handler.match(/^\s*([A-Za-z_$][\w$]*)\s*$/)?.[1];
    const fn = named ? editor.indexOf(`function ${named}(`) : -1;
    const body = named ? braced(editor, editor.indexOf("{", fn)) : handler;
    expect(body, handler).toContain("inputClosed()");
    expect(body, handler).toContain("selectItem(null)");
  });
});
