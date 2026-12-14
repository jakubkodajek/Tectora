// Audit 2026-12-14 r4 UX-302 / ERR-401: a damaged settings file is a lasting notice with its own title, until Settings is opened or the file reads again.
import { afterEach, describe, expect, it } from "vitest";
import { DICTS, i18n, t } from "./i18n.svelte";
import { notifySettingsDamaged, settingsRepaired, toasts } from "./notify.svelte";

const LOCALES = Object.keys(DICTS) as (keyof typeof DICTS)[];

afterEach(() => {
  toasts.splice(0, toasts.length);
  i18n.locale = "cs";
});

describe("a damaged settings file (UX-302)", () => {
  it("is a sticky warning with its own title and the code, once however often it is said", () => {
    const open = () => {};
    notifySettingsDamaged({ code: "settings_unreadable", detail: "expected value at line 1" }, open);
    notifySettingsDamaged({ code: "settings_unreadable", detail: "expected value at line 1" }, open);
    expect(toasts).toHaveLength(1);
    const [n] = toasts;
    expect(n.sticky).toBe(true);
    expect(n.kind).toBe("warning");
    expect(n.code).toBe("settings_unreadable");
    expect(n.title).toBe(t("settings.damaged.title"));
    expect(n.detail).toBe("expected value at line 1");
    expect(n.action?.label).toBe(t("settings.damaged.open"));
    expect(n.action?.run).toBe(open);
  });
  it("goes away when the settings are repaired or Settings is opened", () => {
    notifySettingsDamaged({ code: "settings_unreadable" }, () => {});
    settingsRepaired();
    expect(toasts).toHaveLength(0);
  });
  it("never asks to save the settings once (there is no Save button), in every language", () => {
    const once = /save the settings once|uložte nastavení jednou|uložte nastavenia raz|einmal unter Einstellungen/i;
    for (const l of LOCALES) {
      for (const k of ["err.settings_unreadable", "settings.err.settings_unreadable", "settings.damaged.title", "settings.damaged.note", "settings.damaged.backup", "settings.damaged.open"]) {
        expect(DICTS[l][k], `${l} ${k}`).toBeTruthy();
        expect(DICTS[l][k], `${l} ${k}`).not.toMatch(once);
      }
    }
  });
});
