'use client';

import { useState } from 'react';

// The FAQ: a search box, then each group's questions as expandable answers.
export default function FaqBrowser({ groups }) {
  const [query, setQuery] = useState('');
  const q = query.trim().toLowerCase();
  const groupsShown = groups
    .map((g) => ({
      ...g,
      items: g.items.filter(([question, answer]) => !q || `${question} ${answer}`.toLowerCase().includes(q)),
    }))
    .filter((g) => g.items.length > 0);

  return (
    <div className="faq">
      <input
        className="docs-search faq-search"
        type="search"
        placeholder="Search the FAQ…"
        aria-label="Search the FAQ"
        value={query}
        onChange={(e) => setQuery(e.target.value)}
      />
      {groupsShown.length === 0 && <p className="docs-empty">No questions match “{query.trim()}”.</p>}
      {groupsShown.map((g) => (
        <section key={g.title} className="faq-group">
          <h2>{g.title}</h2>
          {g.items.map(([question, answer]) => (
            <details key={question}>
              <summary>{question}</summary>
              <p>{answer}</p>
            </details>
          ))}
        </section>
      ))}
    </div>
  );
}
