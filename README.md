# pfae-clean

A small Rust CLI with a terminal UI that finds system caches and developer
caches, lists them numbered and sorted by size, and deletes the ones you pick
(after asking you to confirm). It shows free disk space before and after.

Version 0.1.0. macOS first; Linux and Windows have their own cache lists in
`src/platform/` and compile, but are not tested yet.

## Build and run

```bash
cargo build --release
./target/release/pfae-clean            # interactive UI
./target/release/pfae-clean --dry-run  # look around, delete nothing
./target/release/pfae-clean --plain    # numbered list + prompt, no full-screen UI
```

Keys in the UI: `↑↓` move, `Space` tick, type numbers like `1 3 5-7` then
`Enter` to tick by number, `a` all/none, `Enter` delete selected, `q` quit.
Deleting always asks `y/n` first and cannot be undone (nothing goes to Trash).

Options: `--root <DIR>` (where to look for projects, repeatable, default home),
`--no-projects`, `--depth <N>` (default 6), `--min-size <MB>` (default 1).

## What it finds

- **app**: per-app caches, one entry per app (`~/Library/Caches/*` on macOS, `~/.cache/*` on Linux)
- **dev**: Xcode DerivedData and DeviceSupport, simulator caches, npm, pnpm, Yarn,
  Bun, Cargo registry and git checkouts, Gradle, Maven, pip, Homebrew, Go build
  cache, Playwright, JetBrains and more
- **project**: `node_modules`, Rust `target/` (only next to `Cargo.toml`), Gradle
  `build/` and `.gradle/`, CocoaPods `Pods/`, `.next`, `.nuxt`, `.turbo`,
  `.svelte-kit`, `.dart_tool`, Python tool caches
- **system** `[sudo]`: `/Library/Caches/*` (macOS), `/var/cache/*` (Linux), `C:\Windows\Temp`

Symlinks are never followed, so deleting a cache cannot reach files outside it.

## Do I need sudo / admin?

No. Everything under your home folder is yours, so the normal run cleans it.
Only the items marked `[sudo]` (system-wide caches) need `sudo pfae-clean`.
Without sudo they are still listed, and folders that can't be read are skipped
(their size gets a `+`). Running without sudo is the safer default.

## Adding an OS

Each file in `src/platform/` exposes `targets(home)` and `skip_dirs(home)`.
Add a module with those two functions and wire it in `src/platform/mod.rs`.

## build.sh

```bash
./build.sh                    # test + build for this machine into dist/
./build.sh mac-universal      # arm64 + x86_64 in one macOS binary
./build.sh x86_64-pc-windows-gnu x86_64-unknown-linux-gnu   # needs zig + cargo-zigbuild
```

## release.sh

Builds, then creates the GitHub release `v<version>` (version from
`Cargo.toml`) and uploads `dist/pfae-clean-<version>-<target>` plus a
`.sha256` file. If the release already exists, the files are added to it.

```bash
./release.sh                  # build for this machine and publish
DRY_RUN=1 ./release.sh        # show the gh commands only
SKIP_BUILD=1 ./release.sh     # upload what is already in dist/
```

To release a new version: bump `version` in `Cargo.toml`, commit, push, run `./release.sh`.
