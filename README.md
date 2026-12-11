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
