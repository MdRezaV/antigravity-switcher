<p align="center">
  <img src="src-tauri/icons/logo.svg" alt="Antigravity Switcher logo" width="88" height="88" />
</p>

<h1 align="center">Antigravity Switcher</h1>

<p align="center">
  A lightweight, offline desktop profile switcher for Google Antigravity.<br/>
  Inspired by <a href="https://github.com/Lampese/codex-switcher">codex-switcher</a> — with manual sign-in only, no built-in OAuth flow, and zero external API calls.
</p>

<p align="center">
  <a href="LICENSE"><img alt="License: MIT" src="https://img.shields.io/badge/License-MIT-0f766e.svg" /></a>
  <img alt="Tauri v2" src="https://img.shields.io/badge/Tauri-v2-24c8db?logo=tauri&logoColor=white" />
  <img alt="React 19" src="https://img.shields.io/badge/React-19-61dafb?logo=react&logoColor=11161f" />
  <img alt="Rust" src="https://img.shields.io/badge/Rust-2021-dea584?logo=rust&logoColor=11161f" />
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/screenshot-dark.png" />
    <source media="(prefers-color-scheme: light)" srcset="assets/screenshot-light.png" />
    <img alt="Antigravity Switcher interface" src="assets/screenshot-light.png" width="760" />
  </picture>
</p>

## Why?

If you use multiple Google accounts with Antigravity, you don't need a third-party app handling OAuth logins or calling Google APIs on your behalf. **Antigravity Switcher** simply manages local profile snapshots of Antigravity's auth file so you stay in full control:

- **Create empty profiles manually** — when you switch into a new profile, **no previous account appears**.
- **Sign in inside Antigravity itself** — Antigravity Switcher detects the newly written auth file and saves it to that profile automatically.
- **Swap cleanly anytime** — switch from the main window or the native system tray menu while keeping refreshed tokens synced.

## Features

- **Manual profile workflow** — Create **Empty** profiles (to log in manually), **Capture** the currently signed-in session, or **Import** an existing `jetski-standalone-oauth-token` JSON file.
- **Clean empty-profile switching** — Removes the live auth file (`~/.gemini/jetski-standalone-oauth-token`) plus companion login hints (`credential-user-scope` and `agy.onboarding.lastLoginUsername` / `agy.onboarding.lastLoginIsGcpTos` in `app_storage.json`) without touching your other Antigravity settings or layouts.
- **Automatic token sync** — Background watcher polls every 2 seconds (and syncs before every switch) so new logins and refreshed access tokens are saved to the active profile automatically.
- **Process control** — Detects running Antigravity and `language_server` processes, lets you gracefully close or force-close before switching, and optionally relaunches Antigravity using your configured command.
- **System tray menu** — Switch profiles, check running status, sync the active profile, or launch Antigravity from the tray.
- **Privacy & polish** — Email masking toggle, search/filter for 4+ profiles, light/dark/system themes, and full JSON backup export/import.

## Safety & Privacy

- **First-launch protection:** If you are already signed in to Antigravity on first launch, your current session is automatically captured as your initial active profile so switching away never loses it.
- **Account mismatch guard:** If you sign into a different email without switching profiles first, auto-sync pauses instead of overwriting the saved profile and offers **Save as New** or **Overwrite**.
- **Automatic backups:** Unlinked or mismatched live auth files are backed up to `~/.config/antigravity-switcher/backups/` (keeping the latest 20) before being replaced or cleared.
- **Restrictive permissions:** Profile directories use `0700` and stored/live auth files are written atomically with `0600` permissions on Unix.
- **100% local & offline:** No Google API calls, no embedded OAuth server, no telemetry.

## How It Works

1. Click **+ New Profile** and leave **Empty profile** selected.
2. Click **Switch (Empty)** on the new profile. Antigravity Switcher closes Antigravity (after saving your previous profile), clears the live auth file and companion login hints, and optionally relaunches Antigravity.
3. Sign in manually inside Antigravity with your chosen account.
4. Antigravity Switcher automatically detects the new auth file and saves it to the active profile.
5. Switch back and forth between profiles anytime from the main window or tray menu.

## Build from Source

### Prerequisites

- **Node.js** 18+ and **pnpm**
- **Rust** toolchain (`cargo`, `rustc`)
- **Linux system libraries:** `webkit2gtk-4.1`, `gtk+-3.0`, and `libayatana-appindicator3` (or `libappindicator3`)

### Development & Testing

```bash
git clone https://github.com/MdRezaV/antigravity-switcher.git
cd antigravity-switcher

# Install frontend dependencies
pnpm install

# Run Rust unit tests (uses isolated temp directories; never touches live auth files)
cargo test --manifest-path src-tauri/Cargo.toml

# Run in development mode
pnpm tauri dev
```

### Production Build

```bash
# Build native desktop binary only
pnpm tauri build --no-bundle

# Or build platform installers/bundles
pnpm tauri build
```

### Quick Install on Linux

The included helper script builds (if needed) and installs the binary to `~/.local/bin/antigravity-switcher` along with an application menu entry and icon:

```bash
./scripts/install-linux.sh
```

## Storage Layout

Profiles and settings are stored under `~/.config/antigravity-switcher/` (override with the `ANTIGRAVITY_SWITCHER_CONFIG_DIR` environment variable):

```text
~/.config/antigravity-switcher/
├── store.json                               # Profile metadata, active ID, settings
├── profiles/
│   └── <profile-id>/
│       ├── jetski-standalone-oauth-token    # Saved auth file (0600; absent when empty)
│       └── credential-user-scope            # Optional companion user scope file
└── backups/                                 # Latest 20 safety backups
```

All paths (auth file, launch command, close/reopen behavior, companion state cleanup) can be adjusted inside **Settings**.

## License

[MIT](LICENSE)
