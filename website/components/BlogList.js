'use client';

import { useState } from 'react';
import Link from 'next/link';
import { withBase } from '../lib/site';

const FILTERS = [
  { key: 'all', label: 'All', className: 'tag-all' },
  { key: 'devlog', label: 'Devlog', className: 'tag-devlog' },
  { key: 'tech', label: 'Tech', className: 'tag-tech' },
  { key: 'release', label: 'Release', className: 'tag-release' },
];

function Cover({ post }) {
  return (
    <div className="cover">
      <img src={withBase(post.image)} alt="" />
      <span className={`tag tag-${post.tagClass}`}>{post.tag}</span>
    </div>
  );
}

// The blog index: filter pills, the newest post featured, the rest in a grid.
export default function BlogList({ posts }) {
  const [filter, setFilter] = useState('all');
  const shown = (post) => filter === 'all' || post.tagClass === filter;
  const [featured, ...rest] = posts;

  return (
    <div className="blog-index">
      <div className="pills">
        {FILTERS.map((f) => (
          <button
            key={f.key}
            type="button"
            className={`pill ${f.className}${filter === f.key ? ' active' : ''}`}
            onClick={() => setFilter(f.key)}
          >
            {f.label}
          </button>
        ))}
      </div>

      {featured && shown(featured) && (
        <Link className="feature" href={`/blog/${featured.slug}/`}>
          <Cover post={featured} />
          <div>
            <p className="meta">{featured.dateLabel}</p>
            <h2>{featured.title}</h2>
            <p>{featured.summary}</p>
          </div>
        </Link>
      )}

      <div className="card-grid">
        {rest.filter(shown).map((post) => (
          <Link className="card" key={post.slug} href={`/blog/${post.slug}/`}>
            <Cover post={post} />
            <div className="body">
              <p className="meta">{post.dateLabel}</p>
              <h3>{post.title}</h3>
              <p>{post.summary}</p>
            </div>
          </Link>
        ))}
      </div>
    </div>
  );
}
