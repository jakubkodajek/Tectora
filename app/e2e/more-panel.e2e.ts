// The wall bar's More panel in captioned groups (PR #64 review): stepping
// walls keeps the plan still and the focused field the same, also when one
// wall has pitch breaks and the other does not, and a double click on a wall
// still inserts a corner while More is open.
import { bar, plan, selectWall } from "./editor";
import { bridge, createExample, expect, loadProject, test, waitForProject } from "./fixtures";
import { cs, tr } from "./i18n";

test("PageDown from Length lands in Length on a wall with pitch breaks (UI-001)", async ({ app, page }) => {
  const id = await createExample("hip", "Zlomy");
  const p = await loadProject(id);
  p.parts[0].edges[1].breaks = [
    { height: 4.5, pitch_deg: 30 },
    { height: 5.5, pitch_deg: 20 },
  ];
  await bridge("save_project", { id, project: p });
  await app.open({ prefs: { wallMore: true } });
  await app.openJob("Zlomy");
  await selectWall(page, 0);
  const def = bar(page, "def.title");
  const which = def.locator(".which strong");
  const length = def.getByLabel(cs("edge.length"));
  await length.focus();
  await length.press("PageDown");
  await expect(which).toHaveText(cs("def.wall", { n: 2 }));
  await expect(length).toBeFocused();
  await length.press("PageDown");
  await expect(which).toHaveText(cs("def.wall", { n: 3 }));
  await expect(length).toBeFocused();
  expect((await waitForProject(id, (q) => q.parts[0].edges[1].breaks?.length === 2)).parts[0].edges[1].breaks![0].height).toBe(4.5);
});

for (const [w, h, locale] of [
  [1360, 860, "de"],
  [960, 1040, "cs"],
] as const) {
  test(`stepping from an eave to a gable wall with More open keeps the plan still at ${w}x${h} ${locale} (UI-003)`, async ({ app, page }) => {
    await page.setViewportSize({ width: w, height: h });
    const id = await createExample("gable", "Skok");
    const p = await loadProject(id);
    p.parts[0].edges[0].breaks = [
      { height: 4.5, pitch_deg: 30 },
      { height: 5.5, pitch_deg: 20 },
      { height: 6.0, pitch_deg: 15 },
    ];
    await bridge("save_project", { id, project: p });
    await app.open({ locale, prefs: { wallMore: true } });
    await app.openJob("Skok");
    await expect(plan(page)).toBeVisible();
    const views = page.locator("div.views.split, div.views:not([role])").first();
    const def = page.getByRole("toolbar", { name: tr(locale, "def.title") });
    const pick = async (n: number) => {
      await page.locator(".view .wrap > svg g.edge line.hit").nth(n).dispatchEvent("pointerdown", { button: 0 });
      await expect(def.locator(".which strong")).toHaveText(tr(locale, "def.wall", { n: n + 1 }));
    };
    await pick(0);
    await expect(page.locator("#def-more-row")).toBeVisible();
    const eave = (await views.boundingBox())!.height;
    for (const n of [1, 2, 3]) {
      await pick(n);
      expect(Math.abs((await views.boundingBox())!.height - eave), `wall ${n + 1}`).toBeLessThanOrEqual(1);
    }
    // Nothing in the panel lies below the window.
    const panel = (await page.locator("#def-more-row").boundingBox())!;
    expect(panel.y + panel.height).toBeLessThanOrEqual(h);
  });
}

test("with More open, a double click on a wall inserts a corner and the plan keeps its size (UI-002)", async ({ app, page }) => {
  const id = await createExample("hip", "Roh");
  await app.open({ prefs: { wallMore: true } });
  await app.openJob("Roh");
  await expect(plan(page)).toBeVisible();
  // The panel's room is kept while no wall is chosen: choosing one does not
  // change the plan's size.
  await expect(page.getByTestId("def-more-empty")).toBeVisible();
  const views = page.locator("div.views.split, div.views:not([role])").first();
  const h0 = (await views.boundingBox())!.height;
  await selectWall(page, 2);
  expect(Math.abs((await views.boundingBox())!.height - h0)).toBeLessThanOrEqual(1);
  await page.keyboard.press("Escape");
  const before = await loadProject(id);
  const a = (await page.locator("circle.vertex").nth(0).boundingBox())!;
  const b = (await page.locator("circle.vertex").nth(1).boundingBox())!;
  await page.mouse.dblclick((a.x + b.x) / 2 + a.width / 2, (a.y + b.y) / 2 + a.height / 2);
  const p = await waitForProject(id, (q) => q.parts[0].edges.length === 5);
  // The second press did nothing on the bar that grew under it.
  expect(p.parts[0].edges[0].pitch_deg).toBe(before.parts[0].edges[0].pitch_deg);
  expect(p.parts[0].edges[0].priority ?? 0).toBe(before.parts[0].edges[0].priority ?? 0);
  expect(app.errors).toEqual([]);
});

/** The More panel's strips that scroll sideways because their content does not fit, with their widths. */
async function stripsOverflow(page: import("@playwright/test").Page): Promise<string[]> {
  const strips = page.locator('#def-more-row [data-testid="def-more-scroll"], #def-more-row [data-testid="def-more-rest"]');
  await expect(strips.first()).toBeVisible();
  return strips.evaluateAll((els) =>
    els.filter((el) => el.scrollWidth > el.clientWidth).map((el) => `${el.getAttribute("data-testid")} ${el.scrollWidth}/${el.clientWidth}`),
  );
}

// Review UI-001: at the reference size and at 1440x900, in every language,
// the panel's rows fit an eave wall and a gable wall without scrolling
// sideways: the "to all" buttons were cut with no sign of more.
for (const [w, h] of [
  [1360, 860],
  [1440, 900],
] as const) {
  for (const locale of ["cs", "sk", "en", "de"] as const) {
    test(`More panel at ${w}x${h} ${locale}: an eave and a gable wall fit without scrolling sideways (review UI-001)`, async ({ app, page }) => {
      await page.setViewportSize({ width: w, height: h });
      await createExample("gable", "Pruh");
      await app.open({ locale, prefs: { wallMore: true } });
      await app.openJob("Pruh");
      const def = page.getByRole("toolbar", { name: tr(locale, "def.title") });
      for (const n of [1, 0]) {
        await page.locator(".view .wrap > svg g.edge line.hit").nth(n).dispatchEvent("pointerdown", { button: 0 });
        await expect(def.locator(".which strong")).toHaveText(tr(locale, "def.wall", { n: n + 1 }));
        expect(await stripsOverflow(page), `${locale} wall ${n + 1}`).toEqual([]);
      }
      // The eave wall's last "to all" button is whole and is what a click at its centre hits.
      const last = def.getByRole("button", { name: tr(locale, "edge.materialAll"), exact: true });
      const b = (await last.boundingBox())!;
      const hit = await page.evaluate(([x, y]) => document.elementFromPoint(x, y)?.closest("button")?.textContent?.trim() ?? "", [b.x + b.width / 2, b.y + b.height / 2]);
      expect(hit).toBe(tr(locale, "edge.materialAll"));
      expect(app.errors).toEqual([]);
    });
  }
}

// Audit r24 UI-2301 / UI-2302 (TEST-2307): at the reference size, in every
// language, an eave wall's More panel fits without scrolling sideways, and
// with two pitch breaks (a mansard wall) Delete corner stays in view.
for (const locale of ["cs", "sk", "en", "de"] as const) {
  test(`More panel at 1360x860 ${locale}: an eave wall fits, and Delete corner stays in view with two breaks (UI-2301, UI-2302)`, async ({ app, page }) => {
    await page.setViewportSize({ width: 1360, height: 860 });
    const id = await createExample("hip", "Panel");
    const p = await loadProject(id);
    p.parts[0].edges[1].breaks = [
      { height: 4.5, pitch_deg: 30 },
      { height: 5.5, pitch_deg: 20 },
    ];
    await bridge("save_project", { id, project: p });
    await app.open({ locale, prefs: { wallMore: true } });
    await app.openJob("Panel");
    const def = page.getByRole("toolbar", { name: tr(locale, "def.title") });
    const pick = async (n: number) => {
      await page.locator(".view .wrap > svg g.edge line.hit").nth(n).dispatchEvent("pointerdown", { button: 0 });
      await expect(def.locator(".which strong")).toHaveText(tr(locale, "def.wall", { n: n + 1 }));
    };
    const panel = page.locator("#def-more-row");
    await pick(0);
    await expect(panel).toBeVisible();
    // The strips inside the panel scroll sideways, not the panel: measure them (review UI-001, TEST-009).
    expect(await stripsOverflow(page), `${locale} eave wall`).toEqual([]);
    await pick(1);
    const del = def.getByRole("button", { name: tr(locale, "edge.deleteVertex"), exact: true });
    await expect(del).toBeVisible();
    const inView = async () => {
      const box = (await panel.boundingBox())!;
      const b = (await del.boundingBox())!;
      return b.x >= box.x - 0.5 && b.x + b.width <= box.x + box.width + 0.5;
    };
    expect(await inView(), "Delete corner in the panel's view").toBe(true);
    // Scrolled to either end, Delete stays in view and is what a click hits.
    for (const end of [0, 1e6]) {
      await panel.evaluate((el, x) => (el.scrollLeft = x), end);
      expect(await inView(), `scrolled to ${end}`).toBe(true);
      const b = (await del.boundingBox())!;
      const hit = await page.evaluate(([x, y]) => document.elementFromPoint(x, y)?.closest("button")?.textContent?.trim() ?? "", [b.x + b.width / 2, b.y + b.height / 2]);
      expect(hit).toContain(tr(locale, "edge.deleteVertex"));
    }
    expect(app.errors).toEqual([]);
  });
}
