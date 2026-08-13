'use client';

/* Language, and the numbers that come with it.
 *
 * The language is not only which words appear — a Czech or Slovak roofer reads
 * 117,19 m² and an English one 117.19 m². Getting the words right and the
 * decimal separator wrong would be a strange kind of half-translation, so both
 * come from the same place.
 *
 * The choice lives in localStorage, the same way the theme does.
 */

import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useState,
  type ReactNode,
} from 'react';
import { cs, type Dictionary } from './cs';
import { fill, plural } from './fill';
import { sk } from './sk';
import { en } from './en';

export type Lang = 'cs' | 'sk' | 'en';

const DICTIONARIES: Record<Lang, Dictionary> = { cs, sk, en };

/** BCP-47 tags, for `Intl`. */
const LOCALE: Record<Lang, string> = { cs: 'cs-CZ', sk: 'sk-SK', en: 'en-GB' };

export const STORAGE_KEY = 'tectora.lang';

const isLang = (v: unknown): v is Lang => v === 'cs' || v === 'sk' || v === 'en';

type Ctx = {
  lang: Lang;
  /** BCP-47 tag of the chosen language, for `Intl`. */
  locale: string;
  setLang: (l: Lang) => void;
  t: Dictionary;
  /** A number with the right decimal separator and grouping. */
  n: (value: number, decimals?: number) => string;
  /** A date the way this language writes one. */
  d: (value: Date | string) => string;
  /** A time of day, hours and minutes. */
  time: (value: Date) => string;
};

const I18nContext = createContext<Ctx | null>(null);

export function I18nProvider({ children }: { children: ReactNode }) {
  const [lang, setLangState] = useState<Lang>('cs');

  // Read once on mount. The server cannot know the choice, so the first render
  // is Czech and this corrects it — the same trade the theme makes.
  useEffect(() => {
    const stored = window.localStorage.getItem(STORAGE_KEY);
    if (isLang(stored)) setLangState(stored);
  }, []);

  const setLang = useCallback((l: Lang) => {
    setLangState(l);
    window.localStorage.setItem(STORAGE_KEY, l);
    document.documentElement.lang = l;
  }, []);

  useEffect(() => {
    document.documentElement.lang = lang;
  }, [lang]);

  const value = useMemo((): Ctx => {
    const locale = LOCALE[lang];
    return {
      lang,
      locale,
      setLang,
      t: DICTIONARIES[lang],
      n: (v, decimals = 2) =>
        new Intl.NumberFormat(locale, {
          minimumFractionDigits: decimals,
          maximumFractionDigits: decimals,
        }).format(v),
      d: (v) =>
        new Intl.DateTimeFormat(locale, {
          day: 'numeric',
          month: 'long',
          year: 'numeric',
        }).format(typeof v === 'string' ? new Date(v) : v),
      time: (v) =>
        new Intl.DateTimeFormat(locale, {
          hour: '2-digit',
          minute: '2-digit',
        }).format(v),
    };
  }, [lang, setLang]);

  return <I18nContext.Provider value={value}>{children}</I18nContext.Provider>;
}

export function useI18n(): Ctx {
  const ctx = useContext(I18nContext);
  if (!ctx) {
    throw new Error('useI18n needs an <I18nProvider> above it.');
  }
  return ctx;
}

export { fill, plural };
