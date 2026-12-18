import Link from 'next/link';
import { withBase } from '../lib/site';

export default function Header() {
  return (
    <header>
      <Link className="brand" href="/">
        <img src={withBase('/img/icon-64.png')} alt="" />
        Sprixel
      </Link>
      <nav>
        <Link href="/download/">Download</Link>
        <Link href="/changelog/">Changelog</Link>
        <Link href="/docs/">Docs</Link>
        <Link href="/blog/">Blog</Link>
        <a href="https://github.com/CreativeCodeCat/Sprixel">GitHub</a>
      </nav>
    </header>
  );
}
