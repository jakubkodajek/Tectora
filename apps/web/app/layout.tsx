import type { Metadata, Viewport } from 'next';
import { Archivo, IBM_Plex_Sans } from 'next/font/google';
import { ConnectionStatus } from '@/components/connection';
import { SkipLink } from '@/components/skip-link';
import { ThemeProvider, themeBootstrapScript } from '@/components/theme-provider';
import { I18nProvider } from '@/lib/i18n';
import { SITE_URL } from '@/lib/site';

import './globals.css';
import './ui.css';

// Archivo carries the brand, IBM Plex Sans the interface — per the design.
const archivo = Archivo({
  subsets: ['latin', 'latin-ext'],
  weight: ['500', '600', '700'],
  variable: '--font-brand',
  display: 'swap',
});

const plex = IBM_Plex_Sans({
  subsets: ['latin', 'latin-ext'],
  weight: ['400', '500', '600', '700'],
  variable: '--font-sans',
  display: 'swap',
});

export const metadata: Metadata = {
  // Absolute, because the Open Graph tags and the sitemap need a real host —
  // a relative URL in a shared link resolves against the chat app, not us.
  metadataBase: new URL(SITE_URL),
  title: {
    default: 'Tectora — kalkulátor střech',
    // Every other page says its own name and inherits the rest.
    template: '%s — Tectora',
  },
  description:
    'Nakreslete půdorys, nastavte sklon. Tectora spočítá plochu střechy, hřeben, nároží, úžlabí a krajové tašky.',
  applicationName: 'Tectora',
  icons: {
    icon: '/brand/tectora-favicon-solid.svg',
    apple: '/brand/tectora-icon-512.svg',
  },
  appleWebApp: { capable: true, title: 'Tectora', statusBarStyle: 'default' },
  openGraph: {
    type: 'website',
    siteName: 'Tectora',
    locale: 'cs_CZ',
  },
};

export const viewport: Viewport = {
  // The drawing canvas wants the whole phone, including behind the notch.
  viewportFit: 'cover',
  themeColor: [
    { media: '(prefers-color-scheme: light)', color: '#F6F7F9' },
    { media: '(prefers-color-scheme: dark)', color: '#0E1318' },
  ],
};

export default function RootLayout({
  children,
}: Readonly<{ children: React.ReactNode }>) {
  return (
    // The bootstrap script below sets data-theme before React hydrates, so the
    // mismatch against the server HTML is deliberate.
    <html
      lang="cs"
      className={`${archivo.variable} ${plex.variable}`}
      suppressHydrationWarning
    >
      <head>
        <script dangerouslySetInnerHTML={{ __html: themeBootstrapScript }} />
      </head>
      <body>
        <ThemeProvider>
          <I18nProvider>
            <SkipLink />
            {children}
            <ConnectionStatus />
          </I18nProvider>
        </ThemeProvider>
      </body>
    </html>
  );
}
