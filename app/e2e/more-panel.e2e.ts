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

test("with More open, choosing a wall keeps the plan's size, so a double click inserts a corner (UI-002)", async ({ app, page }) => {
  const id = await createExample("hip", "Roh");
  await app.open({ prefs: { wallMore: true } });
  await app.openJob("Roh");
  await expect(page.getByTestId("def-more-empty")).toBeVisible();
  const views = page.locator("div.views.split, div.views:not([role])").first();
  const before = (await views.boundingBox())!.height;
  await selectWall(page, 0);
  await expect(page.locator("#def-more-row")).toBeVisible();
  const real = (await page.locator("#def-more-row").boundingBox())!.height;
  expect(Math.abs((await views.boundingBox())!.height - before), `panel ${real}px`).toBeLessThanOrEqual(1);
  await page.keyboard.press("Escape");
  const a = (await page.locator("circle.vertex").nth(0).boundingBox())!;
  const b = (await page.locator("circle.vertex").nth(1).boundingBox())!;
  await page.mouse.dblclick((a.x + b.x) / 2 + a.width / 2, (a.y + b.y) / 2 + a.height / 2);
  await waitForProject(id, (p) => p.parts[0].edges.length === 5);
  expect(app.errors).toEqual([]);
});
