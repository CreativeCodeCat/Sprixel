# Rules for AI agents working on Sprixel

These rules apply to every change an agent makes in this repository.

## Project structure

1. **Follow [LAYOUT.md](LAYOUT.md).** Put new code in the module that owns it there. Create a planned module the first time code for it is written, rather than adding to whatever file is nearby.
2. Keep the boundaries in `LAYOUT.md`: document modules never draw or read input, only `platform.rs` talks to the windowing library, and editing goes through `app.rs`.
3. When code moves or a module is created, update the "Where things live today" table in `LAYOUT.md` in the same change.
4. If a change doesn't fit the layout, ask before changing the layout itself. Don't quietly add a module that isn't listed.
5. Moving existing code to its target module is its own change. Don't mix it with new features.

## Features

6. [TODO.md](TODO.md) is the feature specification. Check it before adding a feature, and mark items `[~]` while in progress and `[x]` when done.
7. Sprixel is a clean-room implementation. Never copy code, art, icons or palettes from other editors. Other editors' file formats may be read for import, but only from their public format documentation, and write the reader independently.

## Before reporting work as done

8. Run the same checks as CI, and report any failure with its output:
   - `cargo fmt --check`
   - `cargo clippy --release --locked --all-targets -- -D warnings`
   - `cargo test --release --locked`
9. Add unit tests for new behaviour in document, tool, history, file-format, palette and settings code.
10. For visible UI changes, render the UI with `sprixel --screenshot out.png [file]` and look at it. Say plainly what was not checked, such as mouse interaction in a live window.

## Code

11. Format with the repository's `rustfmt.toml` (120 columns).
12. Start each module with a `//!` comment saying what it owns.
13. Don't panic on user data: files, settings and pasted content must fail with a message, not crash.
14. Tests must not touch the user's real settings or recovery files. Use a temporary directory, and keep `App::autosave` off.
15. Keep Linux, Windows and macOS compiling. Platform-specific code goes behind `cfg` and falls back gracefully.

## Files and compatibility

16. When the `.sprixel` format changes, bump its version, keep loading every older version, and add a test that loads an old file.
17. New dependencies must be GPL-3.0-compatible and worth their weight. Say why a dependency is needed when adding it.

## Documentation and text

18. Keep the README in sync with features, controls and the architecture table. Keep the in-app shortcut list (`F1`) in sync with the key handling.
19. Use British spelling in user-facing text ("colour", "centre"), as the rest of the UI does.

## Git

20. Commit only when asked, and never push without being asked.
21. Don't commit files you didn't create or weren't asked to include. Mention them instead.
22. Leave the working tree buildable at every commit.
23. Start every commit subject with one of these types, in lower case, then a colon and a short summary, for example `feat: per-layer onion skin`:
    - Enhancements: `feat`, `perf`, `style`, `ui`, `ux`
    - Bug fixes: `fix`, `bug`, `hotfix`, `emergency`
    - `refactor`, `doc`, `test`, `security`, `revert`
    - Localisation: `lang` or `i18n`
    - Feature removals: `remove`, `drop` or `deprecated`
    - Dependencies: `deps` or `dependency`
    - Meta: `config`, `pipeline`, `release`, `version`
    - Infrastructure and maintenance: `infra`, `ops`, `housekeeping` or `cleanup`

    The changelog leaves out commits of type `chore`, `build`, `fixes`, `ci` and `changelog`, so don't use those types for a change that should appear in it. A commit that really is only housekeeping can use `chore`.
