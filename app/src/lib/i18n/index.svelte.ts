// UI translations. Czech is the source language; keys are grouped by screen.
// One dictionary per locale in ./cs.ts, ./sk.ts, ./en.ts and ./de.ts.

import { cs } from "./cs";
import { sk } from "./sk";
import { en } from "./en";
import { de } from "./de";

export type Locale = "cs" | "sk" | "en" | "de";

export const LOCALES: { id: Locale; label: string }[] = [
  { id: "cs", label: "Čeština" },
  { id: "sk", label: "Slovenčina" },
  { id: "en", label: "English" },
  { id: "de", label: "Deutsch" },
];

export type Dict = Record<string, string>;

export const DICTS: Record<Locale, Dict> = { cs, sk, en, de };

function initial(): Locale {
  try {
    const saved = localStorage.getItem("tectora.locale") as Locale | null;
    if (saved && saved in DICTS) return saved;
  } catch {
    // Storage unavailable: fall back to the system language.
  }
  return systemLocale();
}

/** The operating system's language when the app has it, else Czech. */
export function systemLocale(): Locale {
  const sys = (typeof navigator !== "undefined" && navigator.language ? navigator.language : "cs").slice(0, 2);
  return (sys in DICTS ? sys : "cs") as Locale;
}

export const i18n = $state({ locale: initial() });
if (typeof document !== "undefined") document.documentElement.lang = i18n.locale;

export function setLocale(l: Locale) {
  i18n.locale = l;
  try {
    localStorage.setItem("tectora.locale", l);
  } catch {
    // Not persisted; the choice still applies for this session.
  }
  if (typeof document !== "undefined") document.documentElement.lang = l;
}

/** Translates `key`, filling `{name}` placeholders from `params`. */
export function t(key: string, params: Record<string, string | number> = {}): string {
  const s = DICTS[i18n.locale][key] ?? cs[key] ?? key;
  return s.replace(/\{(\w+)\}/g, (_, k) => String(params[k] ?? `{${k}}`));
}

export const numberLocale = () => ({ cs: "cs-CZ", sk: "sk-SK", en: "en-GB", de: "de-DE" })[i18n.locale];
