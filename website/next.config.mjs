// Static export for GitHub Pages. The basePath must match the repository name
// and lib/site.js.
const nextConfig = {
  output: 'export',
  basePath: '/Sprixel',
  trailingSlash: true,
  images: { unoptimized: true },
};

export default nextConfig;
