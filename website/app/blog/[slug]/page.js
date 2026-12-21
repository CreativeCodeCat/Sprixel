import Link from 'next/link';
import { notFound } from 'next/navigation';
import { withBase } from '../../../lib/site';
import { getPosts } from '../../../lib/posts';
import { getReleases, releaseForTitle, formatDate, RELEASES_URL } from '../../../lib/releases';
import AssetTable from '../../../components/AssetTable';

export function generateStaticParams() {
  return getPosts().map((post) => ({ slug: post.slug }));
}

export async function generateMetadata({ params }) {
  const { slug } = await params;
  const post = getPosts().find((p) => p.slug === slug);
  return post ? { title: post.title, description: post.summary } : {};
}

export default async function PostPage({ params }) {
  const { slug } = await params;
  const post = getPosts().find((p) => p.slug === slug);
  if (!post) notFound();

  // A post about a release gets its download files above the text.
  let download = null;
  if (post.tagClass === 'release') {
    const release = releaseForTitle(post.title, await getReleases());
    download = (
      <section className="post-downloads latest">
        {release ? (
          <>
            <div className="release-head">
              <h2>Download {release.name}</h2>
              {release.date && <time dateTime={release.date}>{formatDate(release.date)}</time>}
            </div>
            <AssetTable assets={release.assets} />
            <p className="release-links">
              <a className="button ghost small" href={release.url}>
                Release notes on GitHub
              </a>
            </p>
          </>
        ) : (
          <>
            <h2>Download</h2>
            <p className="docs-empty">
              The files could not be loaded. Get them from the <a href={RELEASES_URL}>releases page on GitHub</a>.
            </p>
          </>
        )}
      </section>
    );
  }

  return (
    <div className="post-page">
      <article>
        <div className="post-hero">
          <img src={withBase(post.image)} alt="" />
          <div className="shade" />
          <h1>{post.title}</h1>
        </div>
        <div className="byline">
          <img src={withBase('/img/icon-64.png')} alt="" />
          <div>
            <strong>Sprixel</strong>
            <br />
            {post.dateLabel}
          </div>
        </div>
        <div className="post-actions">
          <span className={`tag-pill tag-${post.tagClass}`}>{post.tag}</span>
          <Link className="button ghost small" href="/blog/">
            &larr; Back
          </Link>
        </div>
        {download}
        {/* Written by the maintainers in content/posts; not user input. */}
        <div className="post-body" dangerouslySetInnerHTML={{ __html: post.html }} />
      </article>
    </div>
  );
}
