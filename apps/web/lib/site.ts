/**
 * Where this instance lives.
 *
 * Absolute URLs are needed in three places that cannot ask the browser: the
 * sitemap, the robots file and the Open Graph tags. Vercel injects its own
 * host, `AUTH_URL` is already set for sign-in, and localhost is the last
 * resort so a developer never has to configure anything to see it work.
 */
export const SITE_URL = (
  process.env.AUTH_URL ??
  (process.env.VERCEL_PROJECT_PRODUCTION_URL
    ? `https://${process.env.VERCEL_PROJECT_PRODUCTION_URL}`
    : 'http://localhost:3000')
).replace(/\/$/, '');
