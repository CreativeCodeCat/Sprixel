---
title: Building toward 0.4.3
date: 2026-12-21
time: "23:36"
image: /img/logo.png
tag: Devlog
tag_class: devlog
summary: Lua scripts, plugins, a command-line converter, rebindable shortcuts, layer effects and a branching undo history are in progress for the next release.
---

Sprixel 0.4.2 went out this morning, and the work since then is aimed at 0.4.3. Most of it is about making Sprixel do more of the work for you: scripts and plugins that automate changes, a command line that converts whole folders, and layer effects you can change at any time.

## Scripting and plugins

Sprixel has a Lua scripting API. A script can read and change the document, its pixels, layers, frames, tags, palette, colours and selection. Scripts run in a sandbox: they have no access to files or the operating system, and a memory limit and a time limit stop a runaway script. Each script run is one undo step, so one Undo reverts all of it, and an error part-way through puts the document back as it was.

Plugins are folders with a `plugin.lua` file that describes what the plugin does. A plugin lists the permissions it needs, and you see those and switch the plugin on yourself. Plugins can add commands, effects and tools. A plugin tool is called for each point a stroke passes over, so a tool can paint in any way you can write as a function of a single pixel.

## The command line

`sprixel --convert` now works without opening the window. It writes PNG, BMP, TGA, JPEG, PCX, GIF, `.sprixel` and sprite sheets, and it can run a script, resize, scale and trim along the way. A layout and column count control how sheets are packed. Add `--json` for output a build script can read, and `--quiet` to keep the log short. The exit code says whether the job worked, so a failed batch can stop a build.

## Shortcuts you can change

Every menu shortcut can be rebound in Preferences. The editor shows the keys in use, refuses a key that another command already has, and can restore a single shortcut or all of them. Shortcut sets are saved as named profiles, so you can keep one set for drawing and another for animating.

The F1 list was rebuilt to match. Each key sits on its own row, grouped by section, with a filter box at the top. Type a word such as "undo" or "ctrl" and the list narrows as you type.

## Layer effects that stay editable

Filters on a layer no longer change its pixels straight away. The effect is kept as a step in the layer's pipeline, and you can change or remove it later. Effects include colour balance, posterize, gradient map, ordered dither, custom kernels, noise, outline, drop shadow and glow. Each filter dialog previews the result on the canvas while you adjust it.

Saving layer effects needed a new format version, 27. Files from earlier versions still open. Merge Down bakes the effects into the layer below, so the result matches what you saw.

## Undo that branches

Undo is now a tree rather than a single line. If you undo a few steps and then paint something new, the old steps stay in the History panel, and you can jump back to any of them. Steps have short names, so a list of them is readable. The History panel can be docked with the other panels, and an option removes the undo limit for long sessions.

## Text and view

- **Bitmap fonts.** The Text tool can import BDF fonts, and the options bar previews the font you pick.
- **Alignment.** Text can be aligned left, centre or right, and you can move it while you type.
- **Canvas-only mode.** Tab hides every panel, so the canvas fills the window.
- **Quick preview.** Hold a key to play the animation while you work, then let go to return to editing.
- **Mouse settings.** The wheel can zoom or scroll, and the middle and right buttons can be given their own actions.

## Still rough

- The undo history is kept while Sprixel runs, but it is not saved in `.sprixel` files yet.
- Plugins are edited in your system's text editor, not inside Sprixel.
- Some of the new dialogs have only been checked with screenshots, so there may still be layout problems at unusual window sizes.

Everything above is in the development build and will be in 0.4.3. The full list of changes is on the [changelog page](/changelog/).
