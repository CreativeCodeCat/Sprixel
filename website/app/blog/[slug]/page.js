import Link from 'next/link';
import { notFound } from 'next/navigation';
import { withBase } from '../../../lib/site';
import { getPosts } from '../../../lib/posts';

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
        {/* Written by the maintainers in content/posts; not user input. */}
        <div className="post-body" dangerouslySetInnerHTML={{ __html: post.html }} />
      </article>
    </div>
  );
}
