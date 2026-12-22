import Link from 'next/link';
import { withBase } from '../lib/site';
import Showcase from '../components/Showcase';

const SHOWCASE = [
  {
    title: 'Draw with the tools you need',
    image: '/screenshots/home-editor.png',
    alt: 'A purple ghost in Sprixel with the pixel-perfect pencil enabled, four animation frames below and layers, preview and palette on the right',
    text: 'Pencil, eraser, fill, eyedropper, shapes and selections, with the options for each tool shown under the menu bar.',
    points: [
      'Pixel-perfect pencil and mirror drawing across either centre line',
      'Layers with opacity, drag-and-drop ordering and thumbnails',
      'Palettes you can import from GIMP, Lospec or a PNG, saved with the project',
    ],
  },
  {
    title: 'Animate, with onion skinning',
    image: '/screenshots/home-animation.png',
    alt: 'Frame three selected in the advanced timeline, with the previous frame tinted red above the ghost',
    text: 'Set a duration for each frame, play or loop the animation, and see the previous frame faintly while you draw the next.',
    points: ['Per-frame durations and drag-to-reorder', 'Play, pause and loop', 'Onion skinning from the previous frame'],
  },
  {
    title: 'Dark or light, your choice',
    image: '/screenshots/light-theme.png',
    alt: 'Sprixel’s light theme with the ghost on frame four and the preview docked below the layers',
    text: 'Dark and Light themes are built in. You can also add your own theme files and switch between them in Preferences.',
    points: ['Built-in Dark and Light themes', 'Custom theme files in your config folder', 'Interface scale of 100% to 200%'],
  },
  {
    title: 'Rulers, grid and outline',
    image: '/screenshots/rulers.png',
    alt: 'The ghost at 16× zoom with a pixel grid and numbered rulers along the top and left edges',
    text: 'Rulers count sprite pixels along the top and left edges, and the grid spacing is adjustable so you can line things up.',
    points: ['Rulers in sprite pixels, spaced to stay readable at any zoom', 'Grid spacing from 2 to 64 pixels', 'Thin outline around the sprite'],
  },
  {
    title: 'Change the whole sprite at once',
    image: '/screenshots/sprite-menu.png',
    alt: 'The Sprite menu with the Canvas submenu open, showing commands to resize, crop, trim or clear the sprite',
    text: 'Resize every frame and layer, crop to a selection, trim transparent edges, or set a background colour for the editor and exports.',
    points: ['Sprite Properties shows size, layers, frames and duration', 'Background colour shown in the editor and in exports', 'Flip and rotate the canvas'],
  },
  {
    title: 'Find any command',
    image: '/screenshots/command-search.png',
    alt: 'Command search results for “save” showing the shortcuts for Save and Save As',
    text: 'Press Ctrl+K and type part of a command name. Press Enter to run it, and see its shortcut as you go.',
    points: ['Searches every menu command and tool', 'Shows each command’s shortcut'],
  },
];

const MORE = [
  ['Tabs and windows', 'Several sprites open at once, each with its own undo history. New windows are independent editors.'],
  ['Exports', 'PNG for the current frame, horizontal sprite sheets, and animated GIFs with a scale factor.'],
  ['Crash recovery', 'Unsaved work is copied to recovery files every 30 seconds, and offered back after a crash.'],
  ['Workspace', 'Drag panels to dock or float them, and save layouts you can switch between.'],
];

export default function Home() {
  return (
    <>
      <section className="hero">
        <img src={withBase('/img/logo.png')} alt="Sprixel" />
        <h1>Pixel art and animation, in Rust</h1>
        <p>Draw sprites, layer them, animate them and export them. Sprixel is free software under GPL-3.0.</p>
        <div className="buttons">
          <Link className="button" href="/download/">Get started</Link>
          <Link className="button ghost" href="/blog/">Read the blog</Link>
        </div>
      </section>

      <h2>What it does</h2>
      <Showcase items={SHOWCASE} />

      <h2>Also in Sprixel</h2>
      <div className="more-grid">
        {MORE.map(([title, text]) => (
          <div className="more-item" key={title}>
            <h3>{title}</h3>
            <p>{text}</p>
          </div>
        ))}
      </div>

      <h2>Build it</h2>
      <p>You need Rust 1.88 or later. Then:</p>
      <pre><code>{`git clone https://github.com/Sprixel-Org/Sprixel
cd Sprixel
cargo run --release`}</code></pre>
    </>
  );
}
