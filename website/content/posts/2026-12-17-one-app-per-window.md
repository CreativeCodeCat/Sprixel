---
title: One editor per window
date: 2026-12-17
time: "11:22"
image: /img/icon-64.png
tag: Devlog
tag_class: devlog
summary: Each window is its own editor with its own tabs, undo history and recovery files.
---

Sprixel can open more than one window. Each window is a separate editor with its own tabs, undo history, selection and recovery files. Nothing is shared between windows except the settings file.

Keeping each window independent made the code simpler. A window can't end up holding a document that another window is still editing. The cost is that a document can't be dragged from one window to another yet.

Settings are the one shared piece. The last window to close decides what gets saved, so the panel layout and preferences you leave behind are the ones that count.

Recovery works per window. If Sprixel stops unexpectedly, the next start offers to restore work from any window that is no longer running.
