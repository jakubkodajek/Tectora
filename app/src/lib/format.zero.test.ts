import { describe, expect, it } from "vitest";
import { fileSize, m2, num, plain } from "./format";
import { i18n } from "./i18n.svelte";

describe("figures that round to zero (audit HUNTC-004)", () => {
  it("shows no minus sign for an area a hair below zero", () => {
    i18n.locale = "cs";
    expect(num(-0.0000209)).toBe("0,00");
    expect(m2(-0)).toBe("0,00 m²");
    expect(num(-0.02)).toBe("-0,02");
    expect(num(152.734)).toBe("152,73");
  });

  it("prints no minus sign for any number helper's value that rounds to zero (toolbar check U6)", () => {
    expect(plain(-0.00001, "cs-CZ")).toBe("0,00");
    expect(plain(-0, "de-DE")).toBe("0,00");
    expect(plain(-0.25, "en-GB")).toBe("-0.25");
    expect(fileSize(-0, "cs-CZ")).toBe("0 B");
  });

  it("shows a value that is not finite as missing, never as zero", () => {
    i18n.locale = "cs";
    for (const v of [-Infinity, Infinity, NaN]) {
      expect(num(v)).toBe("—");
      expect(plain(v, "cs-CZ")).toBe("—");
      expect(m2(v)).toBe("— m²");
    }
  });
});
