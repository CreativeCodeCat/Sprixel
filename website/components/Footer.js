import Link from 'next/link';

const REPO = 'https://github.com/CreativeCodeCat/Sprixel';

export default function Footer() {
  return (
    <footer className="site-footer">
      <div className="footer-inner">
        <div className="footer-cols">
          <div>
            <h4>Sprixel</h4>
            <Link href="/">Home</Link>
            <Link href="/download/">Download</Link>
            <Link href="/changelog/">Changelog</Link>
            <Link href="/docs/">Documentation</Link>
            <Link href="/blog/">Blog</Link>
            <a href={`${REPO}#run`}>Build it</a>
          </div>
          <div>
            <h4>Project</h4>
            <a href={REPO}>GitHub</a>
            <a href={`${REPO}/issues`}>Issues</a>
            <a href={`${REPO}/blob/main/TODO.md`}>Roadmap</a>
            <a href={`${REPO}/blob/main/LICENSE`}>Licence (GPL-3.0)</a>
          </div>
          <div>
            <h4>Documentation</h4>
            <a href={`${REPO}/blob/main/README.md`}>README</a>
            <a href={`${REPO}/blob/main/README.md#themes`}>Themes</a>
            <a href={`${REPO}/blob/main/LAYOUT.md`}>Code layout</a>
          </div>
        </div>
        <p className="footer-bottom">
          © {new Date().getFullYear()} Sprixel contributors · Free software under the GNU GPL v3
        </p>
      </div>
    </footer>
  );
}
