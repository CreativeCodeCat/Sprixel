import DocsTabs from '../../../components/DocsTabs';
import FaqBrowser from '../../../components/FaqBrowser';

export const metadata = {
  title: 'FAQ',
  description: 'Answers to common questions about installing Sprixel, its files, drawing and animation.',
};

// Answers are plain text, written for Sprixel.
const FAQ = [
  {
    title: 'Licence and project',
    items: [
      ['Is Sprixel free?', 'Yes. Sprixel is free software licensed under the GNU GPL version 3. You can read, change and share its source code under those terms.'],
      ['Does the licence limit what I draw with it?', 'No. The GPL covers Sprixel’s own code. It does not restrict the artwork you make with the editor, whether for a hobby project or a commercial game.'],
      ['Does Sprixel contain code from other editors?', 'No. Sprixel is an independent implementation inspired by common pixel-art editor workflows. It does not contain code from other editors.'],
      ['Where do I report a bug or ask for a feature?', 'On the GitHub issue tracker. Say which platform you are on, which version you are running, and the steps that lead to the problem.'],
      ['Where can I see what is planned?', 'The roadmap is in TODO.md in the repository.'],
    ],
  },
  {
    title: 'Installing and running',
    items: [
      ['Which platforms does Sprixel run on?', 'Linux (Wayland or X11), macOS and Windows.'],
      ['How do I build it?', 'Install Rust 1.88 or later, then run cargo run --release from the project folder. On Linux you can also run make and then sudo make install.'],
      ['Is there a Windows program that needs no installing?', 'The release downloads include a portable Windows program that runs without installing.'],
      ['Why does Sprixel draw its own title bar?', 'By default, Sprixel draws the title bar and its minimise, maximise and close buttons itself, so it looks the same on every system. Preferences can switch back to the system title bar.'],
      ['Do I need to install any fonts?', 'No. All text uses Sprixel’s built-in pixel font. The Text tool can also use an installed TrueType or OpenType font if you choose one.'],
    ],
  },
  {
    title: 'Files and export',
    items: [
      ['What is a .sprixel file?', 'Sprixel’s own project format. It keeps the layers, frames, animations, palette, guides and background colour. Newer versions of Sprixel still open older files.'],
      ['Can I open Aseprite files?', 'Yes. .ase and .aseprite files import their layers, frames, cels, palette and frame durations. Group layers are flattened, tilemap layers come in as the pixels their tiles draw, and blend modes are not imported. Sprixel cannot save Aseprite files.'],
      ['Why does Save ask where to put the file after I open a PNG?', 'A PNG has no .sprixel path yet, so Save asks where to store the new project.'],
      ['How do I export an animated GIF?', 'Choose File › Export Animated GIF…, then set the scale factor.'],
      ['How do I export one frame, or a whole sprite sheet?', 'Export PNG (Ctrl+Shift+E) saves the current frame. File › Export Sprite Sheet… lays the frames out as a row, a column, a grid or packed shelves, and shows a live preview of the sheet.'],
      ['What happens to my unsaved work if Sprixel closes?', 'Sprixel keeps recovery copies of unsaved tabs every 30 seconds and offers to restore them the next time it starts. See Settings and recovery in the documentation.'],
    ],
  },
  {
    title: 'Drawing and editing',
    items: [
      ['How do I draw a straight line?', 'Use the Line tool (L) and drag. Shift-click draws a straight line from the last point.'],
      ['How do I draw a perfect square or circle?', 'Hold Shift while dragging a rectangle or an ellipse.'],
      ['How do I pick a colour from the canvas?', 'Use the Eyedropper (I). While drawing with another tool, hold Alt and click to pick a colour.'],
      ['How do I undo a mistake?', 'Ctrl+Z undoes and Ctrl+Y (or Ctrl+Shift+Z) redoes. Each tab has its own undo history, and Preferences sets how many steps to keep.'],
      ['Why won’t my selection rotate?', 'Turning is refused when the result would leave the canvas. A quarter turn of part of a sprite also needs a square canvas.'],
      ['Can I paint on a locked layer?', 'No. Click the padlock in the Layers list or the Frames timeline to unlock it first.'],
      ['How do I select every pixel of one colour?', 'Use the magic wand and tick Global. It selects every matching pixel in the layer, within the Tolerance.'],
    ],
  },
  {
    title: 'Animation',
    items: [
      ['What is the difference between FREE, COPY and LINK?', 'FREE gives each frame its own picture. COPY gives the selected frames a one-time copy of the first one. LINK makes the frames share one picture, so editing one changes them all.'],
      ['How do I see the frames around the current one?', 'Turn on onion skin with F3. Its settings choose how many frames before and after to show, and how strongly they show.'],
      ['How do I see every layer’s frames at once?', 'Click the eye in the Frames header to switch to Advanced view, which shows the layers as rows and the frames as columns.'],
      ['Does playback cross into another animation?', 'No. Playback, the frame keys and onion skin stay within the current animation.'],
    ],
  },
  {
    title: 'Display and workspace',
    items: [
      ['Why do my pixels look stretched?', 'View › Pixel Aspect can show pixels as 1:1, 2:1 or 3:1 for display. It never changes the pixels in the file.'],
      ['Text and panels are too small on my screen. How do I fix it?', 'Choose an interface scale of 100%, 125%, 150% or 200% from the View menu or Preferences.'],
      ['I lost a panel. How do I get it back?', 'View › Panels shows or hides each panel. Window › Reset Layout puts the panels back where they started.'],
      ['Can I work on two sprites in separate windows?', 'Yes. Window › New Window opens an independent editor with its own tabs. Documents cannot be moved between windows yet.'],
    ],
  },
  {
    title: 'Troubleshooting',
    items: [
      ['My custom theme does not show up.', 'Put the .theme file in your themes folder and restart Sprixel. A file with a mistake is skipped, and Sprixel prints the problem and its line number when it starts.'],
      ['Where are my settings kept?', 'On Linux, in ~/.config/sprixel/settings.conf. On Windows, in %APPDATA%\\Sprixel. See Settings and recovery in the documentation.'],
      ['Closing the window did not ask me to save.', 'The title-bar close button cannot show the save prompt, so Sprixel keeps your work as a recovery copy instead. Use Ctrl+Q or File › Quit to be asked first.'],
    ],
  },
];

export default function Faq() {
  return (
    <div className="docs-page">
      <DocsTabs active="faq" />
      <div className="docs-intro">
        <h1>Frequently asked questions</h1>
        <p>Answers to common questions about installing Sprixel, its files, drawing and animation.</p>
      </div>
      <FaqBrowser groups={FAQ} />
    </div>
  );
}
