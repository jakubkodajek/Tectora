// Audit 2026-12-14 r3: wording of hints in all four languages.
import { describe, expect, it } from "vitest";
import { DICTS } from "./i18n.svelte";

describe("the draw bar's remove-point button names its keys (UX-204), as the toolbar writes them (r4 UX-305)", () => {
  // The keys come from keys.ts per platform, as the toolbar's: Ctrl+Z in
  // every language (no "Strg"), ⌘Z and ⌫ on a Mac without the PC keys.
  const back = { cs: "Backspace", sk: "Backspace", en: "Backspace", de: "Rücktaste" };
  for (const [l, b] of Object.entries(back)) {
    it(`in ${l}`, async () => {
      const { i18n, t } = await import("./i18n.svelte");
      const { drawCloseKeys, drawUndoKeys, shortcut } = await import("./keys");
      i18n.locale = l as typeof i18n.locale;
      const d = DICTS[l as keyof typeof DICTS] as Record<string, string>;
      const pc = t("draw.undoHint", { keys: drawUndoKeys(false) });
      expect(pc.startsWith(d["draw.undo"]), l).toBe(true);
      for (const k of [b, shortcut("Ctrl+Z", false)]) expect(pc, `${l} ${k}`).toContain(k);
      expect(pc, l).not.toMatch(/Strg|⌘/);
      const mac = t("draw.undoHint", { keys: drawUndoKeys(true) });
      for (const k of ["⌫", shortcut("Ctrl+Z", true)]) expect(mac, `${l} mac ${k}`).toContain(k);
      expect(mac, l).not.toMatch(/Ctrl|Strg|Backspace|Rücktaste/);
      expect(t("draw.closeHint", { keys: drawCloseKeys(false) }), l).toContain("Ctrl+I");
      expect(t("draw.closeHint", { keys: drawCloseKeys(true) }), l).toMatch(/⌘I(?![\s\S]*Ctrl)/);
      i18n.locale = "cs";
    });
  }
});
