// Static export for GitHub Pages. The site is served from its custom domain at the
// root, so there is no basePath. lib/site.js must match.
const nextConfig = {
  output: 'export',
  basePath: '',
  trailingSlash: true,
  images: { unoptimized: true },
};

export default nextConfig;
