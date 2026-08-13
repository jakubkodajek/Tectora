import type { MetadataRoute } from 'next';
import { cs } from '@/lib/i18n/cs';

/**
 * Installable, because the phone is the device that is actually on the roof.
 *
 * `display: standalone` matters more than it sounds: without the browser
 * chrome the drawing canvas gets back about 15 % of a phone screen, and a
 * stray swipe on the address bar stops navigating away mid-footprint.
 *
 * The manifest is served by the server, before the browser has told anyone
 * which language was picked — so it is the default one, same as the tab title.
 */
export default function manifest(): MetadataRoute.Manifest {
  return {
    name: 'Tectora — kalkulátor střech',
    short_name: 'Tectora',
    description: cs.login.pitch,
    start_url: '/',
    display: 'standalone',
    orientation: 'any',
    background_color: '#f6f7f9',
    theme_color: '#2563eb',
    lang: 'cs',
    categories: ['productivity', 'utilities'],
    icons: [
      {
        src: '/brand/tectora-icon-512.svg',
        sizes: 'any',
        type: 'image/svg+xml',
        purpose: 'any',
      },
      {
        src: '/brand/tectora-favicon-solid.svg',
        sizes: 'any',
        type: 'image/svg+xml',
        purpose: 'maskable',
      },
    ],
    shortcuts: [
      {
        name: cs.library.newProject,
        url: '/new',
      },
      {
        name: cs.gallery.drawInstead,
        url: '/editor',
      },
    ],
  };
}
