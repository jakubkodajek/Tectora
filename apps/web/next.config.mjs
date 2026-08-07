/** @type {import('next').NextConfig} */
const nextConfig = {
  reactStrictMode: true,
  // @tectora/core ships as TypeScript source, not as a build.
  transpilePackages: ['@tectora/core'],
  // The PDF export reads the font off disk at request time, and nothing in the
  // code says so in a way the bundler can see. Without this the deployed route
  // finds no font and every take-off fails.
  outputFileTracingIncludes: {
    '/api/projects/[id]/export': ['./assets/fonts/**'],
  },
  // The uncontroversial security headers. A full Content-Security-Policy is
  // deliberately NOT here: Next injects inline scripts, so a strict CSP needs
  // per-request nonces — worth doing, but as its own change, not as a header
  // quietly breaking hydration.
  async headers() {
    return [
      {
        source: '/(.*)',
        headers: [
          // Browsers must not guess content types — an uploaded-looking
          // response that sniffs to HTML is how an XSS gets smuggled in.
          { key: 'X-Content-Type-Options', value: 'nosniff' },
          // Nobody has a reason to put the editor in an iframe; clickjacking
          // has a reason to.
          { key: 'X-Frame-Options', value: 'DENY' },
          // Project ids travel in URLs; they must not leak in Referer headers
          // to whatever site a link in a note points at.
          { key: 'Referrer-Policy', value: 'strict-origin-when-cross-origin' },
          // The app never needs the camera, the microphone or the location.
          {
            key: 'Permissions-Policy',
            value: 'camera=(), microphone=(), geolocation=()',
          },
        ],
      },
    ];
  },
};

export default nextConfig;
