# Contributing to Sprixel

Thank you for helping with Sprixel. This guide covers how to report problems, propose changes and send code. By taking part you agree to follow the [Code of Conduct](CODE_OF_CONDUCT.md).

## Before you start

- Check [TODO.md](TODO.md) for the feature specification. Features are added from it, and items are marked `[~]` while in progress and `[x]` when done.
- Read [LAYOUT.md](LAYOUT.md) to find the module that owns the code you are changing. New code goes in that module, and the boundaries it describes (for example, only `platform.rs` talks to the windowing library) are part of the design.
- For a large change, open an issue first so the approach can be agreed before much work is done.

## Reporting a bug

Open an issue and include:

- what you did, what you expected and what happened instead;
- your operating system, desktop environment and Sprixel version (Help › About Sprixel shows it, or give the release you installed);
- a sprite file or PNG that shows the problem, if you can share one.

Please do not put private files in a public issue.

## Clean-room rule

Sprixel is a clean-room implementation. Do not copy code, art, icons or palettes from other editors. Other editors' file formats may be read for import only when they are described in public format documentation, and the reader must be written independently. If you are unsure whether something is allowed, ask in the issue before writing it.

## Setting up

You need a recent stable Rust toolchain. On Linux, the Wayland and X11 development packages are needed to build the window code (the CI workflow lists them).

```bash
cargo run --release              # run the editor
make check                       # run the tests
```

## Before you send a change

Run the same checks as CI. All three must pass:

```bash
cargo fmt --check
cargo clippy --release --locked --all-targets -- -D warnings
cargo test --release --locked
```

Other rules:

- Format with the repository's `rustfmt.toml` (120 columns).
- Start each module with a `//!` comment saying what it owns.
- Add unit tests for new behaviour in document, tool, history, file-format, palette and settings code. Tests must not touch your real settings or recovery files: use a temporary directory and keep autosave off.
- Do not panic on user data. Files, settings and pasted content must fail with a message.
- Keep Linux, Windows and macOS compiling. Platform-specific code goes behind `cfg` and falls back gracefully.
- Use British spelling in user-facing text ("colour", "centre").
- When the `.sprixel` format changes, bump its version, keep loading every older version and add a test that loads an old file.
- Keep the README in sync with features, controls and the architecture table, and keep the in-app shortcut list (`F1`) in sync with the key handling.
- A new dependency must be compatible with GPL-3.0. Say in the pull request why it is needed.
- For a visible UI change, render the interface with `sprixel --screenshot out.png [file]` and check it. Say in the pull request what you could not check, such as mouse interaction in a live window.

## Commit messages

Start each commit subject with a type in lower case, a colon and a short summary, for example `feat: per-layer onion skin` or `fix: keep palette alpha in .gpl files`. The types are:

- Enhancements: `feat`, `perf`, `style`, `ui`, `ux`
- Bug fixes: `fix`, `bug`, `hotfix`, `emergency`
- Other changes: `refactor`, `doc`, `test`, `security`, `revert`
- Localisation: `lang`, `i18n`
- Removals: `remove`, `drop`, `deprecated`
- Dependencies: `deps`, `dependency`
- Meta: `config`, `pipeline`, `release`, `version`
- Infrastructure and maintenance: `infra`, `ops`, `housekeeping`, `cleanup`

The changelog leaves out `chore`, `build`, `fixes`, `ci` and `changelog` commits, so use those only for changes that should not appear in it.

## Pull requests

1. Fork the repository and create a branch from `main`.
2. Make one logical change per pull request, and keep unrelated tidying out of it. Moving code to a new module is a change of its own.
3. Run the checks above and make sure the tree builds at every commit.
4. Open the pull request against `main`. Describe what changed and why, link the related issue or TODO item, and list what you tested and what you did not.

A maintainer will review the change. Please respond to review comments in the same pull request, and expect to be asked for changes before a merge.

## Releasing

Each release is made by hand, in this order:

1. Bump the version in `Cargo.toml`, `Cargo.lock` and the version line of `TODO.md`, and commit it as `version: bump to X.Y.Z`.
2. Run the checks from [Before you send a change](#before-you-send-a-change).
3. Write the release post in `website/content/posts/` as `YYYY-MM-DD-sprixel-X-Y-Z.md` and push it to main. The website deploys itself on that push.
4. Tag the commit `vX.Y.Z`, push the tag, and publish a GitHub release with the Linux tarball, the Windows portable `.exe` and the AppImage attached.
5. Add the release to the top of the `releases` list in `website/public/versions.json`, with its `version`, `date` and the release page as `url`. Set `"latest": true` on the new entry and remove it from the previous one, since the update check uses that entry as the current release. Commit it as `release: list X.Y.Z for the update check` and push it to main. Do this after step 4, so the link works when the app's update check reads it.
6. Check that `https://sprixel.org/versions.json` lists the new release. Nothing updates that file automatically, so skipping step 5 means the update check keeps saying the old version is the latest.

## Licence

Sprixel is licensed under GPL-3.0-only (see [LICENSE](LICENSE)). By contributing, you agree that your contribution is released under the same licence.
