import { getReleases, formatDate, RELEASES_URL } from '../../lib/releases';
import AssetTable from '../../components/AssetTable';

export const metadata = {
  title: 'Download',
  description: 'Download Sprixel for Windows, Linux and as an AppImage.',
};

export default async function Download() {
  const releases = await getReleases();
  const [latest, ...older] = releases;

  return (
    <div className="release-page">
      <div className="docs-intro">
        <h1>Download</h1>
        <p>
          Sprixel is free software under GPL-3.0. Pick the file for your system. Older versions are listed below. Each
          release's notes are on the <a href="/changelog/">changelog</a>.
        </p>
      </div>

      {!latest && (
        <p className="docs-empty">
          The download list could not be loaded. Get Sprixel from the <a href={RELEASES_URL}>releases page on GitHub</a>.
        </p>
      )}

      {latest && (
        <section className="release latest">
          <div className="release-head">
            <h2>
              {latest.name} <span className="badge">Latest</span>
            </h2>
            {latest.date && <time dateTime={latest.date}>{formatDate(latest.date)}</time>}
          </div>
          <AssetTable assets={latest.assets} />
          <p className="release-links">
            <a href={latest.url}>Release notes on GitHub</a>
          </p>
        </section>
      )}

      {older.length > 0 && (
        <section className="older">
          <h2>Older releases</h2>
          {older.map((r) => (
            <details key={r.tag} className="release">
              <summary>
                {r.name}
                {r.date && <time dateTime={r.date}> · {formatDate(r.date)}</time>}
              </summary>
              <AssetTable assets={r.assets} />
            </details>
          ))}
        </section>
      )}
    </div>
  );
}
