// Guards of the towers / arcs audit round 3 fixes in the editor's helpers:
// a refused tier pitch that no longer blocks OK (ERR-002, UX-003), whole
// counts (UI-007), the height refusal that names its tower (UX-001), the
// overhang's failed condition (tower_overhang), the tower limits of the
// calculation (ERR-003), towers blamed for any calculation error (errors
// To check 2) and an arc as one row of the AI tab (UX-006).
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { changedEdges, describeChanges, groupChanges } from "../review/changes";
import { describeCalcError, describeError, describeRefusal, refusalReason } from "../core/errors";
import { DICTS, i18n, numberLocale } from "../i18n/index.svelte";
import { formatNumber, numeric, type NumericOptions } from "./numeric.svelte";
import type { Change, Project } from "../core/types";

const f = (v: number) => formatNumber(v, numberLocale());
type Listener = (e: any) => void;

/** A stand-in input (the tests run without a DOM), as in numeric.field.test.ts. */
class FakeInput {
  value = "";
  title = "";
  disabled = false;
  readOnly = false;
  type = "";
  inputMode = "";
  autocomplete = "";
  spellcheck = true;
  dataset: Record<string, string> = {};
  classList = { add() {} };
  parentElement = null;
  style: Record<string, string> = {};
  private attrs = new Map<string, string>();
  private listeners = new Map<string, Listener[]>();
  addEventListener(type: string, fn: Listener) {
    this.listeners.set(type, [...(this.listeners.get(type) ?? []), fn]);
  }
  removeEventListener(type: string, fn: Listener) {
    this.listeners.set(type, (this.listeners.get(type) ?? []).filter((g) => g !== fn));
  }
  fire(type: string, e: Record<string, unknown> = {}) {
    for (const fn of this.listeners.get(type) ?? []) fn({ preventDefault() {}, stopPropagation() {}, ...e });
  }
  toggleAttribute(n: string, on: boolean) {
    if (on) this.attrs.set(n, "");
    else this.attrs.delete(n);
  }
  setAttribute(n: string, v: string) {
    this.attrs.set(n, v);
  }
  removeAttribute(n: string) {
    this.attrs.delete(n);
  }
  getAttribute(n: string) {
    return this.attrs.get(n) ?? null;
  }
  select() {}
  contains(n: unknown) {
    return n === this;
  }
  type_(text: string) {
    this.value = text;
    this.fire("input");
    this.fire("keydown", { key: "Enter" });
  }
}

const flush = () => new Promise((r) => setTimeout(r, 0));

beforeEach(() => {
  vi.stubGlobal(
    "MutationObserver",
    class {
      observe() {}
      disconnect() {}
    },
  );
  vi.stubGlobal("window", { addEventListener() {}, removeEventListener() {} });
});
afterEach(() => {
  vi.unstubAllGlobals();
});

describe("a pitch the core refuses later (ERR-002, UX-003)", () => {
  it("is told as a later refusal, and lifted once the tier's pitch changes from another field", async () => {
    const seen: [string | null, boolean | undefined][] = [];
    const input = new FakeInput();
    const opts = (value: number): NumericOptions => ({
      value,
      spinner: false,
      release: true,
      onchange: () => Promise.resolve("refused for this tier"),
      onvalidity: (why, later) => seen.push([why, later]),
    });
    const a = numeric(input as unknown as HTMLInputElement, opts(45));
    input.type_(f(95));
    await flush();
    await flush();
    // Shown again with the stored value and marked, as a later refusal: the dialog does not count it as typing.
    expect(input.value).toBe(f(45));
    expect(input.getAttribute("aria-invalid")).toBe("true");
    expect(seen.at(-1)).toEqual(["refused for this tier", true]);
    // The same value again (a re-render): still marked.
    a.update(opts(45));
    expect(input.getAttribute("aria-invalid")).toBe("true");
    // The rise typed in its own field gives the tier another pitch: the mark goes.
    a.update(opts(46.4));
    expect(input.getAttribute("aria-invalid")).toBeNull();
    expect(seen.at(-1)).toEqual([null, false]);
    a.destroy();
  });

  it("without `release` a later refusal stays until the field is typed again (UX-401 unchanged)", async () => {
    const input = new FakeInput();
    const opts = (value: number): NumericOptions => ({ value, spinner: false, onchange: () => Promise.resolve("no") });
    const a = numeric(input as unknown as HTMLInputElement, opts(45));
    input.type_(f(95));
    await flush();
    await flush();
    a.update(opts(46.4));
    expect(input.getAttribute("aria-invalid")).toBe("true");
    a.destroy();
  });
});

describe("a count field takes whole numbers only (UI-007)", () => {
  it("marks 4,5 while it is typed and does not send it", () => {
    i18n.locale = "cs";
    const sent: number[] = [];
    const input = new FakeInput();
    const a = numeric(input as unknown as HTMLInputElement, { value: null, integer: true, min: 2, max: 64, spinner: false, onchange: (v) => sent.push(v), onclear: () => {} });
    input.value = "4,5";
    input.fire("input");
    expect(input.getAttribute("aria-invalid")).toBe("true");
    expect(input.title).toBe(DICTS.cs["num.whole"]);
    input.fire("keydown", { key: "Enter" });
    expect(sent).toEqual([]);
    input.type_("5");
    expect(sent).toEqual([5]);
    a.destroy();
  });
});

describe("refusals that name a tower", () => {
  const project = { towers: [{ label: "Sanktusník" }] } as unknown as Project;

  it("a building height that would spoil a tower names the tower and the condition (UX-001)", () => {
    i18n.locale = "cs";
    const d = "the building's height would leave tower index 0 wrong: the overhang must be 0 to 10 m, its first tier must slope down outward from the shaft at 75° or less and its eave stay above the ground: the eave would be at -0.300 m, below the ground (tower_overhang)";
    const r = describeRefusal({ code: "refused", detail: d }, "height", project)!;
    expect(r.message).toContain("Sanktusník");
    expect(r.message).toContain("−0,3 m");
    expect(r.message).not.toBe(DICTS.cs["refuse.belowGround"]);
    // Without the job, by its number.
    expect(refusalReason(d)).toContain(DICTS.cs["tower.n"].replace("{n}", "1"));
  });

  it("an overhang refusal says which condition failed, in all four languages", () => {
    const d = "the overhang must be 0 to 10 m, its first tier must slope down outward from the shaft at 75° or less and its eave stay above the ground: the first tier starts at 80.5° at the shaft, steeper than 75°: give the tower a flatter first tier as its eave (tower_overhang)";
    for (const l of ["cs", "sk", "en", "de"] as const) {
      i18n.locale = l;
      const r = refusalReason(d);
      expect(r.startsWith(DICTS[l]["prob.tower_overhang"] + ": "), r).toBe(true);
      expect(r).toContain(l === "en" ? "80.5" : "80,5");
      expect(r).not.toMatch(/\(tower_/);
    }
  });

  it("the calculation over the tower limit names that limit, not the job's general limits (ERR-003)", () => {
    i18n.locale = "cs";
    const d = describeError({ code: "too_many", detail: "too many towers: 51 (at most 50) (tower_limit)" }, "calc");
    expect(d.message.toLowerCase()).toBe(DICTS.cs["prob.tower_limit"].toLowerCase() + ".");
    const k = describeError({ code: "too_many", detail: "too many tiers of all towers: 121 (at most 120) (tower_tiers_limit)" }, "calc");
    expect(k.message.toLowerCase()).toBe(DICTS.cs["prob.tower_tiers_limit"].toLowerCase() + ".");
  });

  it("a calculation error of any kind the core blames on a shaft names the tower (errors To check 2)", () => {
    i18n.locale = "cs";
    const p = { parts: [{ name: "Main", edges: [] }], towers: [{ label: "Zvonice" }] } as unknown as Project;
    const e = describeCalcError({ kind: "open_faces", message: "", towers: [0] } as never, p);
    expect(e.title).toContain("Zvonice");
    expect(e.title.startsWith(DICTS.cs["calc.err.open_faces"])).toBe(true);
    expect(e.hint).toContain(DICTS.cs["calc.hint.towersBlamed"]);
    // Without blamed towers nothing changes.
    expect(describeCalcError({ kind: "open_faces", message: "" } as never, p).title).toBe(DICTS.cs["calc.err.open_faces"]);
  });
});

describe("an arc in the AI review (UX-006)", () => {
  const edge = (kind: string, e: number) => ({ field: "edge", part: 0, edge: e, kind }) as unknown as Change;

  it("is one row in the AI tab that says it is an arc and names its walls", () => {
    i18n.locale = "cs";
    const rows = groupChanges([edge("added", 2), edge("added", 3), edge("added", 4), edge("removed", 2)], null);
    expect(rows).toHaveLength(1);
    expect(rows[0].text).toBe(DICTS.cs["chg.arcWalls"].replace("{from}", "3").replace("{to}", "5").replace("{a}", "3").replace("{r}", "1"));
    expect(rows[0].changes).toHaveLength(4);
    const flat = groupChanges([edge("removed", 13), edge("removed", 14), edge("removed", 15)], null);
    expect(flat[0].text).toBe(DICTS.cs["chg.arcStraightened"].replace("{n}", "13").replace("{r}", "3"));
    // The banner keeps its counts.
    expect(describeChanges([edge("removed", 13), edge("removed", 14), edge("removed", 15)], null)[0]).toBe(DICTS.cs["chg.cornersMany"].replace("{a}", "0").replace("{r}", "3"));
  });

  it("a straightened arc marks the wall that replaced it in the plan", () => {
    const p = { parts: [{ edges: Array.from({ length: 13 }, () => ({})) }] } as unknown as Project;
    const marked = changedEdges([edge("removed", 13), edge("removed", 14), edge("removed", 15)], p);
    expect([...marked].sort()).toEqual(["0:0", "0:12"]);
    const mid = changedEdges([edge("removed", 5), edge("removed", 6)], p);
    expect([...mid].sort()).toEqual(["0:4", "0:5"]);
  });
});
