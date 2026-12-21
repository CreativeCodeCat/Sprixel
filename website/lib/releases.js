import { marked } from 'marked';

// Releases come from the public GitHub API when the site is built. If that fails
// (for example, offline), the pages show no releases and link to GitHub instead.
const REPO = 'Sprixel-Org/Sprixel';
export const RELEASES_URL = `https://github.com/${REPO}/releases`;

// Which kind of download an asset is, from its file name.
function assetLabel(name) {
  const lower = name.toLowerCase();
  if (lower.includes('windows')) return 'Windows';
  if (lower.endsWith('.appimage')) return 'Linux (AppImage)';
  if (lower.includes('linux')) return 'Linux (tarball)';
  return 'Other';
}

// Release notes are generated, so drop the emoji codes in headings and the footer line.
function cleanNotes(body) {
  return (body || '')
    .split(/\n---\n/)[0]
    .replace(/^(#+ )(?::[a-z_]+:\s*)+/gm, '$1')
    .trim();
}

export async function getReleases() {
  try {
    const res = await fetch(`https://api.github.com/repos/${REPO}/releases?per_page=30`, {
      headers: { Accept: 'application/vnd.github+json', 'User-Agent': 'sprixel-website' },
    });
    if (!res.ok) throw new Error(`HTTP ${res.status}`);
    const list = await res.json();
    return list
      .filter((r) => !r.draft)
      .map((r) => ({
        tag: r.tag_name,
        name: r.name || r.tag_name,
        date: r.published_at ? r.published_at.slice(0, 10) : '',
        url: r.html_url,
        notesHtml: marked.parse(cleanNotes(r.body)),
        assets: r.assets.map((a) => ({
          name: a.name,
          url: a.browser_download_url,
          size: a.size,
          label: assetLabel(a.name),
        })),
      }));
  } catch (err) {
    console.warn(`sprixel: could not load releases (${err.message}); the pages link to GitHub instead.`);
    return [];
  }
}

export function formatSize(bytes) {
  return `${(bytes / 1048576).toFixed(1)} MB`;
}

const MONTHS = ['January', 'February', 'March', 'April', 'May', 'June', 'July', 'August', 'September', 'October', 'November', 'December'];

export function formatDate(iso) {
  if (!iso) return '';
  const [y, m, d] = iso.split('-').map(Number);
  return `${d} ${MONTHS[m - 1]} ${y}`;
}

// The release a post announces, found by the version in its title ("Sprixel 0.4.2 is out" is v0.4.2).
// Null when the title has no version or no such release was loaded.
export function releaseForTitle(title, releases) {
  const m = /\b(\d+\.\d+\.\d+)\b/.exec(title || '');
  if (!m) return null;
  return releases.find((r) => r.tag === `v${m[1]}`) ?? null;
}
