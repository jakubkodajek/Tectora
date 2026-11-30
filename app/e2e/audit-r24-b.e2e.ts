// Audit round 24, half B: Enter while drawing, long job texts in the library
// and the editor header, the More panel's rows, a stale Workings tab and
// Export preview, gable walls and their pitch breaks, and small layout fixes.
// Waits are on the saved file, a shown value, a held route or the state of a
// control; no sleeps.
import { clickPlan, openEditor } from "./editor";
import { createExample, expect, listProjects, loadProject, test, waitForProject, writeOldJob } from "./fixtures";
import { cs } from "./i18n";

// TECTORA_SHOTS=<folder>/ saves a screenshot after each test (fix evidence).
test.afterEach(async ({ page }, info) => {
  const dir = process.env.TECTORA_SHOTS;
  if (!dir) return;
  const id = info.title.match(/(HUNT|UX|UI|ERR|MATH|TEST|ARCH)-\d+/)?.[0] ?? "r24";
  const n = info.title.replace(/[^a-z0-9]+/gi, "-").slice(0, 40);
  await page.screenshot({ path: `${dir}r24-${id}-${n}-${process.env.TECTORA_SHOTS_TAG ?? "after"}.png`, timeout: 10_000 }).catch(() => {});
});

async function newDrawnJob(app: import("./fixtures").App) {
  const page = app.page;
  await app.open();
  await page.locator("header").getByRole("button", { name: cs("lib.new") }).click();
  const dlg = page.getByRole("dialog", { name: cs("new.title") });
  await dlg.getByLabel(cs("job.name")).fill("Kreslená");
  await dlg.getByRole("tab", { name: cs("new.draw") }).click();
  await dlg.getByRole("button", { name: cs("new.create") }).click();
  const draw = page.getByRole("toolbar", { name: cs("draw.title") });
  await expect(draw).toBeVisible();
  return { draw, id: (await listProjects())[0].id as string };
}

// ---- Enter while drawing (UX-2303, owner decision 4).

test.describe("Enter while drawing", () => {
  test("UX-2303: Enter in the angle field adds a typed wall, and closes when nothing was typed since", async ({ app, page }) => {
    const { draw, id } = await newDrawnJob(app);
    await clickPlan(page, 0, 0);
    const len = draw.getByLabel(cs("draw.length"));
    const angle = draw.getByTestId("draw-angle");
    for (const [l, a] of [["8,5", "0"], ["6", "90"], ["8,5", "180"]]) {
      await len.fill(l);
      await angle.fill(a);
      await angle.press("Enter");
    }
    await expect(draw).toContainText(cs("draw.points", { n: 4 }));
    // Nothing typed since the third wall: Enter closes, it adds no fourth 8,5 m wall.
    await angle.press("Enter");
    await expect(draw).toHaveCount(0);
    const p = await waitForProject(id, (p) => p.parts.length === 1);
    expect(p.parts[0].edges.map((e: any) => [e.start.x, e.start.y])).toEqual([
      [0, 0],
      [8.5, 0],
      [8.5, 6],
      [0, 6],
    ]);
  });

  test("UX-2303: Enter in the length field adds the typed wall, and closes when nothing was typed since", async ({ app, page }) => {
    const { draw, id } = await newDrawnJob(app);
    await clickPlan(page, 0, 0);
    const len = draw.getByLabel(cs("draw.length"));
    const angle = draw.getByTestId("draw-angle");
    for (const [l, a] of [["8", "0"], ["6", "90"], ["5", "180"]]) {
      await len.fill(l);
      await angle.fill(a);
      await angle.press("Enter");
    }
    await expect(draw).toContainText(cs("draw.points", { n: 4 }));
    // A length typed: Enter in the length field adds that wall (in the angle shown).
    await len.fill("3");
    await len.press("Enter");
    await expect(draw).toContainText(cs("draw.points", { n: 5 }));
    // Nothing typed since: Enter in the length field closes.
    await len.press("Enter");
    await expect(draw).toHaveCount(0);
    const p = await waitForProject(id, (p) => p.parts.length === 1);
    expect(p.parts[0].edges.map((e: any) => [e.start.x, e.start.y])).toEqual([
      [0, 0],
      [8, 0],
      [8, 6],
      [3, 6],
      [0, 6],
    ]);
  });
});

// ---- Long job texts (HUNT-2303, owner decision 5): cut on screen, whole in the file and the title.

test("HUNT-2303: a 500-character job number, customer and address do not push the library's columns out or run over the editor's header", async ({ app, page }) => {
  const id = await createExample("gable", "Dlouhé číslo");
  await createExample("hip", "Krátká");
  const number = "2026-" + "0".repeat(495);
  const customer = "Zákazník ".repeat(55).trim();
  const address = "Ulice ".repeat(80).trim();
  const p = await loadProject(id);
  p.job.number = number;
  p.job.customer = customer;
  p.job.address = address;
  writeOldJob(id, p);
  await app.open();
  const table = page.locator("table");
  await expect(table.getByText("Krátká")).toBeVisible();
  const row = table.locator("tbody tr", { hasText: "Dlouhé číslo" });
  await expect(row.locator(".c-number [title]")).toHaveAttribute("title", number);
  await expect(row.locator(".c-customer [title]")).toHaveAttribute("title", customer);
  await expect(row.locator(".c-name small")).toHaveAttribute("title", address);
  // No sideways scroll: every column of every job stays in view.
  const fit = await page.evaluate(() => {
    const t = document.querySelector("table")!;
    const box = t.parentElement!;
    let el: HTMLElement | null = box;
    while (el && getComputedStyle(el).overflowX !== "auto" && getComputedStyle(el).overflowX !== "scroll") el = el.parentElement;
    const scroller = el ?? document.scrollingElement!;
    return { sw: scroller.scrollWidth, cw: scroller.clientWidth, tw: t.getBoundingClientRect().width };
  });
  expect(fit.sw, JSON.stringify(fit)).toBeLessThanOrEqual(fit.cw);
  for (const col of ["c-status", "c-mod", "num"]) await expect(row.locator(`td.${col}`)).toBeInViewport();
  // The file keeps the whole text.
  expect((await loadProject(id)).job.number).toBe(number);

  await openEditor(app, "Dlouhé číslo");
  const badge = page.getByTestId("editor-jobno");
  await expect(badge).toHaveAttribute("title", number);
  const header = await page.evaluate(() => {
    const h = document.querySelector(".editor > header") as HTMLElement;
    const b = document.querySelector('[data-testid="editor-jobno"]')!.getBoundingClientRect();
    const ai = h.querySelector(".ai-pill")!.getBoundingClientRect();
    return { sw: h.scrollWidth, cw: h.clientWidth, badgeRight: b.right, aiLeft: ai.left };
  });
  expect(header.sw, JSON.stringify(header)).toBeLessThanOrEqual(header.cw);
  expect(header.badgeRight, JSON.stringify(header)).toBeLessThanOrEqual(header.aiLeft);
  expect(app.errors).toEqual([]);
});
