import Link from 'next/link';
import { withBase } from '../lib/site';

export default function Home() {
  return (
    <>
      <section className="hero">
        <img src={withBase('/img/logo.png')} alt="Sprixel editor window" />
        <h1>Pixel art and animation, in Rust</h1>
        <p>Draw sprites, layer them, animate them and export them. Sprixel is free software under GPL-3.0.</p>
        <div className="buttons">
          <a className="button" href="https://github.com/CreativeCodeCat/Sprixel#run">Get started</a>
          <Link className="button ghost" href="/blog/">Read the blog</Link>
        </div>
      </section>

      <h2>What it does</h2>
      <ul className="features">
        <li><strong>Drawing tools:</strong> select, pencil, eraser, fill, eyedropper, line, rectangle, ellipse, move and hand, with pixel-perfect pencil and mirror drawing.</li>
        <li><strong>Layers and frames:</strong> layer opacity, drag-and-drop ordering, per-frame durations and onion skinning.</li>
        <li><strong>Palettes:</strong> import from GIMP, Lospec or a PNG, and save the palette with your project.</li>
        <li><strong>Exports:</strong> PNG, horizontal sprite sheets and animated GIF, with the sprite&apos;s background colour applied.</li>
        <li><strong>Workspace:</strong> dockable and floating panels, saved layouts, several tabs and independent windows.</li>
        <li><strong>Your way:</strong> built-in Dark and Light themes, your own theme files, and a command search with <kbd>Ctrl</kbd>+<kbd>K</kbd>.</li>
      </ul>

      <h2>Build it</h2>
      <p>You need Rust 1.88 or later. Then:</p>
      <pre><code>{`git clone https://github.com/CreativeCodeCat/Sprixel
cd Sprixel
cargo run --release`}</code></pre>
    </>
  );
}
