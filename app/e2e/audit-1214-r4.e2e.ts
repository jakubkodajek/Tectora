// Guards for the round-4 audit of 2026-12-14 (d83135a): a settings file
// damaged while the app runs keeps the jobs folder and is said until
// Settings is opened (ERR-401, UX-302).
import fs from "node:fs";
import path from "node:path";
import { CONFIG_DIR } from "./env";
import { createExample, expect, test } from "./fixtures";
import { cs } from "./i18n";

test.describe("round-4 audit (2026-12-14): settings", () => {
  test("ERR-401 / UX-302: a settings file damaged while the app runs keeps the library, stays said, and Settings shows the state", async ({ app, page }) => {
    await createExample("gable", "R4 sedlo");
    await app.open();
    const row = page.getByRole("row").filter({ hasText: "R4 sedlo" });
    await expect(row).toBeVisible();
    const file = path.join(CONFIG_DIR, "settings.json");
    const damaged = '{ "projects_dir": "/srv/zakazky", ';
    fs.writeFileSync(file, damaged);
    // Said once, with its own title and a way to Settings; the jobs stay.
    const toast = app.toasts().filter({ hasText: cs("settings.damaged.title") });
    await expect(toast).toBeVisible();
    await expect(toast).toContainText(cs("err.settings_unreadable"));
    await expect(row).toBeVisible();
    await expect(toast).toHaveCount(1);
    // The notice leads to Settings, which says what is in use.
    await toast.getByRole("button", { name: cs("settings.damaged.open") }).click();
    const dlg = page.getByRole("dialog", { name: cs("settings.title") });
    await expect(dlg).toBeVisible();
    await expect(toast).toHaveCount(0);
    const note = dlg.getByTestId("settings-damaged");
    await expect(note).toContainText(cs("settings.damaged.note"));
    await expect(note).toContainText("settings.json.bad");
    // A change writes a new file and puts the damaged one aside; the note goes.
    await dlg.getByRole("radio", { name: cs("settings.theme.dark") }).click();
    await expect(note).toHaveCount(0);
    expect(fs.readFileSync(path.join(CONFIG_DIR, "settings.json.bad"), "utf8")).toBe(damaged);
    await page.keyboard.press("Escape");
    await expect(row).toBeVisible();
    app.errors.length = 0;
  });
});
