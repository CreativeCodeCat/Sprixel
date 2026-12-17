// Keep in step with basePath in next.config.mjs. Plain <img> and <a> paths
// need it added by hand; next/link adds it on its own.
export const basePath = '/Sprixel';

export function withBase(path) {
  return basePath + path;
}
