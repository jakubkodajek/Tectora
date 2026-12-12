// Review ERR-003: an outside save while the Delete building question is
// open put objects onto the building; Yes deleted them unasked. The editor
// compares what the core's delete removes with what the question named
// (`named` / `sameNamed`) and asks again when they differ.
import { describe, expect, it } from "vitest";
import { deleteQuestion, named, sameNamed } from "./deletion";
import { deletePartQuestion } from "./errors";
import { DICTS, i18n, t } from "./i18n.svelte";

const none = { towers: [], dormers: [], chimneys: [], windows: [], roof_openings: [] };

describe("what the Delete building question named against what the delete removes (review ERR-003)", () => {
  it("differs when an outside save put two chimneys onto the building while the question named none", () => {
    expect(sameNamed(named(none), named({ ...none, chimneys: [1, 2] }))).toBe(false);
  });

  it("differs by any kind's count and by the towers' names", () => {
    const asked = named({ ...none, dormers: [0], windows: [1], towers: [0] }, { towers: [{ label: "Zvonice" }] } as any);
    expect(sameNamed(asked, named({ ...none, dormers: [0], windows: [1], towers: [0] }, { towers: [{ label: "Zvonice" }] } as any))).toBe(true);
    expect(sameNamed(asked, named({ ...none, dormers: [0, 1], windows: [1], towers: [0] }, { towers: [{ label: "Zvonice" }] } as any))).toBe(false);
    expect(sameNamed(asked, named({ ...none, dormers: [0], windows: [], towers: [0] }, { towers: [{ label: "Zvonice" }] } as any))).toBe(false);
    expect(sameNamed(asked, named({ ...none, dormers: [0], windows: [1], roof_openings: [0], towers: [0] }, { towers: [{ label: "Zvonice" }] } as any))).toBe(false);
    expect(sameNamed(asked, named({ ...none, dormers: [0], windows: [1], towers: [0] }, { towers: [{ label: "Lucerna" }] } as any))).toBe(false);
  });

  it("is the same when only the objects' indices moved (an object added elsewhere in the job)", () => {
    expect(sameNamed(named({ ...none, chimneys: [0] }), named({ ...none, chimneys: [3] }))).toBe(true);
  });
});

describe("the question notes a job too complex to calculate (objects judged by the plan)", () => {
  it("adds the note in every language, and only then", () => {
    for (const loc of ["cs", "sk", "en", "de"] as const) {
      i18n.locale = loc;
      expect((DICTS[loc] as Record<string, string>)["editor.objectsByPlan"], loc).toBeTruthy();
      const r = { ...none, chimneys: [0] };
      expect(deleteQuestion("Garáž", r, false)).toBe(deletePartQuestion("Garáž", r));
      expect(deleteQuestion("Garáž", r, true)).toBe(`${deletePartQuestion("Garáž", r)}\n\n${t("editor.objectsByPlan")}`);
    }
    i18n.locale = "cs";
  });
});
