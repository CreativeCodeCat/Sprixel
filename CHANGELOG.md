# Changelog

All notable changes to this project will be documented in this file. See [conventional commits](https://www.conventionalcommits.org/) for commit guidelines.

## [v0.4.4 → Unreleased](https://github.com/Sprixel-Org/Sprixel/tree/main) - In Development

### :sparkles: Enhancements:

* add Sprixel's own file selector for Open and Save ([674e409](https://github.com/Sprixel-Org/Sprixel/commit/674e409))
* add Arctic, Autumn, Cherry Blossom and Coffee built-in themes ([76161be](https://github.com/Sprixel-Org/Sprixel/commit/76161be))
* run large filters and colour changes on a worker thread ([5e32d5e](https://github.com/Sprixel-Org/Sprixel/commit/5e32d5e))
* blend thumbnail pixels in runs of one colour ([d0e4502](https://github.com/Sprixel-Org/Sprixel/commit/d0e4502))
* draw neighbouring tiling cells of one colour as one block ([640c618](https://github.com/Sprixel-Org/Sprixel/commit/640c618))
* draw the zoomed-out view as one picture ([f6f23b8](https://github.com/Sprixel-Org/Sprixel/commit/f6f23b8))
* Preferences choices as dropdowns ([2f040b0](https://github.com/Sprixel-Org/Sprixel/commit/2f040b0))

### :bug: Bug Fixes:

* light only one menu row while the pointer moves between rows ([8af7820](https://github.com/Sprixel-Org/Sprixel/commit/8af7820))

### :books: Documentation:

* record that the interface is rebuilt each frame by design ([ecb4653](https://github.com/Sprixel-Org/Sprixel/commit/ecb4653))
* blog post for Sprixel 0.4.4 ([2aebd09](https://github.com/Sprixel-Org/Sprixel/commit/2aebd09))

### :gear: Meta:

* list 0.4.4 for the update check ([ccd2c42](https://github.com/Sprixel-Org/Sprixel/commit/ccd2c42))

## [Sprixel 0.4.4](https://github.com/Sprixel-Org/Sprixel/tree/v0.4.4) - (23, December 2026)

### :sparkles: Enhancements:

* build the sprite sheet export on its export thread ([45be022](https://github.com/Sprixel-Org/Sprixel/commit/45be022))
* pack the texture atlas on its export thread ([9835581](https://github.com/Sprixel-Org/Sprixel/commit/9835581))
* composite image, sequence and layer exports on the export thread ([0caa618](https://github.com/Sprixel-Org/Sprixel/commit/0caa618))
* shade large canvas views on several threads ([63c6bf5](https://github.com/Sprixel-Org/Sprixel/commit/63c6bf5))
* bound the filtered layer cache by bytes instead of by entries ([c3f95fe](https://github.com/Sprixel-Org/Sprixel/commit/c3f95fe))
* draw a sprite from its CPU pixels when its GPU textures would be too large ([d24570e](https://github.com/Sprixel-Org/Sprixel/commit/d24570e))
* composite only the shown part of the sprite for the tiling preview ([1553608](https://github.com/Sprixel-Org/Sprixel/commit/1553608))
* work out only the shown pixels of a zoomed-out sprite ([89a7454](https://github.com/Sprixel-Org/Sprixel/commit/89a7454))
* keep filtered layer cels between frames on the software path ([8ef2f19](https://github.com/Sprixel-Org/Sprixel/commit/8ef2f19))
* blend only the visible part of the sprite on the software path ([cd5ac34](https://github.com/Sprixel-Org/Sprixel/commit/cd5ac34))
* draw interface text from the icon atlas ([3609d3c](https://github.com/Sprixel-Org/Sprixel/commit/3609d3c))
* redraw only the changed part of the sprite on the GPU ([df49925](https://github.com/Sprixel-Org/Sprixel/commit/df49925))
* draw the sprite's layers, effects and onion skin on the GPU ([9a3d1c8](https://github.com/Sprixel-Org/Sprixel/commit/9a3d1c8))
* run the nine effect filters on the GPU ([3e7679d](https://github.com/Sprixel-Org/Sprixel/commit/3e7679d))
* blend layers on the GPU with all fifteen blend modes ([698d324](https://github.com/Sprixel-Org/Sprixel/commit/698d324))
* draw the visible sprite as one picture instead of one fill per pixel ([a63631f](https://github.com/Sprixel-Org/Sprixel/commit/a63631f))
* replay each frame's draw list on the GPU ([3d007e8](https://github.com/Sprixel-Org/Sprixel/commit/3d007e8))
* store pictures in 16 by 16 tiles so empty areas and undo steps cost less ([723d00a](https://github.com/Sprixel-Org/Sprixel/commit/723d00a))
* write every image export on a background thread, and hide image pixels behind methods ([b763a36](https://github.com/Sprixel-Org/Sprixel/commit/b763a36))
* write exports and autosave copies on background threads ([e5e0795](https://github.com/Sprixel-Org/Sprixel/commit/e5e0795))
* save projects on a background thread and cap closed tabs' memory ([fe5e952](https://github.com/Sprixel-Org/Sprixel/commit/fe5e952))
* convert batch files on several threads ([5e2d510](https://github.com/Sprixel-Org/Sprixel/commit/5e2d510))
* frame rate and VSync settings in Preferences ([3c3a634](https://github.com/Sprixel-Org/Sprixel/commit/3c3a634))
* update only changed framebuffer regions ([18f4e58](https://github.com/Sprixel-Org/Sprixel/commit/18f4e58))
* add wgpu presentation with software fallback ([6da387c](https://github.com/Sprixel-Org/Sprixel/commit/6da387c))
* refresh homepage screenshots ([13ef71b](https://github.com/Sprixel-Org/Sprixel/commit/13ef71b))
* add Recovery Manager and autosave history ([67dac88](https://github.com/Sprixel-Org/Sprixel/commit/67dac88))
* keep the previous project version as an automatic backup ([9a552a8](https://github.com/Sprixel-Org/Sprixel/commit/9a552a8))
* add rules for AI agents in Sprixel ([4b52e99](https://github.com/Sprixel-Org/Sprixel/commit/4b52e99))
* history steps share the cels they don't change ([0c21210](https://github.com/Sprixel-Org/Sprixel/commit/0c21210))
* pen pressure sets the brush opacity, and a Preferences row sets the pen barrel button ([0de7693](https://github.com/Sprixel-Org/Sprixel/commit/0de7693))
* check for updates on launch and from the About window ([355a302](https://github.com/Sprixel-Org/Sprixel/commit/355a302))
* regroup the menus in Aseprite order and add Help links ([ad655fa](https://github.com/Sprixel-Org/Sprixel/commit/ad655fa))
* repeat cells copy each stroke into every cell of a grid ([6d6f754](https://github.com/Sprixel-Org/Sprixel/commit/6d6f754))
* pen pressure sets the spray and airbrush size ([053dbe6](https://github.com/Sprixel-Org/Sprixel/commit/053dbe6))
* two fingers pan the view and pinch to zoom it ([fec2faa](https://github.com/Sprixel-Org/Sprixel/commit/fec2faa))
* pen barrel button can be given an action ([fd0db3d](https://github.com/Sprixel-Org/Sprixel/commit/fd0db3d))
* back and forward button rows appear on use, with a checkbox to show or hide them ([2fd4a17](https://github.com/Sprixel-Org/Sprixel/commit/2fd4a17))
* back and forward mouse buttons can be given an action ([b17722d](https://github.com/Sprixel-Org/Sprixel/commit/b17722d))

### :bug: Bug Fixes:

* replace exports and settings atomically ([7aced3d](https://github.com/Sprixel-Org/Sprixel/commit/7aced3d))
* replace project and recovery files atomically ([f0497fb](https://github.com/Sprixel-Org/Sprixel/commit/f0497fb))
* clear stale input after focus loss ([f4dabcd](https://github.com/Sprixel-Org/Sprixel/commit/f4dabcd))
* cancel pending touch press on second finger ([d8186dc](https://github.com/Sprixel-Org/Sprixel/commit/d8186dc))
* respect zero degree pen rotation ([2246caa](https://github.com/Sprixel-Org/Sprixel/commit/2246caa))

### :books: Documentation:

* mark input mappings and custom mouse bindings done; pen items in progress ([970b511](https://github.com/Sprixel-Org/Sprixel/commit/970b511))
* update tablet support status ([0fb3ad2](https://github.com/Sprixel-Org/Sprixel/commit/0fb3ad2))
* release steps include keeping the update list current ([14ff10d](https://github.com/Sprixel-Org/Sprixel/commit/14ff10d))

### :gear: Meta:

* list every release in versions.json and mark 0.4.3 latest ([a87063f](https://github.com/Sprixel-Org/Sprixel/commit/a87063f))
* bump to 0.4.4 ([caaff01](https://github.com/Sprixel-Org/Sprixel/commit/caaff01))

### :test_tube: Tests:

* confirm saves in the status bar and keep the unsaved marker when a save fails ([bba5935](https://github.com/Sprixel-Org/Sprixel/commit/bba5935))
* cover project damage, save backups, recovery history and the Recovery Manager ([99b325d](https://github.com/Sprixel-Org/Sprixel/commit/99b325d))
* verify independent pen barrel settings ([85a7ef5](https://github.com/Sprixel-Org/Sprixel/commit/85a7ef5))
* cover second pen barrel mapping ([978b65b](https://github.com/Sprixel-Org/Sprixel/commit/978b65b))
* mirror and repeat cells mirror inside every cell ([5b673fb](https://github.com/Sprixel-Org/Sprixel/commit/5b673fb))

### :office: Infrastructure & Ops:

* publish the release list for the update check ([dd1959b](https://github.com/Sprixel-Org/Sprixel/commit/dd1959b))

## [Sprixel 0.4.3](https://github.com/Sprixel-Org/Sprixel/tree/v0.4.3) - (22, December 2026)

### :sparkles: Enhancements:

* shortcut reassignment prompt, a Change a Shortcut dialog and a full F1 list ([34aadd0](https://github.com/Sprixel-Org/Sprixel/commit/34aadd0))
* submenus nest, Change a Shortcut dialog, and every menu command can take a shortcut ([0040660](https://github.com/Sprixel-Org/Sprixel/commit/0040660))
* Wayland pen tilt, rotation and eraser end ([0cb93a9](https://github.com/Sprixel-Org/Sprixel/commit/0cb93a9))
* touch input and pen pressure that sets the Brush size ([3511df8](https://github.com/Sprixel-Org/Sprixel/commit/3511df8))
* F1 shortcut list with one row per key, sections and a filter ([29a62a6](https://github.com/Sprixel-Org/Sprixel/commit/29a62a6))
* shortcut editor and shortcut profiles ([2419924](https://github.com/Sprixel-Org/Sprixel/commit/2419924))
* rebindable shortcuts (editor not yet built) ([0bc9187](https://github.com/Sprixel-Org/Sprixel/commit/0bc9187))
* canvas-only mode, quick preview, mouse settings and recent tools ([b543909](https://github.com/Sprixel-Org/Sprixel/commit/b543909))
* command-line pipeline for converting, scripting and resizing ([1241cb1](https://github.com/Sprixel-Org/Sprixel/commit/1241cb1))
* plugins with permissions, commands, effects and tools ([097c225](https://github.com/Sprixel-Org/Sprixel/commit/097c225))
* Lua scripting with the sprixel API ([9a7a1e4](https://github.com/Sprixel-Org/Sprixel/commit/9a7a1e4))
* font preview in the Text tool's options bar ([d58f836](https://github.com/Sprixel-Org/Sprixel/commit/d58f836))
* BDF bitmap fonts and font import ([d3dd3b8](https://github.com/Sprixel-Org/Sprixel/commit/d3dd3b8))
* text alignment and moving text while typing ([20923be](https://github.com/Sprixel-Org/Sprixel/commit/20923be))
* History panel and transactions ([a846d14](https://github.com/Sprixel-Org/Sprixel/commit/a846d14))
* branching undo history with named steps ([a6138b8](https://github.com/Sprixel-Org/Sprixel/commit/a6138b8))
* unlimited undo history option ([9f4cbc0](https://github.com/Sprixel-Org/Sprixel/commit/9f4cbc0))
* non-destructive layer effects (format version 27) ([5a0edd7](https://github.com/Sprixel-Org/Sprixel/commit/5a0edd7))
* effect pipeline ([49d7e05](https://github.com/Sprixel-Org/Sprixel/commit/49d7e05))
* live preview in filter dialogs ([4f8c321](https://github.com/Sprixel-Org/Sprixel/commit/4f8c321))
* gradient map, ordered dither and custom kernel filters ([4b25441](https://github.com/Sprixel-Org/Sprixel/commit/4b25441))
* colour balance, and noise, outline, drop shadow and glow filters ([b1b09f8](https://github.com/Sprixel-Org/Sprixel/commit/b1b09f8))
* posterize, and Edit > Filters with sharpen, blur and pixelate ([c6a8f88](https://github.com/Sprixel-Org/Sprixel/commit/c6a8f88))
* animated GIF import and batch conversion ([2b36ac1](https://github.com/Sprixel-Org/Sprixel/commit/2b36ac1))
* show the logo beside the About Sprixel title ([287d567](https://github.com/Sprixel-Org/Sprixel/commit/287d567))
* BMP, TGA, JPEG and PCX images, image sequences and selected exports ([4fa936b](https://github.com/Sprixel-Org/Sprixel/commit/4fa936b))
* tile grid toggle, tile size, and text selection in dialogs ([259c984](https://github.com/Sprixel-Org/Sprixel/commit/259c984))
* slices with a Slice tool, JSON import and export, and texture atlas ([9511d74](https://github.com/Sprixel-Org/Sprixel/commit/9511d74))
* release download cards with Download buttons ([4b6e103](https://github.com/Sprixel-Org/Sprixel/commit/4b6e103))
* download files at the top of release posts ([45b742f](https://github.com/Sprixel-Org/Sprixel/commit/45b742f))
* preview the tile a click will place on the canvas ([6bd6b48](https://github.com/Sprixel-Org/Sprixel/commit/6bd6b48))
* tiles panel for the tilemap's tiles ([b8f102a](https://github.com/Sprixel-Org/Sprixel/commit/b8f102a))
* tiled drawing with a 3 × 3 tile preview ([bb45fb4](https://github.com/Sprixel-Org/Sprixel/commit/bb45fb4))
* tilemap export, tile names and block transforms (format version 25) ([db40b80](https://github.com/Sprixel-Org/Sprixel/commit/db40b80))
* flip and rotate tiles (format version 24) ([2d96d39](https://github.com/Sprixel-Org/Sprixel/commit/2d96d39))
* import a tile sheet as the tileset ([db05e97](https://github.com/Sprixel-Org/Sprixel/commit/db05e97))
* multi-cel selection with Ctrl-click ([fc10686](https://github.com/Sprixel-Org/Sprixel/commit/fc10686))
* multi-layer selection with Ctrl-click ([497a94e](https://github.com/Sprixel-Org/Sprixel/commit/497a94e))
* multi-frame selection with Ctrl-click ([fc4caa1](https://github.com/Sprixel-Org/Sprixel/commit/fc4caa1))
* timeline zoom, cel and tag edge dragging, cel thumbnails in the grid ([5b991b7](https://github.com/Sprixel-Org/Sprixel/commit/5b991b7))
* preview in its own window ([f1894c4](https://github.com/Sprixel-Org/Sprixel/commit/f1894c4))
* cel editing, animation sections, per-section loop and tag colours ([fff55f6](https://github.com/Sprixel-Org/Sprixel/commit/fff55f6))
* onion skin modes, red/blue and in front ([67d9c58](https://github.com/Sprixel-Org/Sprixel/commit/67d9c58))
* onion skin current layer only ([18ad436](https://github.com/Sprixel-Org/Sprixel/commit/18ad436))
* loop the onion skin through a chosen frame tag ([174d0f9](https://github.com/Sprixel-Org/Sprixel/commit/174d0f9))
* step the onion skin opacity in 5% steps ([19db60b](https://github.com/Sprixel-Org/Sprixel/commit/19db60b))
* tint the onion skin with a chosen colour ([0099b93](https://github.com/Sprixel-Org/Sprixel/commit/0099b93))
* reset the onion skin to its first values ([0528dd5](https://github.com/Sprixel-Org/Sprixel/commit/0528dd5))
* playback speed from 10% to 400% ([8e6cebc](https://github.com/Sprixel-Org/Sprixel/commit/8e6cebc))
* set the frame rate of the selected frames ([9ce8c62](https://github.com/Sprixel-Org/Sprixel/commit/9ce8c62))
* play an animation backwards or ping-pong, and fix backwards tags ([7630e26](https://github.com/Sprixel-Org/Sprixel/commit/7630e26))
* stop playback and return to the frame it started from ([cee3ce9](https://github.com/Sprixel-Org/Sprixel/commit/cee3ce9))
* reverse the order of the selected frames ([6544cdf](https://github.com/Sprixel-Org/Sprixel/commit/6544cdf))
* confirm before deleting a folder and wrap long dialog text ([594563e](https://github.com/Sprixel-Org/Sprixel/commit/594563e))
* move layers out of folders by dropping on folder edges and add layers outside folders ([fb31868](https://github.com/Sprixel-Org/Sprixel/commit/fb31868))
* copy a frame and paste it as a new frame ([de513e0](https://github.com/Sprixel-Org/Sprixel/commit/de513e0))
* drag layers left to take them out of their folder ([295e539](https://github.com/Sprixel-Org/Sprixel/commit/295e539))
* the Tile tool copies tiles onto ordinary layers ([49be7fd](https://github.com/Sprixel-Org/Sprixel/commit/49be7fd))

### :bug: Bug Fixes:

* refuse --convert over the input under another path ([f936c43](https://github.com/Sprixel-Org/Sprixel/commit/f936c43))
* keep palette swatch alpha when reading GIMP .gpl files ([45d6e51](https://github.com/Sprixel-Org/Sprixel/commit/45d6e51))
* replace anchor tag with Link component for navigation ([eaa2ce1](https://github.com/Sprixel-Org/Sprixel/commit/eaa2ce1))
* remove unused formatDate import from release handling ([a69efea](https://github.com/Sprixel-Org/Sprixel/commit/a69efea))
* erased tilemap cells show the empty tile ([2f10862](https://github.com/Sprixel-Org/Sprixel/commit/2f10862))

### :books: Documentation:

* blog post for Sprixel 0.4.3 ([2cafb2e](https://github.com/Sprixel-Org/Sprixel/commit/2cafb2e))
* devlog post on work toward 0.4.3 ([459a4e4](https://github.com/Sprixel-Org/Sprixel/commit/459a4e4))
* bring LAYOUT.md in line with the source tree ([c6eaa41](https://github.com/Sprixel-Org/Sprixel/commit/c6eaa41))
* remove FLI and FLC from the TODO ([31ab1b2](https://github.com/Sprixel-Org/Sprixel/commit/31ab1b2))
* add contributing guide and code of conduct CONTRIBUTING.md covers reporting bugs, the clean-room rule, the checks CI runs, commit types and pull requests. CODE_OF_CONDUCT.md adapts the Contributor Covenant 2.1 (CC BY 4.0). ([110d7a5](https://github.com/Sprixel-Org/Sprixel/commit/110d7a5))
* blog post for Sprixel 0.4.2 ([221ee58](https://github.com/Sprixel-Org/Sprixel/commit/221ee58))

### :gear: Meta:

* bump to 0.4.3 ([07442de](https://github.com/Sprixel-Org/Sprixel/commit/07442de))

## [Sprixel 0.4.2](https://github.com/Sprixel-Org/Sprixel/tree/v0.4.2) - (21, December 2026)

### :sparkles: Enhancements:

* frame tags can play forwards, backwards or ping-pong ([f7e2941](https://github.com/Sprixel-Org/Sprixel/commit/f7e2941))
* import a PNG as a reference layer ([d80d4ca](https://github.com/Sprixel-Org/Sprixel/commit/d80d4ca))
* Aseprite tilemaps come in as tilemaps ([a734789](https://github.com/Sprixel-Org/Sprixel/commit/a734789))
* scroll a long tileset, and remove unused tiles ([61b3bde](https://github.com/Sprixel-Org/Sprixel/commit/61b3bde))
* drop files on the window under Wayland ([5337d80](https://github.com/Sprixel-Org/Sprixel/commit/5337d80))
* import and export layers, and drop files on the window ([35b1846](https://github.com/Sprixel-Org/Sprixel/commit/35b1846))
* group more of the top menus into submenus ([82a193d](https://github.com/Sprixel-Org/Sprixel/commit/82a193d))
* copy and paste layers ([66dcb32](https://github.com/Sprixel-Org/Sprixel/commit/66dcb32))
* Tile tool for painting tilemap layers ([30f9903](https://github.com/Sprixel-Org/Sprixel/commit/30f9903))
* add tilemap functionality to layers ([8b45129](https://github.com/Sprixel-Org/Sprixel/commit/8b45129))
* background layers ([587d620](https://github.com/Sprixel-Org/Sprixel/commit/587d620))
* reference layers ([dd3a839](https://github.com/Sprixel-Org/Sprixel/commit/dd3a839))
* layer properties dialog ([4768309](https://github.com/Sprixel-Org/Sprixel/commit/4768309))
* layer blend modes ([2b49cf7](https://github.com/Sprixel-Org/Sprixel/commit/2b49cf7))
* shorten the palette menu ([05c12cb](https://github.com/Sprixel-Org/Sprixel/commit/05c12cb))
* include palette animation in GIF and sprite-sheet exports ([0644e95](https://github.com/Sprixel-Org/Sprixel/commit/0644e95))
* undo every palette edit ([046afc6](https://github.com/Sprixel-Org/Sprixel/commit/046afc6))
* recolour palette swatches per frame ([3c7266d](https://github.com/Sprixel-Org/Sprixel/commit/3c7266d))
* cycle palette colours in the preview ([76cd7a2](https://github.com/Sprixel-Org/Sprixel/commit/76cd7a2))
* flatten the image into one layer ([a5083c5](https://github.com/Sprixel-Org/Sprixel/commit/a5083c5))
* drop a palette swatch on the canvas to recolour ([a4a5eb4](https://github.com/Sprixel-Org/Sprixel/commit/a4a5eb4))
* bring back replaced palettes, and group the palette menu ([7884b85](https://github.com/Sprixel-Org/Sprixel/commit/7884b85))
* group palette swatches into named sections ([bfeee69](https://github.com/Sprixel-Org/Sprixel/commit/bfeee69))
* rename and delete palettes you saved ([a569fea](https://github.com/Sprixel-Org/Sprixel/commit/a569fea))
* save the current palette as a named preset ([20f4d60](https://github.com/Sprixel-Org/Sprixel/commit/20f4d60))
* lock the palette so its colours cannot be changed ([8131a6b](https://github.com/Sprixel-Org/Sprixel/commit/8131a6b))
* make palette swatches about two-thirds of their old size ([3d5f538](https://github.com/Sprixel-Org/Sprixel/commit/3d5f538))
* resize the palette to a chosen number of swatches ([4bcf212](https://github.com/Sprixel-Org/Sprixel/commit/4bcf212))
* add a colour ramp from the primary to the secondary colour ([da2d1d8](https://github.com/Sprixel-Org/Sprixel/commit/da2d1d8))
* generate a palette from the sprite, and group the palette menu ([2bc4808](https://github.com/Sprixel-Org/Sprixel/commit/2bc4808))
* group the top menus into submenus ([7e8fdb6](https://github.com/Sprixel-Org/Sprixel/commit/7e8fdb6))
* reduce the sprite to a set number of colours ([683ca30](https://github.com/Sprixel-Org/Sprixel/commit/683ca30))
* replace a palette swatch across the sprite ([309cad6](https://github.com/Sprixel-Org/Sprixel/commit/309cad6))
* HSV and alpha sliders in the colour editor ([79dda6c](https://github.com/Sprixel-Org/Sprixel/commit/79dda6c))
* copy and paste palette colours ([1dbef87](https://github.com/Sprixel-Org/Sprixel/commit/1dbef87))
* frame tags that play in the preview ([7270ca3](https://github.com/Sprixel-Org/Sprixel/commit/7270ca3))
* layer folders, with timeline eyes coloured by cel content ([afeb364](https://github.com/Sprixel-Org/Sprixel/commit/afeb364))
* reorder palette colours by dragging them ([038f07c](https://github.com/Sprixel-Org/Sprixel/commit/038f07c))
* sort the palette by hue or lightness ([90a1945](https://github.com/Sprixel-Org/Sprixel/commit/90a1945))
* save grayscale mode with the sprite (format version 12) ([073f47d](https://github.com/Sprixel-Org/Sprixel/commit/073f47d))
* indexed colour mode and sRGB conversion on import ([dd3a371](https://github.com/Sprixel-Org/Sprixel/commit/dd3a371))

### :bug: Bug Fixes:

* the Windows build no longer warns about Wayland-only code ([0de9bee](https://github.com/Sprixel-Org/Sprixel/commit/0de9bee))
* a submenu closes when you move to another menu ([8ecd196](https://github.com/Sprixel-Org/Sprixel/commit/8ecd196))
* the Tile tool's options no longer overlap their hint ([863c831](https://github.com/Sprixel-Org/Sprixel/commit/863c831))
* file dialogs no longer freeze the window ([21e6f5e](https://github.com/Sprixel-Org/Sprixel/commit/21e6f5e))
* dropped images land where dropped and fit the sprite ([b6f47f9](https://github.com/Sprixel-Org/Sprixel/commit/b6f47f9))
* a locked palette also refuses undo and redo that would change it ([d0987f9](https://github.com/Sprixel-Org/Sprixel/commit/d0987f9))

### :books: Documentation:

* Aseprite tilemap layers are imported as pixels ([2cee35e](https://github.com/Sprixel-Org/Sprixel/commit/2cee35e))
* link the website from the README ([45160b9](https://github.com/Sprixel-Org/Sprixel/commit/45160b9))
* add the 0.4.1 release post with the colour wheel screenshot ([d04ff91](https://github.com/Sprixel-Org/Sprixel/commit/d04ff91))

### :gear: Meta:

* bump to 0.4.2 ([26830d4](https://github.com/Sprixel-Org/Sprixel/commit/26830d4))

### :office: Infrastructure & Ops:

* point repository links at Sprixel-Org ([466c05c](https://github.com/Sprixel-Org/Sprixel/commit/466c05c))

## [Sprixel 0.4.1](https://github.com/Sprixel-Org/Sprixel/tree/v0.4.1) - (20, December 2026)

### :sparkles: Enhancements:

* save colour profile names in .sprixel (format version 10) ([e885174](https://github.com/Sprixel-Org/Sprixel/commit/e885174))
* show the colour profile name of an imported PNG in Sprite Properties ([98a4293](https://github.com/Sprixel-Org/Sprixel/commit/98a4293))
* keep settings in settings.lua, a grouped and sorted Lua table ([daaa6af](https://github.com/Sprixel-Org/Sprixel/commit/daaa6af))
* Sprite > Grayscale Mode turns new colours grey for the session ([ae79ad9](https://github.com/Sprixel-Org/Sprixel/commit/ae79ad9))
* Sprite > Convert to Grayscale, one undo step ([e351587](https://github.com/Sprixel-Org/Sprixel/commit/e351587))
* colour history row above the palette ([ba1260f](https://github.com/Sprixel-Org/Sprixel/commit/ba1260f))
* Edit > Replace Colour to swap one exact colour for another ([c15e8ea](https://github.com/Sprixel-Org/Sprixel/commit/c15e8ea))
* red, green and blue sliders in the colour picker ([ca3e1de](https://github.com/Sprixel-Org/Sprixel/commit/ca3e1de))
* colour wheel mode for the colour picker ([7ff424c](https://github.com/Sprixel-Org/Sprixel/commit/7ff424c))
* show the time of day on blog posts ([04e08c9](https://github.com/Sprixel-Org/Sprixel/commit/04e08c9))
* HSL mode for the colour picker square ([239af60](https://github.com/Sprixel-Org/Sprixel/commit/239af60))
* recent colours row above the palette ([cd32383](https://github.com/Sprixel-Org/Sprixel/commit/cd32383))
* Add complementary, analogous and triadic colours to the palette ([521e46d](https://github.com/Sprixel-Org/Sprixel/commit/521e46d))
* Colour adjustments for the selection: invert, desaturate, brightness, contrast, hue, saturation, gamma ([85e5040](https://github.com/Sprixel-Org/Sprixel/commit/85e5040))
* Tidy the site footer into one row ([71663a1](https://github.com/Sprixel-Org/Sprixel/commit/71663a1))
* Drag handles for Free Transform and Perspective ([2243089](https://github.com/Sprixel-Org/Sprixel/commit/2243089))
* Reserve scrollbar space so the header does not shift between pages ([e5c7ae9](https://github.com/Sprixel-Org/Sprixel/commit/e5c7ae9))
* Match the downloads and changelog width to the home page ([e8b0fd7](https://github.com/Sprixel-Org/Sprixel/commit/e8b0fd7))
* transformations for selections, perspective, smooth scaling and flip scope ([e6bd845](https://github.com/Sprixel-Org/Sprixel/commit/e6bd845))

### :bug: Bug Fixes:

* Serve the website from the root of its custom domain ([f581785](https://github.com/Sprixel-Org/Sprixel/commit/f581785))
* Keep the footer at the bottom of the window on short pages ([2dc9ce0](https://github.com/Sprixel-Org/Sprixel/commit/2dc9ce0))

### :books: Documentation:

* add posts for the 0.3.0 and 0.4.0 releases; quote blog post times ([0a91cb4](https://github.com/Sprixel-Org/Sprixel/commit/0a91cb4))
* bring README up to date with the current features and file format ([e91287f](https://github.com/Sprixel-Org/Sprixel/commit/e91287f))
* Add changelog and download pages to the website ([d54ce70](https://github.com/Sprixel-Org/Sprixel/commit/d54ce70))
* Add the documentation and FAQ pages to the website ([850f7db](https://github.com/Sprixel-Org/Sprixel/commit/850f7db))
* Refresh home page screenshots with the ghost sample ([46dc9a9](https://github.com/Sprixel-Org/Sprixel/commit/46dc9a9))

### :gear: Meta:

* bump to 0.4.1 ([43ed5db](https://github.com/Sprixel-Org/Sprixel/commit/43ed5db))

## [Sprixel 0.4.0](https://github.com/Sprixel-Org/Sprixel/tree/v0.4.0) - (18, December 2026)

### :sparkles: Enhancements:

* add the Luap palette as a built-in preset ([4c9d877](https://github.com/Sprixel-Org/Sprixel/commit/4c9d877))
* list palette presets alphabetically ([240d958](https://github.com/Sprixel-Org/Sprixel/commit/240d958))
* feather and scale selections ([e02810c](https://github.com/Sprixel-Org/Sprixel/commit/e02810c))
* elliptical, lasso and magic wand selections, and selection editing ([9ff4cfa](https://github.com/Sprixel-Org/Sprixel/commit/9ff4cfa))
* pixel alignment, ramp shading, pixel aspect and skew/shear ([b5e8cfe](https://github.com/Sprixel-Org/Sprixel/commit/b5e8cfe))
* select a pixel cluster with a click on the Select tool ([bc59f19](https://github.com/Sprixel-Org/Sprixel/commit/bc59f19))
* select the contour of the artwork and clip drawing to it ([bfa0840](https://github.com/Sprixel-Org/Sprixel/commit/bfa0840))
* sprite sheet export with layouts, trimming, borders and JSON metadata ([83235c3](https://github.com/Sprixel-Org/Sprixel/commit/83235c3))
* import Aseprite tilemap layers as their drawn pixels ([38fb710](https://github.com/Sprixel-Org/Sprixel/commit/38fb710))
* let the Preview zoom reach 1500% ([d82b899](https://github.com/Sprixel-Org/Sprixel/commit/d82b899))
* rotate sprites by any angle with a smoothed method ([5f41c23](https://github.com/Sprixel-Org/Sprixel/commit/5f41c23))

### :books: Documentation:

* tick pixel snapping in section 04 of the TODO ([fb6789c](https://github.com/Sprixel-Org/Sprixel/commit/fb6789c))
* document rotation by angle and tick RotSprite in the TODO ([d0fe6d7](https://github.com/Sprixel-Org/Sprixel/commit/d0fe6d7))
* tick automatic outlines in the feature list ([d1704c4](https://github.com/Sprixel-Org/Sprixel/commit/d1704c4))

### :gear: Meta:

* embed the bundled palettes and hide the console on Windows ([f33db05](https://github.com/Sprixel-Org/Sprixel/commit/f33db05))
* bump to 0.4.0 ([1dec92a](https://github.com/Sprixel-Org/Sprixel/commit/1dec92a))

---
> Generated by Creative Code Cat