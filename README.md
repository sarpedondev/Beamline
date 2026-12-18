# WARNING: Massive AI Slop
_although it works for private occasions i guess_

# Beamline

DMX lighting console & 3D visualizer built with **Tauri v2**, **Rust**, **React**, **TypeScript**, and **Vite**.

## Development (NixOS)

Enter the Nix development shell (or allow `.envrc` via `direnv allow`):

```bash
nix develop
```

Install frontend dependencies and start Tauri in development mode:

```bash
bun install
bun run tauri dev
```

### Notes for NixOS / Wayland + NVIDIA

If WebKitGTK renders a blank window on NVIDIA + Wayland, run with:

```bash
WEBKIT_DISABLE_DMABUF_RENDERER=1 bun run tauri dev
```

## Data, JSON files & moving to another computer

Everything Beamline stores is plain, hand-editable JSON in the data folder
(`%LOCALAPPDATA%\beamline` on Windows, `~/.local/share/beamline` on Linux,
`~/Library/Application Support/beamline` on macOS). **Projekte → Datenordner öffnen** opens it.

| Path | Content |
| --- | --- |
| `settings.json` | DMX output (protocol, IP / serial port, universe, on/off). Missing keys use defaults. |
| `fixtures/*.json` | Own and customized fixture profiles (stock profiles are built into the app: `src-tauri/fixtures/`). |
| `default-project/`, `projects/<name>/` | One folder per project: `project.json`, `patch.json`, `stage.json`, `effects.json`, `shows.json`. |
| `last_project.txt` | Project opened on start. |

To move everything to another laptop: **Projekte → Komplett-Backup exportieren** writes one
`beamline-backup-<date>.json` (all projects, own fixture profiles, output settings) into the Downloads
folder; on the other machine use **Backup importieren**. Imported output settings stay switched off
until you pick the port and enable them. A single project can be shared with **Export (.json)** /
**JSON importieren**.

## Releases & Auto-Updates (GitHub Actions)

The workflow in `.github/workflows/release.yml` automatically builds, signs, and publishes installers plus `latest.json` for **Windows** (`.exe` / `.msi`), **Linux** (`.AppImage` / `.deb` / `.rpm`), and **macOS** (Apple Silicon & Intel `.dmg`).

### One-time GitHub Secrets setup

Before the first release, add the signing key to your GitHub repository under **Settings → Secrets and variables → Actions**:

- `TAURI_SIGNING_PRIVATE_KEY` — contents of `~/.tauri/beamline.key` (never commit this file!)
- `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` — optional password if the key was created with one (leave empty if none)

If your GitHub repository slug differs from `sarpedondev/Beamline`, update `plugins.updater.endpoints` in `src-tauri/tauri.conf.json`.

### Publishing a new version

1. Bump the version in `src-tauri/tauri.conf.json`, `package.json`, and `src-tauri/Cargo.toml`.
2. Commit and push a matching `v*` tag (or trigger the workflow manually via GitHub Actions → **Run workflow**):

```bash
git tag v0.1.0
git push origin master --tags
```

Installed Beamline builds automatically check `releases/latest/download/latest.json` on startup and offer a one-click in-app update.
