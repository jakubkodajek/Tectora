// The review of an outside tower edit lists what changed (audit UX-008).
import { describe, expect, it } from "vitest";
import { i18n } from "../i18n/index.svelte";
import { towerDetails } from "./changes";
import type { Change, Tower } from "../core/types";

const base: Tower = { center: { x: 4, y: 2 }, width: 3, base_height: 9.78, tiers: [{ rise: 2, top_width: 1 }, { rise: 0.9, top_width: 0 }] };

describe("tower change details", () => {
  it("names each changed field and tier with before and after", () => {
    i18n.locale = "en";
    const after: Tower = { ...base, base_height: 9, tiers: [base.tiers[0], { rise: 1.4, top_width: 0 }] };
    const c = { field: "tower", item: 0, kind: "modified", before: base, after } as unknown as Change;
    const d = towerDetails(c, null);
    expect(d.some((x) => x.includes("9.78 m → 9.00 m"))).toBe(true);
    expect(d.some((x) => x === "Tier 2, Rise: 0.90 m → 1.40 m")).toBe(true);
    expect(d).toHaveLength(2);
  });

  it("nothing for other changes or values of the wrong type", () => {
    expect(towerDetails({ field: "tower", item: 0, kind: "added", after: base } as unknown as Change, null)).toEqual([]);
    expect(towerDetails({ field: "tower", item: 0, kind: "modified", before: "x", after: 3 } as unknown as Change, null)).toEqual([]);
    expect(towerDetails({ field: "pitch_deg", edge: 0, before: 30, after: 40 } as unknown as Change, null)).toEqual([]);
  });

  it("lists every changed row, removed and added tiers first (UX-003)", () => {
    i18n.locale = "en";
    const before: Tower = { ...base, tiers: [1, 2, 3, 4].map((n) => ({ rise: n, top_width: n, bulge: n })) };
    const after: Tower = { ...base, label: "Bell", base_height: 8, width: 2, tiers: [{ rise: 9, top_width: 8, bulge: 1 }, { rise: 7, top_width: 6, bulge: 5 }] };
    const c = { field: "tower", item: 0, kind: "modified", before, after } as unknown as Change;
    const d = towerDetails(c, null);
    expect(d.length).toBeGreaterThan(6);
    expect(d.some((x) => /^Tier 3 removed|removed/i.test(x))).toBe(true);
    expect(d.some((x) => /more|další/.test(x))).toBe(false);
    const firstField = d.findIndex((x) => x.startsWith("Name"));
    const lastRemoved = d.map((x, i) => (/removed/i.test(x) ? i : -1)).reduce((a, b) => Math.max(a, b), -1);
    expect(lastRemoved).toBeLessThan(firstField < 0 ? 99 : firstField);
  });
});
