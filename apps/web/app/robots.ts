import type { MetadataRoute } from 'next';
import { SITE_URL } from '@/lib/site';

/**
 * The library and the editor hold customers' buildings. Nothing behind
 * sign-in should ever appear in a search result, and `disallow` is the polite
 * half of saying so — the enforcing half is the permission check on every
 * request.
 */
export default function robots(): MetadataRoute.Robots {
  return {
    rules: {
      userAgent: '*',
      allow: ['/', '/new', '/login'],
      disallow: ['/api/', '/editor', '/settings', '/offline'],
    },
    sitemap: `${SITE_URL}/sitemap.xml`,
  };
}
