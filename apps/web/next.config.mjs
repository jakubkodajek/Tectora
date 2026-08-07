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
};

export default nextConfig;
