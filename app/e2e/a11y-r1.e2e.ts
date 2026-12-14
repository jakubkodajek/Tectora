// Review 2026-12-13 r1, UI-001 and UI-003: a visible keyboard focus in menus
// and on the language picker, and toggle and sort state said to assistive
// technology, not only by colour.
import type { Page } from "@playwright/test";
import { openEditor } from "./editor";
import { createExample, expect, test } from "./fixtures";
import { cs } from "./i18n";

/** The outline of the focused element: a visible ring, not `none` or 0 px. */
async function focusRing(page: Page) {
  return page.evaluate(() => {
    const el = document.activeElement as HTMLElement;
    const s = getComputedStyle(el);
    return { style: s.outlineStyle, width: parseFloat(s.outlineWidth), color: s.outlineColor, tag: el.tagName };
  });
}

test("UI-001: a menu item focused by keyboard shows a focus ring", async ({ app, page }) => {
  await createExample("hip", "Fokus menu");
  await openEditor(app, "Fokus menu");
  const box = (await page.locator(".view .wrap > svg g.edge line.hit").nth(1).boundingBox())!;
  await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2, { button: "right" });
  await expect(page.getByRole("menu")).toBeVisible();
  await page.keyboard.press("ArrowDown");
  const ring = await focusRing(page);
  expect(ring.tag).toBe("BUTTON");
  expect(ring.style).not.toBe("none");
  expect(ring.width).toBeGreaterThanOrEqual(2);
});

test("UI-001: the language picker shows a focus ring when reached by Tab", async ({ app, page }) => {
  await app.open();
  const select = page.locator("header label.lang select");
  await select.focus();
  // Keyboard focus: Shift+Tab and Tab back land on it the way a user does.
  await page.keyboard.press("Shift+Tab");
  await page.keyboard.press("Tab");
  await expect(select).toBeFocused();
  const ring = await focusRing(page);
  expect(ring.style).not.toBe("none");
  expect(ring.width).toBeGreaterThanOrEqual(2);
});

test("UI-003: library filters, view switch and sort headers say their state", async ({ app, page }) => {
  await createExample("gable", "Stav A");
  await app.open();
  const nav = page.locator(".layout nav");
  const all = nav.getByRole("button", { name: new RegExp(cs("lib.all")) });
  await expect(all).toHaveAttribute("aria-pressed", "true");
  const ai = nav.getByRole("button", { name: new RegExp(cs("lib.byAi")) });
  await expect(ai).toHaveAttribute("aria-pressed", "false");
  await ai.click();
  await expect(ai).toHaveAttribute("aria-pressed", "true");
  await expect(all).toHaveAttribute("aria-pressed", "false");
  await all.click();
  const list = page.getByRole("button", { name: cs("lib.list"), exact: true });
  const grid = page.getByRole("button", { name: cs("lib.grid"), exact: true });
  await list.click();
  await expect(list).toHaveAttribute("aria-pressed", "true");
  await expect(grid).toHaveAttribute("aria-pressed", "false");
  const modified = page.locator("thead th.c-mod");
  await expect(modified).toHaveAttribute("aria-sort", "descending");
  const name = page.locator("thead th.c-name");
  await expect(name).not.toHaveAttribute("aria-sort", /./);
  await name.getByRole("button").click();
  await expect(name).toHaveAttribute("aria-sort", "ascending");
  await expect(modified).not.toHaveAttribute("aria-sort", /./);
  // The example gallery of a new job says which example is chosen.
  await page.locator("header").getByRole("button", { name: cs("lib.new") }).click();
  const dlg = page.getByRole("dialog", { name: cs("new.title") });
  await dlg.getByRole("tab", { name: cs("new.example") }).click();
  const cards = dlg.locator("button.example");
  await cards.nth(1).click();
  await expect(cards.nth(1)).toHaveAttribute("aria-pressed", "true");
  await expect(cards.nth(0)).toHaveAttribute("aria-pressed", "false");
});

test("UI-003: the job's material name fields have a real label", async ({ app, page }) => {
  await createExample("gable", "Materiály");
  await openEditor(app, "Materiály");
  await page.locator("aside .tabs").getByRole("tab", { name: cs("dock.job") }).click();
  await expect(page.getByLabel(cs("job.materialName", { n: 1 }), { exact: true })).toBeVisible();
  await expect(page.getByLabel(cs("job.materialName", { n: 2 }), { exact: true })).toBeVisible();
});
