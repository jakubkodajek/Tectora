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
