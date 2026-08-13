'use client';

import { AiAccess } from '@/components/ai-access';
import { Organizations } from '@/components/organizations';
import { AccountData } from '@/components/account-data';
import { useI18n, type Lang } from '@/lib/i18n';
import { AppHeader } from '@/components/app-header';
import { Field, Panel, Segmented } from '@/components/ui';
import { useTheme, type ThemeMode } from '@/components/theme-provider';
import { useState } from 'react';

// The theme labels are translated at the point of use; the values are keys.
const THEME_VALUES = ['light', 'dark', 'system'] as const;

const LANGS = [
  { value: 'cs', label: 'Čeština' },
  { value: 'sk', label: 'Slovenčina' },
  { value: 'en', label: 'English' },
] as const;

/** Screen 21 — language, theme, profile. */
export default function SettingsPage() {
  const { t, lang, setLang } = useI18n();
  const { mode, setMode } = useTheme();


  return (
    <div style={{ minHeight: '100dvh', display: 'flex', flexDirection: 'column' }}>
      <AppHeader />
      <main id="main" style={{ flex: 1, padding: '32px 28px 56px' }}>
        <div
          style={{
            maxWidth: 720,
            margin: '0 auto',
            display: 'flex',
            flexDirection: 'column',
            gap: 20,
          }}
        >
          <h1
            style={{
              margin: 0,
              fontFamily: 'var(--font-brand), sans-serif',
              fontSize: 28,
              fontWeight: 600,
              color: 'var(--ink)',
            }}
          >
            {t.settings.title}
          </h1>

          <Panel label={t.settings.appearance}>
            <Field label={t.settings.theme}>
              <Segmented
                label={t.settings.theme}
                options={THEME_VALUES.map((v) => ({
                  value: v,
                  label:
                    v === 'light'
                      ? t.settings.themeLight
                      : v === 'dark'
                        ? t.settings.themeDark
                        : t.settings.themeSystem,
                }))}
                value={mode}
                onChange={(v) => setMode(v as ThemeMode)}
              />
            </Field>
          </Panel>

          <Panel label={t.settings.language}>
            <Field label={t.settings.languageLabel}>
              <Segmented
                label={t.settings.languageLabel}
                options={LANGS}
                value={lang}
                onChange={(v) => setLang(v as Lang)}
              />
            </Field>

          </Panel>

          <Panel label={t.settings.organizations}>
            <Organizations />
          </Panel>

          <Panel label={t.settings.aiAccess}>
            <AiAccess />
          </Panel>

          <Panel label={t.settings.myData}>
            <AccountData />
          </Panel>

          <Panel label={t.settings.account}>
            <div style={{ display: 'flex', alignItems: 'center', gap: 14 }}>
              <div
                aria-hidden
                style={{
                  width: 48,
                  height: 48,
                  borderRadius: '50%',
                  background: 'var(--surface3)',
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'center',
                  fontWeight: 700,
                  color: 'var(--ink2)',
                }}
              >
                JK
              </div>
              <div>
                <div style={{ fontSize: 16, fontWeight: 600, color: 'var(--ink)' }}>
                  {t.settings.authMissing}
                </div>
                <div style={{ fontSize: 14, color: 'var(--ink3)', marginTop: 2 }}>
                  {t.settings.authMissingBody}
                </div>
              </div>
            </div>
          </Panel>
        </div>
      </main>
    </div>
  );
}
