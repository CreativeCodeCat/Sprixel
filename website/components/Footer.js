import Link from 'next/link';
import { withBase } from '../lib/site';

const REPO = 'https://github.com/CreativeCodeCat/Sprixel';

// One row: the brand on the left, the main links on the right, then the licence line.
export default function Footer() {
  return (
    <footer className="site-footer">
      <div className="footer-inner">
        <div className="footer-top">
          <Link className="footer-brand" href="/">
            <img src={withBase('/img/icon-64.png')} alt="" />
            <span>
              <strong>Sprixel</strong>
              <span>A free pixel-art and animation editor.</span>
            </span>
          </Link>
          <nav className="footer-links" aria-label="Site">
            <Link href="/download/">Download</Link>
            <Link href="/changelog/">Changelog</Link>
            <Link href="/docs/">Documentation</Link>
            <Link href="/blog/">Blog</Link>
            <a href={REPO}>GitHub</a>
            <a href={`${REPO}/issues`}>Issues</a>
            <a href={`${REPO}/blob/main/TODO.md`}>Roadmap</a>
            <a href={`${REPO}/blob/main/LICENSE`}>Licence</a>
          </nav>
        </div>
        <p className="footer-bottom">
          © {new Date().getFullYear()} Sprixel contributors · Free software under the GNU GPL v3
        </p>
      </div>
    </footer>
  );
}
