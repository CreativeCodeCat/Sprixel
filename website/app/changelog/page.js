import Link from 'next/link';
import { getReleases, formatDate, RELEASES_URL } from '../../lib/releases';

export const metadata = {
  title: 'Changelog',
  description: 'What changed in each Sprixel release.',
};

export default async function Changelog() {
  const releases = await getReleases();

  return (
    <div className="release-page">
      <div className="docs-intro">
        <h1>Changelog</h1>
        <p>
          What changed in each release. Unreleased changes are not listed here. Downloads for each release are on the{' '}
          <Link href="/download/">download page</Link>.
        </p>
      </div>

      {releases.length === 0 && (
        <p className="docs-empty">
          The release notes could not be loaded. See them on <a href={RELEASES_URL}>GitHub</a>.
        </p>
      )}

      {releases.map((r) => (
        <article key={r.tag} className="release">
          <div className="release-head">
            <h2>
              <a href={r.url}>{r.name}</a>
            </h2>
            {r.date && <time dateTime={r.date}>{formatDate(r.date)}</time>}
          </div>
          {/* Release notes written by the maintainers on GitHub; not user input. */}
          <div className="release-notes" dangerouslySetInnerHTML={{ __html: r.notesHtml }} />
        </article>
      ))}
    </div>
  );
}
