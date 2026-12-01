// The app's translations, read from src/lib/i18n/<locale>.ts (the runtime in
// src/lib/i18n/index.svelte.ts is a runes module that plain Node cannot
// import), so tests can find UI text in any locale.
import fs from "node:fs";
import path from "node:path";
import { APP_DIR } from "./env";
import type { Locale } from "./fixtures";

type Dict = Record<string, string>;

function load(): Record<Locale, Dict> {
  const out = {} as Record<Locale, Dict>;
  for (const loc of ["cs", "sk", "en", "de"] as Locale[]) {
    const src = fs.readFileSync(path.join(APP_DIR, "src", "lib", "i18n", `${loc}.ts`), "utf8");
    const start = src.indexOf(`export const ${loc}: Dict = {`);
    const end = src.indexOf("\n};", start);
    if (start < 0 || end < 0) throw new Error(`i18n/${loc}.ts layout changed; update e2e/support/i18n.ts`);
    const body = src.slice(start + `export const ${loc}: Dict =`.length, end + 2);
    out[loc] = new Function(`return (${body});`)() as Dict;
  }
  return out;
}

export const DICTS = load();
export const LOCALES: Locale[] = ["cs", "sk", "en", "de"];

/** The text of `key` in `locale`, with {placeholders} filled in. */
export function tr(locale: Locale, key: string, vars: Record<string, string | number> = {}): string {
  const s = DICTS[locale][key];
  if (s === undefined) throw new Error(`no translation key ${key}`);
  return s.replace(/\{(\w+)\}/g, (_, k) => String(vars[k] ?? `{${k}}`));
}

/** Czech text of `key` (the default locale of the tests). */
export const cs = (key: string, vars?: Record<string, string | number>) => tr("cs", key, vars);

/** An exact-match regex for a translated label (buttons keep icons next to text). */
export const re = (s: string) => new RegExp(`^\\s*${s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}\\s*$`);
