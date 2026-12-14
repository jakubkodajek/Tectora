// Audit 2026-12-14 r4: wording of notices in all four languages.
import { describe, expect, it } from "vitest";
import { DICTS, i18n } from "./i18n.svelte";
import { warningText } from "./results";
import { lineName } from "./linecodes";
import type { RoofWarning } from "./types";

const LOCALES = Object.keys(DICTS) as (keyof typeof DICTS)[];
const each = (f: (l: keyof typeof DICTS) => void) => {
  for (const l of LOCALES) {
    i18n.locale = l;
    f(l);
  }
  i18n.locale = "cs";
};

describe("a ridge the join booked as shed tops (ERR-402, UX-304)", () => {
  const w: RoofWarning = { kind: "join_corrected", value: 0, recoded: "F" };
  const shed = { cs: "pultové hrany", sk: "pultové hrany", en: "shed top edges", de: "Pultabschlüsse" };
  it("says the ridge is counted as a ridge, names the line, and gives no area", () =>
    each((l) => {
      const s = warningText(w);
      expect(s, l).toContain(`F (${lineName("F")})`);
      expect(s, l).toContain(shed[l]);
      expect(s, l).not.toMatch(/0[,.]00/);
      expect(s, l).not.toMatch(/okraje střechy|okraje strechy|roof edges|Dachränder/);
    }));
  it("names added edges by their line names too", () =>
    each((l) => {
      const s = warningText({ kind: "join_corrected", value: 1.5, code: "OL, WS" });
      expect(s, l).toContain(`OL (${lineName("OL")})`);
      expect(s, l).toContain(`WS (${lineName("WS")})`);
    }));
});

describe("a folder that cannot be opened (UI-403)", () => {
  it("is said as a folder, not as attached files, in every language", async () => {
    const { describeError } = await import("./errors");
    const { t } = await import("./i18n.svelte");
    each((l) => {
      expect(DICTS[l]["err.action.folder"], l).toBeTruthy();
      for (const code of ["not_writable", "io", "invalid_value"]) {
        const d = describeError({ code }, "folder");
        expect(d.title, `${l} ${code}`).toBe(t("err.action.folder"));
        expect(d.title, `${l} ${code}`).not.toBe(t("err.action.files"));
      }
    });
  });
});
