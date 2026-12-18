'use client';

import { useState } from 'react';

// Matches every word typed against a section's title and keywords.
function matches(section, query) {
  const hay = `${section.title} ${section.keywords}`.toLowerCase();
  return query.split(/\s+/).filter(Boolean).every((word) => hay.includes(word));
}

// The documentation: a search box and contents list beside the sections.
export default function DocsBrowser({ sections }) {
  const [query, setQuery] = useState('');
  const q = query.trim().toLowerCase();
  const shown = q ? sections.filter((s) => matches(s, q)) : sections;

  return (
    <div className="docs-layout">
      <nav className="docs-toc" aria-label="Contents">
        <input
          className="docs-search"
          type="search"
          placeholder="Search the documentation…"
          aria-label="Search the documentation"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
        />
        <h2>Table of contents</h2>
        <ol>
          {shown.map((s) => (
            <li key={s.id}>
              <a href={`#${s.id}`}>{s.title}</a>
            </li>
          ))}
        </ol>
      </nav>

      <div className="docs-content">
        {shown.length === 0 && <p className="docs-empty">No sections match “{query.trim()}”.</p>}
        {shown.map((s) => (
          <section id={s.id} key={s.id} className="docs-section">
            <h2>{s.title}</h2>
            {s.body}
          </section>
        ))}
      </div>
    </div>
  );
}
