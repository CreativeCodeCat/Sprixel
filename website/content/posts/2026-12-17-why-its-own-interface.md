---
title: Why Sprixel draws its own interface
date: 2026-12-17
time: "11:22"
image: /img/logo.png
tag: Tech
tag_class: tech
summary: Every panel, menu and button is drawn into a plain pixel buffer, so sprites stay exact at any zoom and scale.
---

Most desktop applications build their interface from a widget toolkit: buttons, menus and text boxes that the toolkit lays out and draws. Sprixel doesn't. Every panel, menu and button is drawn by Sprixel into a plain framebuffer of pixels, and the window library only shows that buffer on screen.

That choice has a few consequences.

- **Pixel art needs exact pixels.** The sprite is drawn in physical screen pixels, so each sprite pixel covers a whole number of screen pixels at every zoom and interface scale. A toolkit's scaling can blur that.
- **One look everywhere.** The same code draws the editor on Linux, macOS and Windows, so there are no per-platform widget differences to chase.
- **Fewer dependencies.** Sprixel needs a window library and a way to show a buffer, and nothing for widgets or fonts. The built-in pixel font is used for all text.

The cost is real. Sprixel has to handle things a toolkit normally does for you: hit-testing, focus, keyboard navigation, accessibility and text input are all written by hand. Some of that is still on the list. The feature list in [TODO.md](https://github.com/CreativeCodeCat/Sprixel/blob/main/TODO.md) tracks what is done and what is not.

So far the trade has been worth it. The interface is small, quick to draw, and it looks the same wherever you run it.
