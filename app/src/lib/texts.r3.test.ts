// Audit 2026-12-14 r3: wording of hints in all four languages.
import { describe, expect, it } from "vitest";
import { DICTS } from "./i18n.svelte";

describe("the draw bar's remove-point button names its keys (UX-204)", () => {
  const keys = { cs: ["Backspace", "Ctrl+Z", "⌘Z"], sk: ["Backspace", "Ctrl+Z", "⌘Z"], en: ["Backspace", "Ctrl+Z", "⌘Z"], de: ["Rücktaste", "Strg+Z", "⌘Z"] };
  for (const [l, ks] of Object.entries(keys)) {
    it(`in ${l}`, () => {
      const d = DICTS[l as keyof typeof DICTS] as Record<string, string>;
      const hint = d["draw.undoHint"];
      expect(hint, l).toBeTruthy();
      expect(hint.startsWith(d["draw.undo"]), l).toBe(true);
      for (const k of ks) expect(hint, `${l} ${k}`).toContain(k);
    });
  }
});
