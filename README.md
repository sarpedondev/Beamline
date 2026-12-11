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

## Releases (GitHub Actions)

The workflow in `.github/workflows/release.yml` automatically builds and publishes installers for **Windows** (`.exe` / `.msi`), **Linux** (`.AppImage` / `.deb` / `.rpm`), and **macOS** (Apple Silicon & Intel `.dmg`).

To publish a new version:

1. Bump the version in `src-tauri/tauri.conf.json`, `package.json`, and `src-tauri/Cargo.toml`.
2. Commit and push a matching `v*` tag (or trigger the workflow manually via GitHub Actions → **Run workflow**):

```bash
git tag v0.1.0
git push origin master --tags
```
