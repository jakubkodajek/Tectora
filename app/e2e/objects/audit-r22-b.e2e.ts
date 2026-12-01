// Audit round 22, half B: what the user sees of towers, objects and the
// editor's layout. Waits are on the saved file, a shown value or the
// state of a control; no sleeps.
import type { Page } from "@playwright/test";
import { bar, clickPlan, openEditor, setField } from "../support/editor";
import { bridge, createExample, expect, loadProject, noToast, test } from "../support/fixtures";
import { cs, tr } from "../support/i18n";

// TECTORA_SHOTS=<folder>/ saves a screenshot after each test (fix evidence).
test.afterEach(async ({ page }, info) => {
  const dir = process.env.TECTORA_SHOTS;
  if (!dir) return;
  const id = info.title.match(/(HUNT|UX|UI|MATH|TEST)-?\d*/)?.[0] ?? "r22";
  const n = info.title.replace(/[^a-z0-9]+/gi, "-").slice(0, 40);
  await page.screenshot({ path: `${dir}r22-${id}-${n}-${process.env.TECTORA_SHOTS_TAG ?? "after"}.png`, timeout: 10_000 }).catch(() => {});
});

const resultsTab = (page: Page) => page.locator("aside .tabs").getByRole("tab", { name: cs("dock.results") });

/** A gable 10 × 8 m, 30° front and 50° back, with a 1 × 1 m chimney centred on the ridge. */
async function chimneyOnMixedRidge(name: string) {
  const id = await createExample("gable", name);
  const p = await loadProject(id);
  const e = (x: number, y: number, pitch_deg: number) => ({ start: { x, y }, pitch_deg, eave_height: 3, overhang: 0 });
  p.parts[0].edges = [e(0, 0, 30), e(10, 0, 90), e(10, 8, 50), e(0, 8, 90)];
  const t = (d: number) => Math.tan((d * Math.PI) / 180);
  const ridge = (8 * t(50)) / (t(30) + t(50));
  p.chimneys = [{ corners: [{ x: 4.5, y: ridge - 0.5 }, { x: 5.5, y: ridge - 0.5 }, { x: 5.5, y: ridge + 0.5 }, { x: 4.5, y: ridge + 0.5 }], height: 8 }];
  p.windows = [];
  p.dormers = [];
  p.roof_openings = [];
  await bridge("save_project", { id, project: p });
  return { id, ridge };
}

test("r22 MATH-2103: a chimney on a ridge of two pitches shows what the roof loses on both faces", async ({ app, page }) => {
  const { ridge } = await chimneyOnMixedRidge("R22 komin hreben");
  await openEditor(app, "R22 komin hreben");
  await clickPlan(page, 5, ridge);
  const ob = bar(page, "opening.chimney");
  const more = ob.getByTestId("object-more");
  if ((await more.getAttribute("aria-expanded")) === "false") await more.click();
  // 0.5 / cos 30° + 0.5 / cos 50° = 1.355 m², not 1 / cos of one face's pitch (1.15 or 1.56).
  await expect(ob.getByTestId("object-area")).toHaveText(cs("opening.slopeArea", { a: "1,36", p: "1,00" }));
});

test("r22 UI-2102: a refused distance in the object dialog raises no toast over its buttons, and OK takes a real click", async ({ app, page }) => {
  await page.setViewportSize({ width: 1360, height: 860 });
  const id = await createExample("gable", "R22 dialog OK");
  const p = await loadProject(id);
  p.chimneys = [{ corners: [{ x: 8, y: 5.5 }, { x: 8.6, y: 5.5 }, { x: 8.6, y: 6.1 }, { x: 8, y: 6.1 }], height: 6.5 }];
  await bridge("save_project", { id, project: p });
  await openEditor(app, "R22 dialog OK");
  await clickPlan(page, 8.3, 5.8);
  await bar(page, "opening.chimney").getByTestId("object-properties").click();
  const dlg = page.getByTestId("object-dialog");
  await expect(dlg).toBeVisible();
  const eave = dlg.getByTestId("place-eave");
  await setField(eave, "40");
  // Gate: the field is marked as refused, its reason on it.
  await expect(eave).toHaveAttribute("aria-invalid", "true");
  await noToast(page.locator(".toast.error"), 800, "a toast over the object dialog");
  const ok = page.getByTestId("object-dialog-ok");
  const box = (await ok.boundingBox())!;
  await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
  await expect(dlg).toHaveCount(0);
  expect((await loadProject(id)).chimneys[0].corners[0]).toEqual({ x: 8, y: 5.5 });
});

test("r22 UI-2101: a pinned line's details stay within the plan view at 600 × 420 in German and cover no wall bar control", async ({ app, page }) => {
  await page.setViewportSize({ width: 600, height: 420 });
  await createExample("hip", "R22 linie");
  await app.open({ locale: "de" });
  await app.openJob("R22 linie");
  // The wall bar first, then pin a hip (the line with the largest box) with the real mouse.
  await page.locator(".view .wrap > svg g.edge line.hit").nth(0).dispatchEvent("pointerdown", { button: 0 });
  await expect(page.getByRole("toolbar", { name: tr("de", "def.title") }).locator(".which strong")).toHaveText(tr("de", "def.wall", { n: 1 }));
  const lines = page.locator(".view .wrap > svg line.line-hit");
  await expect(lines.first()).toBeAttached();
  let pick = 0;
  let best = 0;
  for (let i = 0; i < (await lines.count()); i++) {
    const x = await lines.nth(i).boundingBox();
    if (x && Math.min(x.width, x.height) > best) [best, pick] = [Math.min(x.width, x.height), i];
  }
  const lb = (await lines.nth(pick).boundingBox())!;
  await page.mouse.click(lb.x + lb.width / 2, lb.y + lb.height / 2);
  const info = page.locator("[data-testid=line-info].pinned");
  await expect(info).toHaveCount(1);
  await page.mouse.move(500, 410);
  const probe = await page.evaluate(() => {
    const out: string[] = [];
    for (const el of document.querySelectorAll(".editor .main button, .editor .main input, .editor .main select")) {
      if (el.closest("[data-testid=line-info]") || el.closest(".views")) continue;
      const r = el.getBoundingClientRect();
      if (!r.width || r.bottom < 0 || r.top > innerHeight) continue;
      const e = document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2);
      if (e && !el.contains(e) && e.closest("[data-testid=line-info]")) out.push((el.textContent?.trim() || el.getAttribute("aria-label") || el.tagName).slice(0, 20));
    }
    const box = document.querySelector("[data-testid=line-info]")!;
    const [li, view] = [box.getBoundingClientRect(), box.parentElement!.getBoundingClientRect()];
    return { covered: out, inside: li.bottom <= view.bottom + 0.5 && li.right <= view.right + 0.5 };
  });
  expect(probe).toEqual({ covered: [], inside: true });
});

test("r22 UI-2103: at 600 × 420 a job waiting for review keeps its name on one line", async ({ app, page, mcp }) => {
  await page.setViewportSize({ width: 600, height: 420 });
  const id = await createExample("hip", "Valbová do L");
  const r = await mcp.tryCall("set_tower", { id, summary: "Věž", preset: "pyramid", center: [6, 4], width: 2, base_height: 12 });
  expect(r.isError, r.text).toBe(false);
  await app.open({ locale: "cs", prefs: { libraryView: "list", followAi: false } });
  const row = page.locator("tbody tr", { hasText: "Valbová do L" });
  await expect(row.getByTestId("review-mark")).toBeVisible();
  const name = row.locator("td strong").first();
  const lineHeight = await name.evaluate((el) => parseFloat(getComputedStyle(el).lineHeight) || parseFloat(getComputedStyle(el).fontSize) * 1.4);
  const b = (await name.boundingBox())!;
  expect(b.height, "one line").toBeLessThan(lineHeight * 1.6);
});

test("r22 HUNT-2102: a long tower label does not push the Results figures out of the panel", async ({ app, page, mcp }) => {
  await page.setViewportSize({ width: 1360, height: 860 });
  const id = await createExample("hip", "R22 dlouhy nazev");
  const r = await mcp.tryCall("set_tower", { id, summary: "Věž", preset: "pyramid", center: [6, 4], width: 2, base_height: 12, label: "W".repeat(80) });
  expect(r.isError, r.text).toBe(false);
  await app.open({ prefs: { followAi: false } });
  await app.openJob("R22 dlouhy nazev");
  await resultsTab(page).click();
  const dock = page.locator("aside").first();
  await expect(page.getByTestId("res-tower")).toHaveCount(1);
  await expect
    .poll(async () => {
      const d = (await dock.boundingBox())!;
      const out: string[] = [];
      for (const v of await page.locator(".results td.v").all()) {
        if (!(await v.isVisible())) continue;
        const b = (await v.boundingBox())!;
        if (b.x + b.width > d.x + d.width + 0.5) out.push((await v.textContent()) ?? "");
      }
      return out;
    })
    .toEqual([]);
});
