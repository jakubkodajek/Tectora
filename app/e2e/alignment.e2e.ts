// Fields and buttons on one line (owner, PR #80; review TEST-009): every
// control that shares a visual line with others in the wall bar (More open),
// each object bar, the draw and place bars, the dialogs and the library
// header is one height (`--control-h`) with its bottom edge on the line's,
// within 1 px, at 600x420, 1360x860 and 1920x1080 in Czech and German.
//
// The measurement is the UI reviewer's (target/review/2026-12-12-e3990e2,
// tests/lib.mjs `rows`): the controls under a root, grouped into lines by
// vertical overlap; only the part a scrolling ancestor leaves in view counts
// (a control scrolled out of a sideways strip is not on screen).
import type { Locator } from "@playwright/test";
import { planMap } from "./editor";
import { bridge, createExample, expect, loadProject, test } from "./fixtures";
import { tr } from "./i18n";

/** One line of controls: its items with height and bottom edge. */
interface Line {
  items: { what: string; h: number; bottom: number; note: boolean }[];
}

/** The controls under `root` in visual lines (the reviewer's `rows`). */
async function lines(root: Locator): Promise<Line[]> {
  return root.evaluate((host) => {
    const sel = "input:not([type=checkbox]):not([type=radio]):not([type=hidden]), select, button, label.check, .field-note, textarea, .seg";
    // Not controls of a line: the ▲▼ inside a number field, the buttons inside
    // a segmented switch (the switch is measured), the wall / object navigation
    // block (stretched over its row by design).
    const skip = ".num-spin, .seg button, .seg [role=radio], .nav, .f";
    const items: { what: string; top: number; bottom: number; h: number; x: number; note: boolean }[] = [];
    for (const el of host.querySelectorAll<HTMLElement>(sel)) {
      const r = el.getBoundingClientRect();
      if (!r.width || !r.height || getComputedStyle(el).visibility === "hidden" || el.closest(skip)) continue;
      // The part that a scrolling or clipping ancestor leaves in view.
      let vl = r.left, vr = r.right, vt = r.top, vb = r.bottom;
      for (let p = el.parentElement; p && p !== document.body; p = p.parentElement) {
        const s = getComputedStyle(p);
        const pr = p.getBoundingClientRect();
        if (/(auto|scroll|hidden|clip)/.test(s.overflowX)) [vl, vr] = [Math.max(vl, pr.left), Math.min(vr, pr.right)];
        if (/(auto|scroll|hidden|clip)/.test(s.overflowY)) [vt, vb] = [Math.max(vt, pr.top), Math.min(vb, pr.bottom)];
      }
      if (vr - vl < 4 || vb - vt < 4) continue;
      // Partly scrolled out of a box that scrolls up and down: not a line on screen now.
      if (vb - vt < r.height - 1) continue;
      const label = el.tagName === "INPUT" || el.tagName === "SELECT" ? (el.closest("label")?.querySelector("span")?.textContent ?? el.getAttribute("aria-label") ?? "") : (el.textContent || el.getAttribute("aria-label") || el.title || "");
      items.push({ what: `${el.tagName.toLowerCase()} "${label.trim().replace(/\s+/g, " ").slice(0, 30)}"`, top: r.top, bottom: r.bottom, h: r.height, x: vl, note: el.matches(".field-note") });
    }
    items.sort((a, b) => a.top - b.top || a.x - b.x);
    const out: { top: number; bottom: number; items: typeof items }[] = [];
    for (const it of items) {
      const line = out.find((l) => Math.min(l.bottom, it.bottom) - Math.max(l.top, it.top) > 0.5 * Math.min(it.h, l.bottom - l.top));
      if (line) {
        line.items.push(it);
        line.top = Math.min(line.top, it.top);
        line.bottom = Math.max(line.bottom, it.bottom);
      } else out.push({ top: it.top, bottom: it.bottom, items: [it] });
    }
    return out.map((l) => ({ items: l.items.map((i) => ({ what: i.what, h: +i.h.toFixed(1), bottom: +i.bottom.toFixed(1), note: i.note })) }));
  });
}

/** Lines under `root` whose controls differ in height or bottom edge by more than 1 px. */
async function offLines(root: Locator): Promise<string[]> {
  await expect(root.first()).toBeVisible();
  const off: string[] = [];
  for (const l of await lines(root.first())) {
    if (l.items.length < 2) continue;
    const bs = l.items.map((i) => i.bottom);
    const hs = l.items.filter((i) => !i.note).map((i) => i.h);
    const db = Math.max(...bs) - Math.min(...bs);
    const dh = hs.length ? Math.max(...hs) - Math.min(...hs) : 0;
    if (db > 1 || dh > 1) off.push(`dBottom ${db.toFixed(1)} dHeight ${dh.toFixed(1)}: ${l.items.map((i) => `${i.what} h${i.h} b${i.bottom}`).join(", ")}`);
  }
  return off;
}

/** The job every state is measured on: three buildings (pitch breaks, a half-hip), a dormer, chimney, window, opening, hand-drawn line and face and a tower (the reviewer's "UI R3"). */
const edge = (x: number, y: number, pitch: number, more: Record<string, unknown> = {}) => ({ eave_height: 3, overhang: 0.5, pitch_deg: pitch, start: { x, y }, ...more });
const JOB = {
  parts: [
    { name: "Main", edges: [edge(0, 0, 40, { breaks: [{ height: 4, pitch_deg: 50 }, { height: 5, pitch_deg: 30 }] }), edge(12, 0, 90, { half_hip: { height: 5, pitch_deg: 60 } }), edge(12, 8, 40), edge(0, 8, 90)] },
    { name: "Budova 2", edges: [edge(14, -0.5, 40), edge(26, -0.5, 90), edge(26, 8, 40), edge(14, 8, 90)] },
    { name: "Budova 3", edges: [edge(7.5, 13.5, 40), edge(7.5, 19.5, 40), edge(2.5, 19.5, 40), edge(2.5, 13.5, 40)] },
  ],
  dormers: [
    {
      edges: [
        { direction_rad: 4.71238898038469, eave_height: 5.27, overhang: 0, pitch_deg: 45, start: { x: 4, y: 1 } },
        { eave_height: 5.27, overhang: 0, pitch_deg: 90, start: { x: 4, y: 1 } },
        { direction_rad: 1.5707963267948966, eave_height: 5.27, overhang: 0, pitch_deg: 45, start: { x: 6, y: 1 } },
      ],
      end: { x: 6, y: 1 },
    },
  ],
  chimneys: [{ corners: [{ x: 9, y: 2 }, { x: 9.6, y: 2 }, { x: 9.6, y: 2.6 }, { x: 9, y: 2.6 }], height: 6.35 }],
  windows: [{ height: 1.18, width: 0.78, x: 2, y: 6 }],
  roof_openings: [{ corners: [{ x: 8, y: 6 }, { x: 7, y: 6 }, { x: 7, y: 5 }, { x: 8, y: 5 }], height: 0 }],
  manual_lines: [{ a: [1, 8, 0], b: [5, 8, 0], code: "M", label: "Oplechování", length: 1250.5 }],
  manual_faces: [{ pitch_deg: 30, points: [{ x: 14, y: 14 }, { x: 17, y: 14 }, { x: 17, y: 17 }] }],
  towers: [{ base_height: 6, center: { x: 5, y: 16.5 }, rotation_deg: 90, shape: "rectangle", tiers: [{ material: 2, rise: 2.25, top_width: 0 }], width: 3 }],
};

const SIZES = [
  [600, 420],
  [1360, 860],
  [1920, 1080],
] as const;

for (const [w, h] of SIZES) {
  for (const locale of ["cs", "de"] as const) {
    test(`controls that share a line are one height with one bottom edge at ${w}x${h} ${locale} (review TEST-009)`, async ({ app, page }) => {
      // Some 30 states, each waited for by what it shows: slow on a loaded runner.
      test.slow();
      await page.setViewportSize({ width: w, height: h });
      const id = await createExample("gable", "Zarovnání");
      const p = await loadProject(id);
      await bridge("save_project", { id, project: { ...p, ...JOB } });
      await app.open({ locale, prefs: { wallMore: true, dormerMore: true } });
      await expect(page.locator("html")).toHaveAttribute("lang", locale);
      await page.evaluate(() => document.fonts.ready);
      const L = (key: string, vars?: Record<string, string | number>) => tr(locale, key, vars);
      const off: string[] = [];
      const measure = async (name: string, root: Locator) => {
        for (const l of await offLines(root)) off.push(`${name}: ${l}`);
      };
      const dialog = page.getByRole("dialog");
      const closeDialog = async () => {
        await page.keyboard.press("Escape");
        await expect(dialog).toHaveCount(0);
      };

      // The library: header, then its dialogs.
      const header = page.locator("header").first();
      await measure("library header", header);
      for (const [name, button] of [
        ["new job", header.getByRole("button", { name: L("lib.new"), exact: true })],
        ["settings", header.getByRole("button", { name: L("settings.button"), exact: true })],
        ["connect AI", header.locator(".ai-btn")],
        ["report", header.getByRole("button", { name: L("report.button"), exact: true })],
      ] as const) {
        await button.click();
        await expect(dialog).toBeVisible();
        await measure(`dialog ${name}`, dialog);
        await closeDialog();
      }

      // The editor.
      await page.getByRole("row").filter({ hasText: "Zarovnání" }).first().dblclick();
      await expect(page.locator(".editor .statusbar")).toBeVisible();
      const svg = page.locator(".view .wrap > svg").first();
      await expect(svg).toBeVisible();
      await expect(page.locator("path.opening.chimney")).toHaveCount(1);
      await measure("editor header", page.locator(".editor > header"));
      const tool = (key: string) => page.getByRole("toolbar").first().getByRole("button", { name: L(key), exact: true });
      const def = page.getByRole("toolbar", { name: L("def.title") });
      const wall = async (n: number) => {
        await svg.locator("g.edge line.hit").nth(n).dispatchEvent("pointerdown", { button: 0 });
        await expect(def.locator(".which strong")).toHaveText(L("def.wall", { n: n + 1 }));
        await expect(page.locator("#def-more-row")).toBeVisible();
      };
      const pick = async (sel: string, bar: Locator) => {
        await svg.locator(sel).first().dispatchEvent("pointerdown", { button: 0 });
        await expect(bar).toBeVisible();
      };
      const deselect = async () => {
        await page.keyboard.press("Escape");
        await expect(page.locator("#def-more-row")).toHaveCount(0);
      };

      // The wall bar with More: an eave wall with two breaks, a gable with a half-hip, a plain eave and gable.
      for (const n of [0, 1, 2, 3]) {
        await wall(n);
        await measure(`wall bar, wall ${n + 1}`, def);
      }
      // Its dialogs: calculation helper, round roof, bend into an arc.
      for (const [name, key] of [
        ["calc helper", "calc.button"],
        ["round roof", "round.button"],
        ["arc", "arc.bend"],
      ] as const) {
        await wall(2);
        await def.getByRole("button", { name: L(key), exact: true }).click();
        await expect(dialog).toBeVisible();
        await measure(`dialog ${name}`, dialog);
        await closeDialog();
      }
      // Standard roof and Edit building (its four modes).
      await wall(0);
      await tool("tool.standard").click();
      await expect(dialog).toBeVisible();
      await measure("dialog standard roof", dialog);
      await closeDialog();
      await wall(0);
      await tool("tool.transform").click();
      await expect(dialog).toBeVisible();
      for (let mode = 0; mode < 4; mode++) {
        const radio = dialog.getByRole("radio").nth(mode);
        await radio.click();
        await expect(radio).toBeChecked();
        await measure(`dialog edit building, mode ${mode + 1}`, dialog);
      }
      await closeDialog();
      await deselect();

      // Object bars and their dialogs.
      const dormerBar = page.getByRole("toolbar", { name: L("dormer.title") });
      await pick("g.dormer path.dormer-area", dormerBar);
      await measure("dormer bar", dormerBar);
      await dormerBar.getByRole("button", { name: L("dormer.edit"), exact: true }).click();
      await expect(dialog).toBeVisible();
      await measure("dialog dormer", dialog);
      await closeDialog();
      for (const kind of ["chimney", "window", "hole"] as const) {
        const objBar = page.getByRole("toolbar", { name: L(`opening.${kind}`) });
        await pick(`path.opening.${kind}`, objBar);
        await measure(`${kind} bar`, objBar);
        await objBar.getByTestId("object-properties").click();
        await expect(dialog).toBeVisible();
        await measure(`dialog ${kind}`, dialog);
        await closeDialog();
      }
      const towerBar = page.getByTestId("tower-bar");
      await pick("g.tower path.tower-base", towerBar);
      await measure("tower bar", towerBar);
      await towerBar.getByRole("button").first().click();
      await expect(dialog).toBeVisible();
      await measure("dialog tower", dialog);
      await closeDialog();
      const lineBar = page.getByRole("toolbar", { name: L("manual.line") });
      await pick("g.manual-line line.hit", lineBar);
      await measure("hand-drawn line bar", lineBar);
      const faceBar = page.getByRole("toolbar", { name: L("manual.face") });
      await pick("path.manual-face", faceBar);
      await measure("manual face bar", faceBar);
      await page.keyboard.press("Escape");
      await expect(faceBar).toHaveCount(0);

      // Placing a chimney, drawing a building.
      await tool("tool.chimney").click();
      const placeBar = page.getByTestId("place-bar");
      await expect(placeBar).toBeVisible();
      await measure("place bar", placeBar);
      await page.keyboard.press("Escape");
      await expect(placeBar).toHaveCount(0);
      await tool("tool.draw").click();
      const drawBar = page.getByRole("toolbar", { name: L("draw.title") });
      await expect(drawBar).toBeVisible();
      const map = await planMap(page);
      for (const [x, y] of [
        [20, 12],
        [24, 12],
      ]) {
        const q = map(x, y);
        await page.mouse.click(q.x, q.y);
      }
      await expect(drawBar).toContainText(L("draw.points", { n: 2 }).split(":")[0]);
      await measure("draw bar", drawBar);
      await app.answerConfirm(true);
      await page.keyboard.press("Escape");
      await expect(drawBar).toHaveCount(0);

      // Export.
      await tool("tool.export").click();
      await expect(dialog).toBeVisible();
      await measure("dialog export", dialog);
      await closeDialog();

      expect(off, off.join("\n")).toEqual([]);
    });
  }
}


// Review UI-004: at the two smallest sizes the hand-drawn line bar, the draw
// bar and the wall bar with More were taller than their room, so their last
// line was cut through its buttons. Each fits now (a long line scrolls
// sideways instead), and the "measured" link stays beside its Length field.
for (const [w, h, what] of [
  [600, 420, "line"],
  [600, 420, "draw"],
  [900, 700, "wall"],
] as const) {
  for (const locale of ["cs", "de"] as const) {
    test(`the ${what} bar fits its room at ${w}x${h} ${locale}, no line cut (review UI-004)`, async ({ app, page }) => {
      await page.setViewportSize({ width: w, height: h });
      const id = await createExample("gable", "Výška lišt");
      const p = await loadProject(id);
      await bridge("save_project", { id, project: { ...p, ...JOB } });
      await app.open({ locale, prefs: { wallMore: true } });
      await expect(page.locator("html")).toHaveAttribute("lang", locale);
      await page.getByRole("row").filter({ hasText: "Výška lišt" }).first().dblclick();
      const svg = page.locator(".view .wrap > svg").first();
      await expect(svg).toBeVisible();
      await expect(page.locator("path.opening.chimney")).toHaveCount(1);
      const L = (key: string, vars?: Record<string, string | number>) => tr(locale, key, vars);
      let bar: Locator;
      if (what === "line") {
        bar = page.getByRole("toolbar", { name: L("manual.line") });
        await svg.locator("g.manual-line line.hit").first().dispatchEvent("pointerdown", { button: 0 });
        await expect(bar.getByTestId("unusual-line-length")).toBeVisible();
        // The link sits on the Length field's line, right of it.
        const field = (await bar.getByLabel(L("manual.length")).boundingBox())!;
        const link = (await bar.getByRole("button", { name: L("manual.measured"), exact: true }).boundingBox())!;
        expect(Math.abs(link.y + link.height - (field.y + field.height)), "link on the field's line").toBeLessThanOrEqual(12);
        expect(link.x).toBeGreaterThan(field.x + field.width);
      } else if (what === "draw") {
        await page.getByRole("toolbar").first().getByRole("button", { name: L("tool.draw"), exact: true }).click();
        bar = page.getByRole("toolbar", { name: L("draw.title") });
        await expect(bar).toBeVisible();
        const map = await planMap(page);
        for (const [x, y] of [
          [20, 12],
          [24, 12],
        ]) {
          const q = map(x, y);
          await page.mouse.click(q.x, q.y);
        }
        await expect(bar.getByTestId("draw-angle-go")).toBeEnabled();
        // The finish button is in sight.
        await expect(bar.getByTestId("draw-close")).toBeInViewport({ ratio: 1 });
      } else {
        bar = page.getByRole("toolbar", { name: L("def.title") });
        await svg.locator("g.edge line.hit").nth(2).dispatchEvent("pointerdown", { button: 0 });
        await expect(page.locator("#def-more-row")).toBeVisible();
      }
      const room = await page.locator(".main > .bar").evaluate((el) => ({ content: el.scrollHeight, room: el.clientHeight }));
      expect(room.content, JSON.stringify(room)).toBeLessThanOrEqual(room.room + 1);
      // No control of the bar reaches under the status bar.
      const cut = await bar.evaluate((host) =>
        [...host.querySelectorAll<HTMLElement>("input, select, button")]
          .filter((el) => {
            const r = el.getBoundingClientRect();
            const foot = document.querySelector(".statusbar")?.getBoundingClientRect().top ?? innerHeight;
            return r.height > 0 && r.bottom > foot + 0.5;
          })
          .map((el) => el.getAttribute("aria-label") ?? el.textContent?.trim() ?? el.tagName),
      );
      expect(cut).toEqual([]);
      if (what === "draw") {
        await app.answerConfirm(true);
        await page.keyboard.press("Escape");
        await expect(bar).toHaveCount(0);
      }
    });
  }
}
