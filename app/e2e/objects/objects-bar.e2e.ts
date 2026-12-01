// The object bar's fields (review 2026-11-28): UI-001 the size fields show
// every digit, UI-004 a refused distance is not marked after later accepted
// edits, TEST-006 the placement warning toast is taken back by Undo.
import type { Locator, Page } from "@playwright/test";
import { bar, clickPlan, openEditor, setField, tool } from "../support/editor";
import { bridge, createExample, expect, loadProject, test, waitForProject, writeOldJob } from "../support/fixtures";
import { cs } from "../support/i18n";

const sq = (x: number, y: number) => ({ corners: [{ x, y }, { x: x + 0.6, y }, { x: x + 0.6, y: y + 0.6 }, { x, y: y + 0.6 }], height: 6.5 });

/** Width the text of `input` needs minus the width its box leaves for it, px (> 0: cut off). */
async function cutOff(input: Locator) {
  return input.evaluate((el: HTMLInputElement) => {
    const cs = getComputedStyle(el);
    const c = document.createElement("canvas").getContext("2d")!;
    c.font = `${cs.fontStyle} ${cs.fontWeight} ${cs.fontSize} ${cs.fontFamily}`;
    const need = c.measureText(el.value).width;
    // The border box, whatever `box-sizing` and `clientWidth` do with the padding.
    const room = el.getBoundingClientRect().width - parseFloat(cs.borderLeftWidth) - parseFloat(cs.borderRightWidth) - parseFloat(cs.paddingLeft) - parseFloat(cs.paddingRight);
    return { over: need - room, need, room, cw: el.clientWidth, pl: cs.paddingLeft, pr: cs.paddingRight };
  });
}

test.describe("object bar fields", () => {
  for (const [w, h] of [[600, 420], [1024, 700], [1360, 860]]) {
    for (const locale of ["cs", "de"] as const) {
      test(`a roof window's size fields show 0,78 x 1,18 whole at ${w}x${h} (${locale}) (UI-001)`, async ({ app, page }) => {
        const id = await createExample("gable", `Okno ${w} ${locale}`);
        const p = await loadProject(id);
        p.windows = [{ x: 3, y: 1.5, width: 0.78, height: 1.18 }];
        await bridge("save_project", { id, project: p });
        await page.setViewportSize({ width: w, height: h });
        await app.open({ locale });
        await app.openJob(`Okno ${w} ${locale}`);
        await clickPlan(page, 3.4, 2.2);
        const ob = page.getByRole("toolbar").filter({ has: page.getByTestId("object-more") });
        await expect(ob).toBeVisible();
        const inputs = ob.locator(".fields input");
        await expect(inputs.first()).toBeVisible();
        const n = await inputs.count();
        expect(n).toBeGreaterThanOrEqual(2);
        for (let i = 0; i < n; i++) {
          const v = await inputs.nth(i).inputValue();
          const m = await cutOff(inputs.nth(i));
          expect(m.over, `field ${i} "${v}" ${JSON.stringify(m)}`).toBeLessThanOrEqual(0);
        }
        // TECTORA_SHOTS=<folder>/ keeps a picture of the bar (fix evidence).
        if (process.env.TECTORA_SHOTS && locale === "cs") await page.screenshot({ path: `${process.env.TECTORA_SHOTS}fix-ui001-${w}x${h}.png` });
      });
    }
  }

  test("a refused distance loses its mark when another value of the object is stored (UI-004)", async ({ app, page }) => {
    const id = await createExample("gable", "Rudá vzdálenost");
    const p = await loadProject(id);
    p.chimneys = [sq(8, 5.5)];
    await bridge("save_project", { id, project: p });
    await openEditor(app, "Rudá vzdálenost");
    await clickPlan(page, 8.3, 5.8);
    const ob = bar(page, "opening.chimney");
    const eave = ob.getByTestId("place-eave");
    const before = await eave.inputValue();
    await setField(eave, "99");
    await expect(eave).toHaveAttribute("aria-invalid", "true");
    await expect(eave).toHaveValue(before);
    await setField(ob.getByTestId("place-left"), "4");
    await waitForProject(id, (p) => JSON.stringify(p.chimneys[0].corners) !== JSON.stringify(sq(8, 5.5).corners));
    await expect(eave).not.toHaveAttribute("aria-invalid", "true");
  });
});

// TEST-006: a placement the rule does not judge (another building has no roof)
// still gets the warning toast, and Undo takes it back; job already holds an
// object off the roof, written as an old job.
test.describe("placement warning toast", () => {
  async function twoBuildings(name: string) {
    const id = await createExample("gable", name);
    const p = await loadProject(id);
    const b = structuredClone(p.parts[0]);
    b.name = "B";
    const pts = [[40, 0], [46, 0], [46, 6], [40, 6]];
    b.edges.forEach((e: { start: { x: number; y: number }; pitch_deg: number }, i: number) => {
      e.start = { x: pts[i][0], y: pts[i][1] };
      e.pitch_deg = 90;
    });
    p.parts.push(b);
    p.chimneys = [sq(12.2, 5.5)];
    writeOldJob(id, p);
    return id;
  }
  const warned = (page: Page, key: string) => page.locator(".stack .toast").filter({ hasText: cs(key, { n: 2 }) });

  for (const [toolKey, list, warnKey] of [
    ["tool.chimney", "chimneys", "res.warn.chimney_off_roof"],
    ["tool.hole", "roof_openings", "res.warn.opening_off_roof"],
  ] as const) {
    test(`${list}: the warning of a placement is taken back by Undo`, async ({ app, page }) => {
      const id = await twoBuildings(`Varování ${list}`);
      await openEditor(app, `Varování ${list}`);
      await tool(page, toolKey).click();
      await clickPlan(page, 6, -5);
      await waitForProject(id, (p) => (p[list] ?? []).length === (list === "chimneys" ? 2 : 1));
      // The chimney in the old file is no. 1; the new chimney is no. 2, the opening no. 1.
      const key = list === "chimneys" ? warned(page, warnKey) : page.locator(".stack .toast").filter({ hasText: cs(warnKey, { n: 1 }) });
      await expect(key).toHaveCount(1);
      await page.locator("body").press("ControlOrMeta+z");
      await expect(key).toHaveCount(0, { timeout: 2500 });
      await waitForProject(id, (p) => (p[list] ?? []).length === (list === "chimneys" ? 1 : 0));
    });
  }
});
