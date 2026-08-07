/** @type {import('next').NextConfig} */
const nextConfig = {
  reactStrictMode: true,
  // @tectora/core ships as TypeScript source, not as a build.
  transpilePackages: ['@tectora/core'],
};

export default nextConfig;
