import type { MetadataRoute } from 'next';
import { ROOF_SHAPES } from '@/lib/roof-shapes';
import { SITE_URL } from '@/lib/site';

/**
 * Only the pages that are the same for everyone: the sign-in screen and the
 * shape gallery. A project page is one customer's roof and belongs in no
 * index at all.
 */
export default function sitemap(): MetadataRoute.Sitemap {
  return [
    { url: SITE_URL, changeFrequency: 'monthly', priority: 1 },
    { url: `${SITE_URL}/new`, changeFrequency: 'monthly', priority: 0.8 },
    ...ROOF_SHAPES.map((shape) => ({
      url: `${SITE_URL}/new/${shape.id}`,
      changeFrequency: 'yearly' as const,
      priority: 0.6,
    })),
  ];
}
