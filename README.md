<p align="center">
  <img src="assets/icon.png" alt="gitfast icon" width="96" height="96" />
</p>

# gitfast

[![Rust](https://img.shields.io/badge/Rust-2024-DEA584?logo=rust&logoColor=white)](https://www.rust-lang.org/)
![Platform](https://img.shields.io/badge/Platform-Windows%20%7C%20Linux%20%7C%20macOS-FCC624?logo=windows&logoColor=black)
![Interface](https://img.shields.io/badge/Interface-GPUI%200.3-0366D6)
![License: GPL-3.0](https://img.shields.io/badge/License-GPL--3.0-blue)

**A fast, lightweight native Git desktop client in Rust & GPUI — familiar desktop Git workflows, GPU-accelerated rendering, and zero Electron overhead.**

Built natively in Rust on top of [GPUI](https://gpui.rs), `gitfast` delivers a crisp, responsive desktop Git experience in a single portable binary (~8.8 MB) with no Electron, no WebView, and no JavaScript runtime. Every Git command runs off the UI thread through your installed system `git` binary, preserving your existing SSH keys, credential helpers, hooks, GPG signing, and Git configuration out of the box.

## Features

- **Native GPU-accelerated UI.** Rendered directly with GPUI (`DirectX 11` on Windows, `Metal` on macOS, `Wayland`/`X11` on Linux) using virtualized lists (`uniform_list`) for smooth scrolling through large diffs and long commit histories.
- **Non-blocking Git backend.** Every status refresh, diff, commit, branch switch, fetch, pull, and push runs asynchronously on GPUI's background executor with stale-refresh cancellation so the UI never freezes.
- **Familiar desktop layout.** Dark neutral palette, flush 50px top toolbar (`Current repository`, `Current branch`, smart `Fetch`/`Pull`/`Push`/`Publish`), Changes & History tabs, left-checkbox / right-Octicon file rows, and a bottom commit composer with one-click undo.
- **Full staging & commit control.** Inspect Staged and Unstaged working-tree changes separately, stage/unstage individual files or everything at once, discard unstaged edits, pass messages safely over stdin (`git commit -F -`), toggle Amend / Sign-off / No-verify, and undo the latest commit (including initial unborn-HEAD commits) with automatic message restoration.
- **Unified diff viewer.** Dual line-number gutters, hunk headers, added/removed/context highlighting, `\ No newline at end of file` markers, hidden bidirectional Unicode warnings, binary file detection, and large-diff guards with on-demand display.
- **Branch & remote workflows.** Filter local and remote branches, switch safely (`--end-of-options`), create branches with ref-name sanitization, rename or delete branches (`-d` / `-D`), handle detached HEAD cleanly, configure remotes/upstream tracking, and sync with live ahead/behind indicators.
- **Commit history & diffs.** Browse commits with relative and absolute timestamps, tags, full commit bodies, copyable SHAs, changed-file summaries (`+A / -D`), and per-file commit diffs.
- **Zero external assets.** All 16px Primer Octicon SVGs and the application icon are embedded directly into the executable at compile time.

## What it shows

| Panel / Area | Details |
|---|---|
| Top toolbar | Current repository switcher, current branch switcher (with detached HEAD state), smart `Fetch`/`Pull`/`Push`/`Publish` action with ahead/behind counters, and quick refresh |
| Changes sidebar | Select-all checkbox header, Staged & Unstaged file lists with colored Octicon status glyphs, quick discard, commit composer (Summary, Description, Amend, Sign-off, No-verify), and Undo Latest Commit bar |
| Diff viewer | File path header with status badge, `+add / -del` stats, stage/unstage toggle, and virtualized unified diff with dual gutters |
| History tab & view | Virtualized commit list, full commit header (author, date, tags, copyable SHA, body), changed files sidebar, and per-file commit diff |
| Modals | Recent repositories picker, filterable branch switcher, Open Local (with native OS folder dialog), Clone URL, Create Repository, Create/Rename/Delete Branch, and Add Remote |

## Requirements

- System **`git`** installed and available on `PATH`
- For building from source: **Rust 1.85 or newer** (edition 2024 — `cargo` + `rustc`) and platform build tools (Visual Studio C++ Build Tools on Windows, Xcode Command Line Tools on macOS, or standard Wayland/X11 dev headers on Linux)

## Install

### Pre-built installers & binaries (recommended)

Download the release for your platform from the [Releases](https://github.com/larpingpalma/gitfast/releases) page:

| Platform | Setup Wizard (with auto-updates) | Portable / Standalone |
|---|---|---|
| **Windows (x64)** | `gitfast-setup-<ver>-windows-x64.exe` | `gitfast-<ver>-windows-x64-portable.exe` |
| **Linux (x64)** | `gitfast-setup-<ver>-linux-x64.AppImage` | `gitfast-<ver>-linux-x64.AppImage`, `gitfast-<ver>-linux-x64` |
| **macOS (arm64 / x64)** | `gitfast-setup-<ver>-macos-arm64.dmg`, `gitfast-setup-<ver>-macos-x64.dmg` | `gitfast-<ver>-macos-arm64`, `gitfast-<ver>-macos-x64` |

Installations created by the **Setup Wizard** install per-user (no admin/root required), configure shortcuts, `PATH`, and an uninstaller, and automatically check GitHub Releases on startup — prompting you before downloading and running the matching installer for your OS. Portable binaries never perform update checks.

### Build from source

```bash
git clone https://github.com/larpingpalma/gitfast.git
cd gitfast
cargo build --release
```

The stripped release binary is written to `target/release/gitfast` (`target\release\gitfast.exe` on Windows).

## Usage

```bash
# Launch gitfast (reopens your last active repository or shows the welcome screen)
gitfast

# Open a specific local repository directly
gitfast /path/to/repo
```

## Controls

| Key | Action |
|---|---|
| `Ctrl+1` / `Cmd+1` | Switch to Changes tab |
| `Ctrl+2` / `Cmd+2` | Switch to History tab |
| `Ctrl+O` / `Cmd+O` | Open Repository switcher |
| `Ctrl+B` / `Cmd+B` | Open Branch switcher |
| `Ctrl+Enter` / `Cmd+Enter` | Commit staged changes |
| `Ctrl+R` / `Cmd+R` / `F5` | Refresh active repository |
| `Esc` | Close active modal or dismiss banner |

## Run the tests

```bash
cargo test
```

The test suite verifies porcelain v2 status parsing (including detached and unborn HEAD), unified diff parsing (binary, no-newline, hidden bidi detection), commit message formatting, Git error classification, commit identity & numstat parsing, embedded SVG asset loading, config persistence, and end-to-end local and remote Git workflows (`init`, `stage`, `unstage`, `commit`, `undo`, `diff`, `branch`, `clone`, `fetch`, `push`, `pull`) using real temporary repositories.

## Project layout

```text
.
├── Cargo.toml                  Dependencies, metadata and stripped LTO release profile
├── build.rs                    Windows icon resource embedding
├── LICENSE                     GNU General Public License v3.0
├── THIRD_PARTY_NOTICES.md      Third-party icon and dependency notices
├── assets/
│   ├── icon.png / icon.ico     Original gitfast application icon
│   └── icons/                  Embedded 16px Primer Octicon SVGs
├── installer/                  Windows NSIS setup script & Linux/macOS setup wizard
└── src/
    ├── main.rs                 GPUI application entry point and window creation
    ├── app.rs                  Root view, keyboard actions and background task dispatch
    ├── assets.rs               Compile-time embedded AssetSource implementation
    ├── config.rs               Recent repositories and user preferences persistence
    ├── state.rs                Application and repository state models
    ├── git/                    Safe system Git client, status, staging, commit, diff, log, branches, remote
    └── ui/                     GPUI dark theme, top bar, sidebar, commit panel, diff viewer, history, modals
```

## License

This project is licensed under the **GNU General Public License v3.0**. You may use, modify and distribute it under the terms of that license; derivative works must also be released under GPL-3.0. See [LICENSE](LICENSE) for the full text and [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) for third-party attributions.

`gitfast` is an independent open-source project and is not affiliated with, endorsed by, or sponsored by GitHub, Inc.
