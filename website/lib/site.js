// Keep in step with basePath in next.config.mjs (empty: the site is served from the
// root of its custom domain). Plain <img> and <a> paths need it added by hand;
// next/link adds it on its own.
export const basePath = '';

export function withBase(path) {
  return basePath + path;
}
