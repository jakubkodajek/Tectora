import { describe, expect, it } from "vitest";
import { plain } from "./format";

describe("plain (intermediate values in the calculation breakdown, UX-014)", () => {
  it("drops single-precision noise", () => {
    expect(plain(58.499997, "de-DE")).toBe("58,50");
    expect(plain(3.875, "cs-CZ")).toBe("3,875");
    expect(plain(3.875000001, "en-GB")).toBe("3.875");
  });

  it("keeps real decimals up to four and at least two", () => {
    expect(plain(12.34567, "en-GB")).toBe("12.3457");
    expect(plain(12, "cs-CZ")).toBe("12,00");
    expect(plain(-0, "cs-CZ")).toBe("0,00");
  });
});

describe("library card figures still being calculated (ARCH-001)", () => {
  it("shows an ellipsis instead of 0,00 m² while the figures are pending", async () => {
    const { cardArea, m2 } = await import("./format");
    expect(cardArea({ roof_area: 0, figures_pending: true })).toBe("…");
    expect(cardArea({ roof_area: 12.5 })).toBe(m2(12.5));
  });

  it("asks again with growing pauses and gives up after eight tries", async () => {
    const { pendingRetryMs } = await import("./format");
    expect(pendingRetryMs(false, 0)).toBeNull();
    expect([0, 1, 2, 5].map((n) => pendingRetryMs(true, n))).toEqual([1000, 2000, 4000, 30000]);
    expect(pendingRetryMs(true, 8)).toBeNull();
  });
});

describe("library card of a roof the core refused (ERRU-005)", () => {
  it("shows a dash, not 0,00 m², when no building has a roof", async () => {
    const { cardArea, cardAreaNote, cardRoof } = await import("./format");
    const p = { roof_area: 0, parts: 1, parts_failed: 1 };
    expect(cardRoof(p)).toBe("none");
    expect(cardArea(p)).toBe("—");
    expect(cardAreaNote(p)).toBeTruthy();
  });

  it("marks a job where some buildings have no roof as partly calculated", async () => {
    const { cardArea, cardAreaNote, cardRoof, m2 } = await import("./format");
    const p = { roof_area: 60.67, parts: 2, parts_failed: 1 };
    expect(cardRoof(p)).toBe("partial");
    expect(cardArea(p)).toBe(m2(60.67));
    expect(cardAreaNote(p)).toBeTruthy();
  });

  it("counts hand-drawn faces as a roof when every building is without one (ERR-202)", async () => {
    const { cardArea, cardRoof, m2 } = await import("./format");
    const p = { roof_area: 23.09, parts: 1, parts_failed: 1, faces: 1 };
    expect(cardRoof(p)).toBe("partial");
    expect(cardArea(p)).toBe(m2(23.09));
    expect(cardArea({ roof_area: 23.09, parts: 0, parts_failed: 0, faces: 1 })).toBe(m2(23.09));
  });

  it("marks a job with an uncalculated tower as partly calculated (owner decision 7, round 22)", async () => {
    const { cardArea, cardAreaNote, cardRoof, m2 } = await import("./format");
    const { t } = await import("./i18n.svelte");
    const p = { roof_area: 142.83, parts: 1, parts_failed: 0, faces: 1, towers_failed: 1 };
    expect(cardRoof(p)).toBe("partial");
    expect(cardArea(p)).toBe(m2(142.83));
    expect(cardAreaNote(p)).toBe(t("lib.areaTowerPartial", { n: 1 }));
    expect(cardRoof({ ...p, towers_failed: 0 })).toBe("ok");
  });

  it("leaves a complete roof unmarked", async () => {
    const { cardAreaNote, cardRoof } = await import("./format");
    expect(cardRoof({ roof_area: 12, parts: 1, parts_failed: 0 })).toBe("ok");
    expect(cardAreaNote({ roof_area: 12, parts: 1, parts_failed: 0 })).toBeUndefined();
  });
});

describe("library card of a job too complex to calculate (ARCH-102)", () => {
  it("says the job is too complex instead of only not calculated", async () => {
    const { cardArea, cardAreaNote, cardRoof } = await import("./format");
    const { t } = await import("./i18n.svelte");
    const p = { roof_area: 0, parts: 50, parts_failed: 50, too_complex: true };
    expect(cardRoof(p)).toBe("none");
    expect(cardArea(p)).toBe("—");
    expect(cardAreaNote(p)).toBe(t("err.too_complex"));
    expect(cardAreaNote({ roof_area: 0, parts: 1, parts_failed: 1 })).not.toBe(t("err.too_complex"));
  });

  it("shows no area for a too-complex or refused job with a hand-drawn face (TEST-301)", async () => {
    const { cardArea, cardAreaNote, cardRoof } = await import("./format");
    const { t } = await import("./i18n.svelte");
    const p = { roof_area: 0, parts: 50, parts_failed: 50, faces: 1, too_complex: true };
    expect(cardRoof(p)).toBe("none");
    expect(cardArea(p)).toBe("—");
    expect(cardAreaNote(p)).toBe(t("err.too_complex"));
    const r = { roof_area: 0, parts: 0, parts_failed: 0, faces: 1, refused: true };
    expect(cardRoof(r)).toBe("none");
    expect(cardArea(r)).toBe("—");
  });
});

describe("attachment sizes follow the UI language (UI-010)", () => {
  it("uses the locale's decimal separator", async () => {
    const { fileSize } = await import("./format");
    expect(fileSize(1.5 * 1048576, "cs-CZ")).toBe("1,5 MB");
    expect(fileSize(1.5 * 1048576, "de-DE")).toBe("1,5 MB");
    expect(fileSize(1.5 * 1048576, "en-GB")).toBe("1.5 MB");
    expect(fileSize(152 * 1024, "sk-SK")).toBe("152 kB");
    expect(fileSize(512, "cs-CZ")).toBe("512 B");
    expect(fileSize(NaN, "cs-CZ")).toBe("—");
  });
});

describe("a library job with no building (UX-111)", () => {
  it("shows a dash and says there is no building yet, not 0,00 m²", async () => {
    const { cardArea, cardAreaNote, m2 } = await import("./format");
    const { t } = await import("./i18n.svelte");
    expect(cardArea({ roof_area: 0, parts: 0 })).toBe("—");
    expect(cardAreaNote({ roof_area: 0, parts: 0 })).toBe(t("res.empty"));
    // Hand-drawn faces only: no building, but an area.
    expect(cardArea({ roof_area: 12, parts: 0 })).toBe(m2(12));
  });
});

describe("figures round at halves as the core does (MATH-005 r1)", () => {
  it("rounds the binary value, as the CLI, MCP and export list: 1.005 is 1,00, not 1,01", async () => {
    const { i18n } = await import("./i18n.svelte");
    const { m2, m, num } = await import("./format");
    i18n.locale = "cs";
    // The core: (v * 100).round() / 100 on the binary value (1.00499…).
    expect(m2(1.005)).toBe("1,00 m²");
    expect(m2(0.285)).toBe("0,28 m²");
    // 2.675 * 100 is 267.5 in binary too: up, as the core rounds it.
    expect(m(2.675)).toBe("2,68 m");
    expect(num(-1.005)).toBe("-1,00");
    expect(m2(1.25)).toBe("1,25 m²");
    expect(m2(0.125)).toBe("0,13 m²");
    expect(num(-0.125)).toBe("-0,13");
  });
});

describe("roundTo (review r1 CODE-001)", () => {
  it("rounds any number of decimals by the core's rule", async () => {
    const { roundTo } = await import("./format");
    expect(roundTo(8.995, 2)).toBe(8.99);
    expect(roundTo(-0.125, 2)).toBe(-0.13);
    expect(roundTo(12.25, 1)).toBe(12.3);
    expect(roundTo(1e300, 12)).toBe(1e300);
    expect(Number.isNaN(roundTo(NaN, 2))).toBe(true);
  });
});

describe("a deduction shown in the breakdown (audit r3 UX-203)", () => {
  it("is left out when it rounds to zero at the digits shown", async () => {
    const { shownAboveZero } = await import("./format");
    expect(shownAboveZero(3.5e-7, 3)).toBe(false);
    expect(shownAboveZero(0.0004, 3)).toBe(false);
    expect(shownAboveZero(0.0005, 3)).toBe(true);
    expect(shownAboveZero(1.305, 3)).toBe(true);
    expect(shownAboveZero(0, 2)).toBe(false);
    expect(shownAboveZero(Number.NaN, 2)).toBe(false);
  });
});
