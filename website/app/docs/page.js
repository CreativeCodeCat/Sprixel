import { withBase } from '../../lib/site';
import DocsBrowser from '../../components/DocsBrowser';
import DocsTabs from '../../components/DocsTabs';

export const metadata = {
  title: 'Documentation',
  description: 'How to use Sprixel: tools, layers, frames, selections, files, themes and shortcuts.',
};

const TOOLS = [
  ['Select', 'M', 'Rectangle, elliptical, freehand lasso, polygonal lasso and magic wand selections.'],
  ['Pencil', 'B', 'Draws one pixel wide by default. Pixel-perfect removes doubled corners.'],
  ['Eraser', 'E', 'Removes pixels from the current layer.'],
  ['Fill', 'G', 'Fills a region with the primary colour. Contiguous or global; can spread diagonally.'],
  ['Eyedropper', 'I', 'Picks a colour from the canvas.'],
  ['Line', 'L', 'Straight lines. Shift-click draws from the last point.'],
  ['Rectangle', 'U', 'Outlined or filled rectangles.'],
  ['Ellipse', 'O', 'Outlined or filled ellipses.'],
  ['Freehand', 'F', 'Drawn by hand, then closed.'],
  ['Polygon', 'P', 'Click to add points for a shape.'],
  ['Move', 'V', 'Moves pixels, or a floating selection.'],
  ['Hand', 'H', 'Pans the view.'],
  ['Spray, Airbrush, Gradient, Outline', 'S, A, D, T', 'Soft and textured strokes; Outline draws around a shape.'],
  ['Zoom, Blur, Jumble, Curve', 'Z, R, J, C', 'Zoom the view, soften pixels, scramble pixels, or draw curves.'],
  ['Bezier', 'W', 'Drag the ends, click twice to set the control points, Enter places it.'],
  ['Smudge, Shading, Colour replace', 'K, Q, N', 'Smudge drags colours along. Shading lightens or darkens, with an optional colour ramp. Colour replace repaints matching pixels.'],
  ['Text', 'Y', 'Types in the built-in pixel font, or an installed TrueType or OpenType font.'],
];

const SECTIONS = [
  {
    id: 'getting-started',
    title: 'Getting started',
    keywords: 'install run build cargo make linux windows macos start open save',
    body: (
      <>
      <p>
        Sprixel is written in Rust and builds with Rust 1.88 or later. It runs on Linux (Wayland or X11), macOS
        and Windows.
      </p>
      <pre>
        <code>{`cargo run --release              # empty 64 × 64 sprite
cargo run --release -- art.png   # open a .sprixel project or import a PNG`}</code>
      </pre>
      <p>
        On Linux, install with <code>make</code> and then <code>sudo make install</code>. The install adds the
        binary, a desktop entry, app icons and a MIME type, so file managers recognise <code>.sprixel</code>{' '}
        files. <code>make uninstall</code> removes them, and <code>make check</code> runs the tests.
      </p>
      <p>
        With no sprite open, the canvas area shows New, Open and your recent files. Save with{' '}
        <kbd>Ctrl+S</kbd>. Projects are saved as <code>.sprixel</code> files.
      </p>
      </>
    ),
  },
  {
    id: 'window',
    title: 'The window',
    keywords: 'menu bar toolbar options panels layout canvas status',
    body: (
      <>
      <p>
        The menu bar sits at the top, with the File, Edit, Sprite, Layer, Frame, View, Window and Help menus. The
        toolbar below it holds New, Open, Save and undo and redo. The options strip under that shows settings for
        the active tool.
      </p>
      <p>
        The tools are on the left. The canvas fills the middle. The Layers, Palette and Preview panels sit on the
        right, and the Frames panel runs under the canvas. Every panel can be moved, resized or hidden. See{' '}
        <a href="#view">View and workspace</a>.
      </p>
      </>
    ),
  },
  {
    id: 'tools',
    title: 'Tools',
    keywords: 'pencil eraser fill line rectangle ellipse brush select lasso wand text shortcut key',
    body: (
      <>
      <p>
        Press a tool's key to select it. Tools with a <code>▸</code> mark have more options in a side menu: click
        the mark, or right-click the tool.
      </p>
      <table className="docs-table">
        <thead>
          <tr>
            <th>Tool</th>
            <th>Key</th>
            <th>What it does</th>
          </tr>
        </thead>
        <tbody>
          {TOOLS.map(([name, key, what]) => (
            <tr key={name}>
              <td>{name}</td>
              <td>
                <kbd>{key}</kbd>
              </td>
              <td>{what}</td>
            </tr>
          ))}
        </tbody>
      </table>
      <h3>Tool options</h3>
      <ul>
        <li>Brush size from 1 to 8 pixels. Sizes 1 and 2 are square; larger sizes are round.</li>
        <li>Pixel-perfect pencil, which removes doubled corners from 1-pixel strokes.</li>
        <li>Filled rectangles and ellipses, from the side menu of the shape tools.</li>
        <li>Contiguous or global fill, and whether the fill spreads diagonally.</li>
        <li>Mirror drawing across the vertical and horizontal centre lines. The Axis steppers move the mirror line.</li>
        <li>Brush presets, which can use a PNG as the brush tip, and Dither, which paints a Bayer pattern.</li>
      </ul>
      </>
    ),
  },
  {
    id: 'colours',
    title: 'Colours and palettes',
    keywords: 'colour color palette primary secondary picker gpl hex lospec swatch preset',
    body: (
      <>
      <p>
        The left mouse button paints with the primary colour and the right button with the secondary. Click the
        primary chip below the tools to edit it, or click the secondary chip to swap the two.
      </p>
      <p>
        The colour picker has a saturation and value square, a hue bar, an alpha bar and a hex field. It shows the
        new colour next to the original. <kbd>X</kbd> swaps the primary and secondary colours, and{' '}
        <kbd>Alt</kbd>+click picks a colour while you draw.
      </p>
      <h3>Palettes</h3>
      <ul>
        <li>Add, edit, remove and reset colours from the ▾ button in the Palette header.</li>
        <li>
          Double-click a swatch to edit it. Click one to make it the primary colour, or right-click for the
          secondary.
        </li>
        <li>
          Import palettes from GIMP (<code>.gpl</code>), Lospec (<code>.hex</code>) or the colours of a PNG. Export
          as <code>.gpl</code> or <code>.hex</code>.
        </li>
        <li>
          The presets button opens the built-in palettes in alphabetical order, each shown with its name and
          colours.
        </li>
        <li>
          Set as Default Palette makes the current palette the one new sprites start with. Use Built-in Default
          goes back to the built-in one.
        </li>
      </ul>
      <p>
        The palette is saved with the project. Opening a PNG or Aseprite file gives a palette of only the colours
        its layers use.
      </p>
      </>
    ),
  },
  {
    id: 'layers',
    title: 'Layers',
    keywords: 'layer opacity lock rename merge visible thumbnail',
    body: (
      <>
      <p>
        Add, duplicate, delete, rename, merge down, show or hide, lock, and set the opacity of layers. Each layer
        has a thumbnail. Reorder layers by dragging them, or with the arrow buttons.
      </p>
      <ul>
        <li>A locked layer can't be painted on. Its padlock shows in the Layers list and the Frames timeline.</li>
        <li>Double-click a layer to rename it, or right-click for the layer menu.</li>
        <li>The slider above the list sets the current layer's opacity.</li>
        <li>
          The layer menu's Onion Skin item leaves a layer out of the onion skin, so its previous frame isn't
          ghosted.
        </li>
      </ul>
      </>
    ),
  },
  {
    id: 'frames',
    title: 'Frames and animation',
    keywords: 'frame animation playback loop onion skin basic advanced free copy link duration',
    body: (
      <>
      <p>
        Add, duplicate, delete and reorder frames, and set a duration for each one. Thumbnails show every frame. A
        sprite can hold several animations, each a run of frames.
      </p>
      <h3>Basic and Advanced views</h3>
      <p>
        Basic, the default, shows the current animation's frames as one strip. Click the eye in the Frames header
        for Advanced: a timeline with the layers as rows and the frames as columns. Each cell has an eye, open
        where its layer shows in that frame and crossed out where it is hidden there. A frame number selects that
        frame, and a layer's name selects the layer.
      </p>
      <h3>Frame modes</h3>
      <p>Each layer's FREE, COPY or LINK chip sets how its frames are continued.</p>
      <ul>
        <li>
          <strong>FREE</strong> keeps each frame's own picture.
        </li>
        <li>
          <strong>COPY</strong> gives the selected frames a one-time copy of the first one.
        </li>
        <li>
          <strong>LINK</strong> makes the frames share one picture, so editing any of them changes all of them.
        </li>
      </ul>
      <p>
        A new frame follows each layer's mode too. Frames › Continue Frames re-applies every layer's mode to the
        selection.
      </p>
      <h3>Playback and onion skin</h3>
      <p>
        Play, pause and loop an animation. The onion skin shows the frames before and after the current one. The
        sliders button in the Frames header opens its settings: the Before and After frame counts, up to 5 each,
        and the opacity of the ghosted frames, 50% by default. The nearest frames are strongest. Select several
        frames and the onion skin shows only those. Playback, the frame keys and onion skin stay within the
        current animation.
      </p>
      <p>
        Use <kbd>,</kbd> and <kbd>.</kbd> to move between frames, <kbd>Home</kbd> and <kbd>End</kbd> for the first
        and last frame, and <kbd>Enter</kbd> to play or pause.
      </p>
      </>
    ),
  },
  {
    id: 'selections',
    title: 'Selections',
    keywords: 'selection marquee lasso wand contour feather invert expand contract fill stroke',
    body: (
      <>
      <p>
        Cut, copy and paste work with a floating selection that you can drag, or nudge with the arrow keys.
        Moves, copies and cuts take only the pixels inside the selection's shape.
      </p>
      <ul>
        <li>
          <strong>Select tool:</strong> click to select the cluster of same-coloured pixels under the cursor, using
          4-way or 8-way matching from the Diagonal option. Clicking empty space deselects.
        </li>
        <li>
          <strong>Magic wand:</strong> selects the pixels matching the colour you click, within the Tolerance.
          Global takes every match in the layer.
        </li>
        <li>
          <strong>Lasso:</strong> freehand, or polygonal with a click for each point. Enter closes a polygon and
          Esc cancels it.
        </li>
        <li>
          <strong>Select Contour</strong> (Edit menu) selects the outer edge of the artwork in the current layer.
          Drawing stays inside it until you deselect.
        </li>
      </ul>
      <h3>Edit menu actions on a selection</h3>
      <ul>
        <li>Invert Selection, and Expand or Contract by 1 to 16 pixels.</li>
        <li>Fill and Stroke Selection, with the primary colour.</li>
        <li>Feather Selection, 1 to 16 pixels. It fades the edge so brush strokes near it are weaker. The shape does not change.</li>
        <li>Flip Selection, and Rotate Selection by 90°, 180° or 270°, turning the pixels in place.</li>
        <li>Selection to New Layer moves this frame's selected pixels onto a new layer.</li>
        <li>Align Selection to Grid moves the selection onto the nearest grid lines.</li>
      </ul>
      </>
    ),
  },
  {
    id: 'transforms',
    title: 'Transforming',
    keywords: 'rotate flip skew shear scale resize perspective free transform align canvas',
    body: (
      <>
      <h3>Whole sprite</h3>
      <ul>
        <li>Sprite › Flip and Rotate 90° or 180°.</li>
        <li>
          Sprite › Flips and Turns chooses what they change: the whole sprite, the current layer, the current frame,
          the selected frames or the current cel. A quarter turn of part of a sprite needs a square canvas.
        </li>
        <li>
          Sprite › Rotate by Angle… turns the sprite by any angle with smoothing. It works up to 256 × 256 pixels
          in total.
        </li>
        <li>
          Sprite › Skew or Shear shifts rows or columns by whole pixels, horizontally or vertically. The canvas
          grows to fit, and no pixels are blended.
        </li>
        <li>Sprite › Canvas Size and Resize Sprite change the size of the whole sprite.</li>
      </ul>
      <h3>Selected pixels</h3>
      <ul>
        <li>Scale Selection… resizes to a typed width and height, nearest neighbour, so edges stay hard.</li>
        <li>Smooth Scale Selection… blends the edges instead.</li>
        <li>Rotate Selection by Angle… turns with RotSprite smoothing. Quarter turns stay exact.</li>
        <li>Free Transform… scales, then turns, from typed values.</li>
        <li>
          Perspective… warps the selection onto four typed corners, given as <code>x,y</code> pairs: top-left,
          top-right, bottom-right, bottom-left.
        </li>
      </ul>
      <p>
        Turning is refused when the result would leave the canvas. Layer › Align Layer lines the current layer up
        with the layer below by its left, centre, right, top, middle or bottom edge. The move is refused if it
        would push pixels off the canvas.
      </p>
      </>
    ),
  },
  {
    id: 'view',
    title: 'View and workspace',
    keywords: 'zoom grid rulers guides snap pixel aspect split panels workspace scale fullscreen',
    body: (
      <>
      <h3>Viewing the sprite</h3>
      <ul>
        <li>Zoom from 0.25× to 64×. The mouse wheel zooms at the pointer. Fit to window, and pan with Space-drag, middle drag or the Hand tool.</li>
        <li>
          Pixel grid, with a stronger line every 8 pixels by default. Change the spacing in View › Grid Size, from 2 to 64 pixels.
        </li>
        <li>Transparency checkerboard, which can be turned off.</li>
        <li>View › Pixel Aspect shows pixels 1:1, 2:1 or 3:1 (wide). This is for display only. The pixels in a file are never changed, and the setting is not saved in the file.</li>
        <li>View › Split View shows the sprite in two panes with their own zoom and pan. Hovering a pane makes it the one you work in.</li>
      </ul>
      <h3>Rulers and guides</h3>
      <ul>
        <li>View › Rulers adds sprite-pixel rulers along the top and left edges.</li>
        <li>Press a ruler and drag to pull out a guide. Press near a guide to move it, and drag it off the sprite to remove it. View › Clear Guides removes them all.</li>
        <li>View › Snap to Grid (<kbd>Ctrl+Shift+G</kbd>) snaps guides to grid lines, and moves selections in grid steps.</li>
        <li>Guides are saved in the file.</li>
      </ul>
      <h3>Panels and layout</h3>
      <ul>
        <li>Drag the gaps between the canvas and the panels to resize them. Double-click a gap to reset it.</li>
        <li>Drag a panel's header to dock it in the left or right column, or under the canvas. Drag it out over the canvas to float it.</li>
        <li>Click a panel's header to collapse it. View › Panels shows or hides each panel.</li>
        <li>The Window menu saves named layouts, switches between them, and resets the layout.</li>
        <li>The Preview panel shows the selected frame scaled to fit. Scroll over it to zoom, and drag to pan when zoomed in. Its play button plays from there without moving the Frames panel.</li>
      </ul>
      <h3>Interface scale and window</h3>
      <p>
        The interface can be 100%, 125%, 150% or 200% for high-DPI screens, from the View menu or Preferences. The
        sprite itself always maps to whole screen pixels. Sprixel draws its own title bar by default. Fullscreen is{' '}
        <kbd>F11</kbd>. Preferences can switch back to the system title bar.
      </p>
      </>
    ),
  },
  {
    id: 'tabs',
    title: 'Tabs and windows',
    keywords: 'tab window new open close reopen duplicate',
    body: (
      <>
      <p>
        Open several sprites at once. Each tab has its own undo history, selection, view and palette. Tools,
        colours and the clipboard are shared, so you can copy from one sprite and paste into another.
      </p>
      <ul>
        <li>New and Open use a new tab. An untouched blank sprite is replaced instead, and opening a file that is already open switches to its tab.</li>
        <li>Close (<kbd>Ctrl+W</kbd>) asks about unsaved changes. Reopen Closed (<kbd>Ctrl+Shift+T</kbd>) brings back the last 10 closed tabs, undo history included.</li>
        <li>Middle-click a tab to close it. Sprite › Duplicate Sprite opens a copy in a new tab.</li>
        <li>The Window menu's New Window opens an independent editor with its own tabs. Documents can't be moved between windows yet.</li>
      </ul>
      </>
    ),
  },
  {
    id: 'files',
    title: 'Files and export',
    keywords: 'export png gif sprite sheet aseprite import sprixel open recent',
    body: (
      <>
      <h3>Opening and saving</h3>
      <ul>
        <li>Native <code>.sprixel</code> projects, which keep layers, frames, animations, palette, guides and background.</li>
        <li>PNG import. The imported image is a new sprite, and Save asks where to put the <code>.sprixel</code> file.</li>
        <li>Aseprite <code>.ase</code> and <code>.aseprite</code> import, covering layers, frames, cels, palette and frame durations. Group layers are flattened, tilemap layers come in as the pixels their tiles draw, and blend modes are not imported. Sprixel does not write Aseprite files.</li>
        <li>File › Open lists your recent files. Click a recent file on the start page to open it.</li>
      </ul>
      <h3>Export</h3>
      <ul>
        <li>PNG of the current frame (<kbd>Ctrl+Shift+E</kbd>).</li>
        <li>
          Sprite sheets (File › Export Sprite Sheet…) lay the frames out as a row, a column, a grid of a chosen
          width, or packed onto shelves. Options include padding, spacing, trimmed frames, extruded edges, reversed
          order, one animation or every frame, and hidden layers. A live preview shows the sheet as it will be
          saved.
        </li>
        <li>A JSON file can be written alongside a sheet, listing each frame's rectangle, source rectangle and duration.</li>
        <li>Animated GIF, with a scale factor. Each frame shows as it is set.</li>
      </ul>
      </>
    ),
  },
  {
    id: 'themes',
    title: 'Themes',
    keywords: 'theme dark light colour file custom',
    body: (
      <>
      <p>
        Sprixel comes with a Dark and a Light theme. To add your own, put a <code>.theme</code> file in your themes
        folder (see <a href="#settings">Settings and recovery</a>) and restart Sprixel. The theme then appears in
        Edit › Preferences and the View menu.
      </p>
      <p>A theme file uses <code>key = value</code> lines. Lines starting with <code>#</code> are comments:</p>
      <pre>
        <code>{`# Warm paper
name = Paper
base = light
accent = #c0602a
accent_hover = #d4733a
canvas = #d9cfc0`}</code>
      </pre>
      <ul>
        <li>
          <code>name</code> is the name shown in the menus. It defaults to the file name.
        </li>
        <li>
          <code>base</code> is <code>dark</code> (the default) or <code>light</code>. Any colour the file doesn't set
          comes from it.
        </li>
        <li>
          Every other key is a <code>#RRGGBB</code> colour:
          <ul>
            <li>
              Backgrounds: <code>background</code>, <code>panel</code>, <code>popup</code>, <code>canvas</code> (around
              the sprite), <code>field</code> (text boxes).
            </li>
            <li>
              Buttons: <code>button</code>, <code>button_hover</code>.
            </li>
            <li>
              Accent: <code>accent</code>, <code>accent_hover</code>, <code>on_accent</code> (text and icons on the accent).
            </li>
            <li>
              Text: <code>text</code>, <code>dim</code>, <code>faint</code>, <code>strong</code> (the strongest highlight),{' '}
              <code>danger</code> (errors), <code>menu_text</code> (top bar), <code>selection</code> (selected text).
            </li>
            <li>
              Other: <code>border</code>, <code>checker_light</code> and <code>checker_dark</code> (the transparency
              checkerboard).
            </li>
          </ul>
        </li>
      </ul>
      <p>A theme file with a mistake is skipped. Sprixel prints the problem and its line number when it starts.</p>
      </>
    ),
  },
  {
    id: 'settings',
    title: 'Settings and recovery',
    keywords: 'preferences settings recovery autosave undo config folder',
    body: (
      <>
      <p>
        Preferences (Edit › Preferences, <kbd>Ctrl+,</kbd>) sets the theme, interface size, whether tabs reopen at
        startup, the autosave interval and how many undo steps to keep.
      </p>
      <p>
        Grid and its spacing, transparency, onion skin, loop, panel layout and saved layouts, brush and fill options,
        theme, interface scale and window size are remembered between sessions. A new sprite starts with the
        default palette, and opening a project brings back the palette saved in it.
      </p>
      <h3>Recovery</h3>
      <p>
        Unsaved work in every tab is copied to recovery files every 30 seconds (adjustable in Preferences), and when
        Sprixel closes. If Sprixel crashes or closes with unsaved changes, it offers to restore them the next time it
        starts, each in its own tab. Quit (<kbd>Ctrl+Q</kbd>) asks about each tab with unsaved changes in turn.
      </p>
      <p>
        Closing the window with its title-bar button can't show the save prompt. Sprixel keeps your unsaved work as a
        recovery copy instead. Use <kbd>Ctrl+Q</kbd> or File › Quit to be asked first.
      </p>
      <h3>Files Sprixel keeps on Linux</h3>
      <table className="docs-table">
        <thead>
          <tr>
            <th>What</th>
            <th>Where</th>
          </tr>
        </thead>
        <tbody>
          <tr>
            <td>Settings and saved layouts</td>
            <td>
              <code>~/.config/sprixel/settings.conf</code> (or <code>$XDG_CONFIG_HOME/sprixel/</code>)
            </td>
          </tr>
          <tr>
            <td>Recent files, open tabs and the last file</td>
            <td>
              <code>~/.local/state/sprixel/history.json</code> (or <code>$XDG_STATE_HOME/sprixel/</code>)
            </td>
          </tr>
          <tr>
            <td>Custom themes</td>
            <td>
              <code>~/.config/sprixel/themes/*.theme</code>
            </td>
          </tr>
          <tr>
            <td>Palette presets</td>
            <td>
              <code>.gpl</code> or <code>.hex</code> files in <code>~/.local/share/sprixel/palettes/</code>
            </td>
          </tr>
          <tr>
            <td>Recovery copies of unsaved work</td>
            <td>
              <code>~/.local/state/sprixel/recovery-N.sprixel</code> and <code>recovery-N.txt</code>, one pair per unsaved
              tab
            </td>
          </tr>
        </tbody>
      </table>
      <p>
        On Windows these are kept in <code>%APPDATA%\Sprixel</code>. The settings file holds plain{' '}
        <code>key = value</code> lines and is rewritten when Sprixel exits.
      </p>
      </>
    ),
  },
  {
    id: 'shortcuts',
    title: 'Keyboard shortcuts',
    keywords: 'keyboard key shortcut ctrl alt shift',
    body: (
      <>
      <p>
        This is the main set. Press <kbd>F1</kbd> inside Sprixel for the full list.
      </p>
      <table className="docs-table">
        <tbody>
          <tr>
            <td>New / Open / Save / Save As</td>
            <td>
              <kbd>Ctrl+N</kbd> / <kbd>Ctrl+O</kbd> / <kbd>Ctrl+S</kbd> / <kbd>Ctrl+Shift+S</kbd>
            </td>
          </tr>
          <tr>
            <td>Export PNG</td>
            <td>
              <kbd>Ctrl+Shift+E</kbd>
            </td>
          </tr>
          <tr>
            <td>Undo / Redo</td>
            <td>
              <kbd>Ctrl+Z</kbd> / <kbd>Ctrl+Y</kbd> (or <kbd>Ctrl+Shift+Z</kbd>)
            </td>
          </tr>
          <tr>
            <td>Cut / Copy / Paste / Delete</td>
            <td>
              <kbd>Ctrl+X</kbd> / <kbd>Ctrl+C</kbd> / <kbd>Ctrl+V</kbd> / <kbd>Del</kbd>
            </td>
          </tr>
          <tr>
            <td>Select all / Deselect</td>
            <td>
              <kbd>Ctrl+A</kbd> / <kbd>Ctrl+D</kbd> (or <kbd>Esc</kbd>)
            </td>
          </tr>
          <tr>
            <td>Nudge selection, drop floating pixels</td>
            <td>
              Arrow keys, <kbd>Enter</kbd>
            </td>
          </tr>
          <tr>
            <td>Brush size smaller / bigger</td>
            <td>
              <kbd>[</kbd> / <kbd>]</kbd>
            </td>
          </tr>
          <tr>
            <td>Swap primary and secondary colour</td>
            <td>
              <kbd>X</kbd>
            </td>
          </tr>
          <tr>
            <td>Pick a colour while drawing</td>
            <td>
              <kbd>Alt</kbd>+click
            </td>
          </tr>
          <tr>
            <td>Straight line from the last point</td>
            <td>
              <kbd>Shift</kbd>+click
            </td>
          </tr>
          <tr>
            <td>Square, circle or 45° line</td>
            <td>
              <kbd>Shift</kbd>+drag
            </td>
          </tr>
          <tr>
            <td>Pan</td>
            <td>
              <kbd>Space</kbd>+drag, middle drag, or the Hand tool
            </td>
          </tr>
          <tr>
            <td>Zoom in / out, fit, actual size</td>
            <td>
              <kbd>+</kbd> / <kbd>-</kbd> or mouse wheel, <kbd>Ctrl+0</kbd>, <kbd>Ctrl+1</kbd>
            </td>
          </tr>
          <tr>
            <td>Grid, snap to grid, onion skin</td>
            <td>
              <kbd>Ctrl+G</kbd>, <kbd>Ctrl+Shift+G</kbd>, <kbd>F3</kbd>
            </td>
          </tr>
          <tr>
            <td>New / duplicate / merge down / rename layer</td>
            <td>
              <kbd>Ctrl+Shift+N</kbd> / <kbd>Ctrl+J</kbd> / <kbd>Ctrl+E</kbd> / <kbd>F2</kbd>
            </td>
          </tr>
          <tr>
            <td>Move layer up / down</td>
            <td>
              <kbd>Ctrl+]</kbd> / <kbd>Ctrl+[</kbd>
            </td>
          </tr>
          <tr>
            <td>New / duplicate / delete frame</td>
            <td>
              <kbd>Alt+N</kbd> / <kbd>Alt+D</kbd> / <kbd>Alt+Del</kbd>
            </td>
          </tr>
          <tr>
            <td>Previous / next frame, first / last frame</td>
            <td>
              <kbd>,</kbd> / <kbd>.</kbd>, <kbd>Home</kbd> / <kbd>End</kbd>
            </td>
          </tr>
          <tr>
            <td>Play / pause</td>
            <td>
              <kbd>Enter</kbd>
            </td>
          </tr>
          <tr>
            <td>Close tab / reopen closed tab</td>
            <td>
              <kbd>Ctrl+W</kbd> / <kbd>Ctrl+Shift+T</kbd>
            </td>
          </tr>
          <tr>
            <td>Next / previous tab</td>
            <td>
              <kbd>Ctrl+Tab</kbd> / <kbd>Ctrl+Shift+Tab</kbd> (or <kbd>Ctrl+PageDown</kbd> / <kbd>Ctrl+PageUp</kbd>)
            </td>
          </tr>
          <tr>
            <td>Search commands</td>
            <td>
              <kbd>Ctrl+K</kbd> (or <kbd>Ctrl+Shift+P</kbd>)
            </td>
          </tr>
          <tr>
            <td>Preferences / Quit</td>
            <td>
              <kbd>Ctrl+,</kbd> / <kbd>Ctrl+Q</kbd>
            </td>
          </tr>
        </tbody>
      </table>
      </>
    ),
  },
  {
    id: 'mouse',
    title: 'Mouse shortcuts',
    keywords: 'mouse click drag double right wheel',
    body: (
      <>
      <ul>
        <li>
          <strong>Layers:</strong> drag a layer up or down to reorder it.
        </li>
        <li>
          <strong>Frames:</strong> drag a frame left or right to reorder it. Double-click to set its duration, or
          right-click for the frame menu. Shift-click selects the frames from the last one clicked to this one.
        </li>
        <li>
          <strong>Palette:</strong> click a swatch for the primary colour, right-click for the secondary, and
          double-click to edit it.
        </li>
        <li>
          <strong>Colour chips:</strong> click the primary chip to edit it, or the secondary chip to swap.
        </li>
        <li>
          <strong>Size control:</strong> scroll the mouse wheel over it to change the brush size.
        </li>
      </ul>
      </>
    ),
  },
  {
    id: 'format',
    title: 'File format',
    keywords: 'file format version zlib sprixel binary',
    body: (
      <>
      <p>
        A <code>.sprixel</code> file has three parts: the magic <code>SPRX</code>, a little-endian <code>u32</code>{' '}
        version (currently 8), and a zlib stream. The stream holds the sprite size, the layers, the frames, the
        background colour, the guides, the palette and the animations. Each frame stores its duration, one raw RGBA
        picture per layer, and its hidden and linked layers.
      </p>
      <p>
        Files from earlier versions still open, so older projects load without changes. The exact layout of every
        version is in <code>src/formats.rs</code> in the repository.
      </p>
      </>
    ),
  },
  {
    id: 'command-line',
    title: 'Command line',
    keywords: 'command line terminal screenshot argument',
    body: (
      <>
      <pre>
        <code>{`sprixel                         # start with an empty sprite
sprixel art.png                 # open a .sprixel project or import a PNG
sprixel --screenshot out.png    # render the editor to an image without a window
sprixel --screenshot out.png art.sprixel`}</code>
      </pre>
      <p>
        The <code>--screenshot</code> option renders one frame of the interface at 1280 × 820, optionally with a file
        open. It is how the images on this site are made.
      </p>
      </>
    ),
  },
  {
    id: 'licence',
    title: 'Licence and scope',
    keywords: 'licence license gpl free github issues',
    body: (
      <>
      <p>
        Sprixel is free software, licensed under GPL-3.0. It is an independent implementation inspired by common
        pixel-art editor workflows, and it does not contain source code from other editors.
      </p>
      <p>
        The full README is on{' '}
        <a href="https://github.com/CreativeCodeCat/Sprixel/blob/main/README.md">GitHub</a>. Report problems and
        request features on the <a href="https://github.com/CreativeCodeCat/Sprixel/issues">issue tracker</a>.
      </p>
      <p>
        <a className="button ghost small" href={withBase('/')}>
          Back to home
        </a>
      </p>
      </>
    ),
  },
];

export default function Docs() {
  return (
    <div className="docs-page">
      <DocsTabs active="docs" />
      <div className="docs-intro">
        <h1>Documentation</h1>
        <p>
          Sprixel is a pixel-art and animation editor. This page covers how to use it. Press <kbd>F1</kbd> inside
          Sprixel for the full list of shortcuts.
        </p>
      </div>
      <DocsBrowser sections={SECTIONS} />
    </div>
  );
}
