// Object edits while the core's off-roof answer is still out (review
// 2026-11-28 ERR-002, TEST-012): every box field of a chimney or roof
// opening waits for `object_off_roof`, so a second value typed meanwhile must
// land on the object as the first left it. Edge cases class 1 and 23.
import type { Page } from "@playwright/test";
import { bar, clickPlan, openEditor } from "../support/editor";
import { bridge, createExample, expect, loadProject, test, waitForProject } from "../support/fixtures";
import { cs } from "../support/i18n";
import { hold } from "../support/review";

const sq = (x: number, y: number) => ({ corners: [{ x, y }, { x: x + 0.6, y }, { x: x + 0.6, y: y + 0.6 }, { x, y: y + 0.6 }], height: 6.5 });
const kinds = [
  { key: "chimney", list: "chimneys", bar: "opening.chimney" },
  { key: "hole", list: "roof_openings", bar: "opening.hole" },
] as const;

/** The corner box of the first object of a list, as the fields show it. */
const boxOf = (p: any, list: string) => {
  const c = p[list][0].corners;
  return { x: c[0].x, y: c[0].y, w: +(c[1].x - c[0].x).toFixed(3), d: +(c[3].y - c[0].y).toFixed(3) };
};

async function open(page: Page, app: any, list: string, name: string) {
  const id = await createExample("gable", name);
  const p = await loadProject(id);
  p[list] = [sq(8, 5.5)];
  await bridge("save_project", { id, project: p });
  await openEditor(app, name);
  await clickPlan(page, 8.3, 5.8);
  return id;
}

for (const k of kinds) {
  test.describe(`${k.key}: a second value typed while the off-roof answer is out`, () => {
    test("corner X, then corner Y: both land, no note", async ({ app, page }) => {
      const id = await open(page, app, k.list, `X dann Y ${k.key}`);
      const ob = bar(page, k.bar);
      await ob.getByTestId("object-more").click();
      const gate = await hold(page, "object_off_roof");
      const x = ob.getByLabel(cs("place.cornerX"));
      const y = ob.getByLabel(cs("place.cornerY"));
      await x.fill("9");
      await x.press("Tab");
      await expect.poll(gate.held).toBeGreaterThan(0);
      await y.fill("5");
      await y.press("Tab");
      gate.release();
      const p = await waitForProject(id, (p) => boxOf(p, k.list).x === 9 && boxOf(p, k.list).y === 5);
      expect(boxOf(p, k.list)).toMatchObject({ x: 9, y: 5 });
      await expect(x).toHaveValue("9");
      await expect(y).toHaveValue("5");
      await app.saved();
      await expect(app.toasts()).toHaveCount(0);
    });

    test("corner X, then width: both land", async ({ app, page }) => {
      const id = await open(page, app, k.list, `X Breite ${k.key}`);
      const ob = bar(page, k.bar);
      await ob.getByTestId("object-more").click();
      const gate = await hold(page, "object_off_roof");
      const x = ob.getByLabel(cs("place.cornerX"));
      await x.fill("9");
      await x.press("Tab");
      await expect.poll(gate.held).toBeGreaterThan(0);
      const w = ob.getByLabel(cs("opening.width"));
      await w.fill("0,8");
      await w.press("Tab");
      gate.release();
      const p = await waitForProject(id, (p) => boxOf(p, k.list).x === 9 && boxOf(p, k.list).w === 0.8);
      expect(boxOf(p, k.list)).toMatchObject({ x: 9, w: 0.8 });
      await app.saved();
      await expect(app.toasts()).toHaveCount(0);
    });

    test("width, then rotation: both land", async ({ app, page }) => {
      const id = await open(page, app, k.list, `Breite Drehung ${k.key}`);
      const ob = bar(page, k.bar);
      await ob.getByTestId("object-more").click();
      const gate = await hold(page, "object_off_roof");
      const w = ob.getByLabel(cs("opening.width"));
      await w.fill("0,8");
      await w.press("Tab");
      await expect.poll(gate.held).toBeGreaterThan(0);
      const r = ob.getByLabel(cs("opening.rotation"));
      await r.fill("10");
      await r.press("Tab");
      gate.release();
      const p = await waitForProject(id, (p) => {
        const c = p[k.list][0].corners;
        return Math.abs(c[1].x - c[0].x) > 0.7 && Math.abs(c[1].y - c[0].y) > 0.05;
      });
      const c = p[k.list][0].corners;
      expect(Math.hypot(c[1].x - c[0].x, c[1].y - c[0].y)).toBeCloseTo(0.8, 2);
      expect((Math.atan2(c[1].y - c[0].y, c[1].x - c[0].x) * 180) / Math.PI).toBeCloseTo(10, 1);
      await app.saved();
      await expect(app.toasts()).toHaveCount(0);
    });
  });
}
