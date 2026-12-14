// Audit 2026-12-14 r4 UX-302 / ERR-401: a damaged settings file is a lasting notice with its own title, until Settings is opened or the file reads again.
import { afterEach, describe, expect, it } from "vitest";
import { DICTS, i18n, t } from "./i18n.svelte";
import { notifySettingsDamaged, notifySettingsError, settingsRepaired, toasts } from "./notify.svelte";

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

// Review r4 (c): answering an AI's file or folder request writes the
// settings; on a damaged file it says so as Settings and the start do
// (the lasting notice with its button to Settings), not as a failed save.
describe("a damaged settings file met by a request dialog", () => {
  const files = import.meta.glob(["./FileRequest.svelte", "./FolderRequest.svelte"], {
    query: "?raw",
    import: "default",
    eager: true,
  }) as Record<string, string>;

  it("is the lasting notice with the button to Settings; another error is a settings error", () => {
    const open = () => {};
    notifySettingsError({ code: "settings_unreadable", detail: "line 1" }, open);
    expect(toasts).toHaveLength(1);
    expect(toasts[0].title).toBe(t("settings.damaged.title"));
    expect(toasts[0].action?.run).toBe(open);
    toasts.splice(0, toasts.length);
    notifySettingsError({ code: "not_writable" }, open);
    expect(toasts).toHaveLength(1);
    expect(toasts[0].message).toBe(t("settings.err.not_writable"));
  });

  it("both request dialogs report through it", () => {
    expect(Object.keys(files)).toHaveLength(2);
    for (const [f, text] of Object.entries(files)) {
      expect(text, f).toMatch(/notifySettingsError\(e, onsettings\)/);
      expect(text, f).not.toMatch(/notifyError\(e, "save"\)/);
    }
  });
});
