'use client';

import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useState,
  type ReactNode,
} from 'react';

export type ThemeMode = 'light' | 'dark' | 'system';
type Resolved = 'light' | 'dark';

const STORAGE_KEY = 'tectora.theme';

type ThemeContextValue = {
  mode: ThemeMode;
  resolved: Resolved;
  setMode: (mode: ThemeMode) => void;
};

const ThemeContext = createContext<ThemeContextValue | null>(null);

function systemTheme(): Resolved {
  if (typeof window === 'undefined') return 'light';
  return window.matchMedia('(prefers-color-scheme: dark)').matches
    ? 'dark'
    : 'light';
}

/**
 * Applies `data-theme` to <html>, which is what the token layer in globals.css
 * switches on. The inline script in layout.tsx does the same thing before
 * first paint; this keeps it in sync afterwards.
 */
export function ThemeProvider({ children }: { children: ReactNode }) {
  const [mode, setModeState] = useState<ThemeMode>('system');
  const [resolved, setResolved] = useState<Resolved>('light');

  useEffect(() => {
    const stored = window.localStorage.getItem(STORAGE_KEY) as ThemeMode | null;
    if (stored === 'light' || stored === 'dark' || stored === 'system') {
      setModeState(stored);
    }
  }, []);

  useEffect(() => {
    const next = mode === 'system' ? systemTheme() : mode;
    setResolved(next);
    document.documentElement.setAttribute('data-theme', next);

    if (mode !== 'system') return;
    // Follow the OS while the user stays on "system".
    const mq = window.matchMedia('(prefers-color-scheme: dark)');
    const onChange = () => {
      const t = systemTheme();
      setResolved(t);
      document.documentElement.setAttribute('data-theme', t);
    };
    mq.addEventListener('change', onChange);
    return () => mq.removeEventListener('change', onChange);
  }, [mode]);

  const setMode = useCallback((next: ThemeMode) => {
    setModeState(next);
    window.localStorage.setItem(STORAGE_KEY, next);
  }, []);

  return (
    <ThemeContext.Provider value={{ mode, resolved, setMode }}>
      {children}
    </ThemeContext.Provider>
  );
}

export function useTheme(): ThemeContextValue {
  const ctx = useContext(ThemeContext);
  if (!ctx) throw new Error('useTheme needs a <ThemeProvider> above it.');
  return ctx;
}

/**
 * Runs before React hydrates so a dark-mode user never sees a light flash.
 */
export const themeBootstrapScript = `
(function(){try{
  var m = localStorage.getItem('${STORAGE_KEY}') || 'system';
  var d = m === 'dark' || (m === 'system' && matchMedia('(prefers-color-scheme: dark)').matches);
  document.documentElement.setAttribute('data-theme', d ? 'dark' : 'light');
}catch(e){}})();
`;
