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
| `midi.json` | MIDI controller mapping (see below). |
| `fixtures/*.json` | Own and customized fixture profiles (stock profiles are built into the app: `src-tauri/fixtures/`). |
| `default-project/`, `projects/<name>/` | One folder per project: `project.json`, `patch.json`, `stage.json`, `effects.json`, `shows.json`, `looks.json` (saved start positions/colors). |
| `last_project.txt` | Project opened on start. |

To move everything to another laptop: **Projekte → Komplett-Backup exportieren** writes one
`beamline-backup-<date>.json` (all projects, own fixture profiles, output settings, MIDI mapping) into the Downloads
folder; on the other machine use **Backup importieren**. Imported output settings stay switched off
until you pick the port and enable them. A single project can be shared with **Export (.json)** /
**JSON importieren**.

### Effects (`effects.json`)

Each project's effects live in `effects.json` and can be edited in the **Effekte** tab or by hand
(edit while Beamline is closed, or reopen the project afterwards):

```json
{
  "schemaVersion": 1,
  "items": [
    {
      "id": "fx-circle",
      "name": "Kreis",
      "kind": "panTiltCircle",
      "enabled": false,
      "targetGroups": ["moving-heads"],
      "speedCyclesPerBeat": 0.25,
      "size": 30,
      "mix": 1,
      "phaseSpreadDeg": 90,
      "priority": 0
    }
  ]
}
```

`kind` is one of `panTiltCircle`, `panTiltFigure8`, `tiltSweep` (up/down), `panSweep` (left/right)
(size in degrees), `dimmerPulse`, `colorRainbow` (size 0–1) or `strobe` (size in Hz). Only `id`, `kind` and `size` are required; the rest defaults to
off, all fixtures, 0.25 cycles/beat, mix 1, no spread, priority 0. Show phases (`shows.json`) list
effect ids that run together.

Safety limits: a patch entry can carry `"panLimitDmx": [min, max]` / `"tiltLimitDmx": [min, max]`
(**Patch → DMX-Grenzen**); nothing (look, effect, MIDI) can drive that channel outside the window,
e.g. the party rig keeps the laser's Y at DMX 86–116. A fixture channel with `"fixedValue": n`
(**Profil bearbeiten → Fester DMX-Wert**) always sends `n`; the EL-230RGB uses it to pin scan speed and
zoom to 0.

## MIDI controller (e.g. AKAI MPD218)

Plug the controller in; Beamline connects by itself (and again after re-plugging) to the first MIDI
input whose name contains the configured text (default `MPD218`). The **MIDI** button in the top bar
shows the state (green = connected) and opens the mapping:

- **Lernen**: click it on a row (or **Neue Zuordnung (lernen)**), then hit a pad or turn a knob.
- Pick the action and its target (effect, show phase, color, groups, value range).
- **MPD218-Vorschlag laden** restores the suggested layout. The suggestion assumes the MPD218 factory
  preset (pads from note 36 upwards, knobs CC 3, 9, 12, 13, 14, 15); if your unit sends other numbers,
  just re-learn the rows. The live monitor in the dialog shows exactly what arrives. Knobs must send
  absolute values (0–127), the factory default.
- Everything is saved immediately to `midi.json`; the **JSON** button edits it directly.

Cheat sheet of the suggested layout (which pad/knob does what): [docs/MPD218.md](docs/MPD218.md).

Only one program can open a MIDI input on Windows: close other DAWs/MIDI tools first.

```json
{
  "schemaVersion": 1,
  "enabled": true,
  "port": "MPD218",
  "mappings": [
    { "name": "Pad A1", "trigger": { "type": "note", "number": 36 },
      "action": { "type": "color", "rgb": [1, 0.1, 0.1], "groups": [] } },
    { "name": "Pad A9", "trigger": { "type": "note", "channel": 10, "number": 44 },
      "action": { "type": "effectToggle", "effectId": "fx-circle" } },
    { "name": "Knob 3", "trigger": { "type": "cc", "number": 12 },
      "action": { "type": "effectSpeed", "effectId": "fx-circle", "min": 0.03, "max": 1 } }
  ]
}
```

`channel` (1–16) is optional; missing = any channel. Actions:

| Pads / buttons | Knobs (value 0–127 → range) |
| --- | --- |
| `effectToggle` / `effectHold` (`effectId`) | `grandMaster` |
| `showPhase` (`phaseId`), `stopEffects` | `bpm` (`min`, `max`, default 60–180) |
| `color` (`rgb` 0–1, `groups`; empty = all) | `effectSpeed` (`effectId`, `min`, `max` cycles/beat) |
| `strobeFlash`, `blinderFlash`, `whiteFlash` (while held) | `effectSize` (`effectId`, `min`, `max`; no `max` = fits the effect) |
| `blackout`, `megaBlackout`, `laserKill`, `freeze` (toggle) | `effectMix` (`effectId`) |
| `tapTempo` | `groupDimmer` (`groups`), `hue` (`groups`) |

A knob action on a pad uses the pad's velocity; a button action on a knob fires when it passes the
middle. A broken `midi.json` is kept as `midi.json.broken` and the suggestion is used instead.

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
