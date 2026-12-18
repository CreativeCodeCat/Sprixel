import Link from 'next/link';

// The tab bar shared by the documentation and the FAQ.
export default function DocsTabs({ active }) {
  const tabs = [
    ['docs', 'Documentation', '/docs/'],
    ['faq', 'FAQ', '/docs/faq/'],
  ];
  return (
    <nav className="docs-tabs" aria-label="Documentation pages">
      {tabs.map(([key, label, href]) => (
        <Link key={key} href={href} className={key === active ? 'active' : undefined} aria-current={key === active ? 'page' : undefined}>
          {label}
        </Link>
      ))}
    </nav>
  );
}
