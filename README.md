# pfae-clean

A small Rust CLI with a terminal UI that finds system caches and developer
caches, lists them numbered and sorted by size, and deletes the ones you pick
(after asking you to confirm). It shows free disk space before and after.

Version 0.1.0. Tested on macOS and Windows; Linux has its own cache list in
`src/platform/` and compiles, but is not tested yet.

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
- **docker**: what `docker system df` says can be reclaimed: unused images,
  stopped containers and build cache, each cleaned with its own
  `docker ... prune` command. Only shown when the Docker daemon is running.
  Volumes are never offered (they hold data). On Windows, also Docker Desktop logs.
- **system** `[sudo]`: `/Library/Caches/*` (macOS), `/var/cache/*` (Linux)

Symlinks (and Windows junctions) are never followed, so deleting a cache
cannot reach files outside it.

### On Windows

- **app**: `%TEMP%` (emptied, the folder stays), INetCache, crash dumps, your
  Windows error reports, DirectX/NVIDIA/AMD/Intel shader caches, Chrome, Edge,
  Brave, Opera and Firefox caches per profile, and the Chromium caches of
  Electron apps in `%APPDATA%` (Slack, Discord, Teams...)
- **dev**: npm, pnpm, Yarn, Bun, NuGet (packages + HTTP cache), Cargo
  (`CARGO_HOME` too), Gradle, Maven, pip, uv, Poetry, Go build and module
  caches, Playwright, Cypress, Electron, node-gyp, Deno, Dart/Flutter pub,
  Composer, vcpkg, Scoop, VS Code caches, and JetBrains IDE caches and indexes
  (folders of IDE versions you no longer use are offered whole)
- **project**: as above, plus .NET `bin/` and `obj/` (next to a `.csproj`,
  `.fsproj` or `.vbproj`) and Visual Studio `.vs/`
- **system** `[admin]`: `C:\Windows\Temp`, Windows Update downloads
  (`SoftwareDistribution\Download`), Delivery Optimization cache, system error
  reports, crash dumps (`Minidump`, `MEMORY.DMP`, `LiveKernelReports`) and
  Prefetch. These need an Administrator terminal; without one, folders that
  can't be read may not show up at all (their size is unknown).

Files in use (an open browser, a running IDE) cannot be deleted on Windows;
they are skipped and counted as "could not be fully deleted". Close the app
first for a full clean. Read-only files (Go modules, git objects) are handled.

## Do I need sudo / admin?

No. Everything under your home folder is yours, so the normal run cleans it.
Only the items marked `[sudo]` (system-wide caches) need `sudo pfae-clean`;
on Windows they are marked `[admin]` and need a terminal opened with
"Run as administrator".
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

## build.ps1 and release.ps1 (Windows)

The same two scripts for PowerShell (Windows PowerShell 5.1 or PowerShell 7).
Run `release.sh` on a Mac and `release.ps1` on Windows for the same version:
the second one adds its files to the existing release.

```powershell
.\build.ps1                                # test + build for this machine into dist\
.\build.ps1 aarch64-pc-windows-msvc        # Windows on ARM (needs MSVC ARM64 build tools)
.\release.ps1                              # build for this machine and publish
$env:DRY_RUN = 1; .\release.ps1            # check access, show what would change
$env:SKIP_BUILD = 1; .\release.ps1         # upload what is already in dist\
```

`release.ps1` does not use gh: it calls the GitHub REST API with the token
git already uses for github.com (from Git Credential Manager), or
`$env:GITHUB_TOKEN` if set. So it publishes as the account you `git push`
with, whatever account gh is logged in to.

If PowerShell refuses to run scripts, use
`powershell -ExecutionPolicy Bypass -File .\build.ps1`.
