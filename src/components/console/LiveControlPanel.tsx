import type {
  AbstractFixtureState,
  FixtureProfile,
  PatchEntry,
  StageConfig,
} from "../../types/beamline";
import { Button } from "../ui/button";
import { Slider } from "../ui/slider";
import { Switch } from "../ui/switch";
import { PanTiltPad } from "./PanTiltPad";

interface LiveControlPanelProps {
  patch: PatchEntry[];
  fixtures: FixtureProfile[];
  selectedPatchId: string | null;
  onSelectPatch: (id: string) => void;
  baseStates: Record<string, AbstractFixtureState>;
  stage: StageConfig;
  onUpdateBaseState: (patchId: string, next: AbstractFixtureState) => void;
  onUpdateStage: (next: StageConfig) => void;
}

const COLOR_SWATCHES: { name: string; rgb: [number, number, number]; hex: string }[] = [
  { name: "White", rgb: [1, 1, 1], hex: "#ffffff" },
  { name: "Warm", rgb: [1, 0.72, 0.35], hex: "#ffb859" },
  { name: "Cyan", rgb: [0.15, 0.85, 1], hex: "#26d9ff" },
  { name: "Blue", rgb: [0.18, 0.38, 1], hex: "#2e61ff" },
  { name: "UV", rgb: [0.58, 0.16, 1], hex: "#9429ff" },
  { name: "Magenta", rgb: [1, 0.15, 0.65], hex: "#ff26a6" },
  { name: "Red", rgb: [1, 0.15, 0.15], hex: "#ff2626" },
  { name: "Lime", rgb: [0.35, 1, 0.25], hex: "#59ff40" },
];

function rgbToHex(rgb: [number, number, number]): string {
  const c = (n: number) =>
    Math.round(Math.min(1, Math.max(0, n)) * 255)
      .toString(16)
      .padStart(2, "0");
  return `#${c(rgb[0])}${c(rgb[1])}${c(rgb[2])}`;
}

function hexToRgb(hex: string): [number, number, number] {
  const clean = hex.replace("#", "");
  if (clean.length !== 6) return [1, 1, 1];
  return [
    parseInt(clean.slice(0, 2), 16) / 255,
    parseInt(clean.slice(2, 4), 16) / 255,
    parseInt(clean.slice(4, 6), 16) / 255,
  ];
}

export function LiveControlPanel({
  patch,
  fixtures,
  selectedPatchId,
  onSelectPatch,
  baseStates,
  stage,
  onUpdateBaseState,
  onUpdateStage,
}: LiveControlPanelProps) {
  const selected = patch.find((p) => p.id === selectedPatchId) ?? patch[0] ?? null;
  const profile = selected ? fixtures.find((f) => f.id === selected.fixtureId) : undefined;
  const state: AbstractFixtureState = (selected && baseStates[selected.id]) || {
    dimmer: 0.8,
    shutterOpen: true,
    strobeHz: 0,
    panDeg: 0,
    tiltDeg: -35,
    color: [0.35, 0.75, 1],
    zoom: 0.35,
  };

  if (!selected || !profile) {
    return (
      <div className="py-8 text-center text-xs text-zinc-500">
        Kein Fixture gepatcht. Im Tab &bdquo;Patch&ldquo; ein Gerät anlegen.
      </div>
    );
  }

  const update = (partial: Partial<AbstractFixtureState>) => {
    onUpdateBaseState(selected.id, { ...state, ...partial });
  };

  const beamDeg =
    profile.physical.beamAngleMinDeg +
    state.zoom * (profile.physical.beamAngleMaxDeg - profile.physical.beamAngleMinDeg);

  return (
    <div className="space-y-4">
      {/* Fixture selector pills */}
      <div className="flex flex-wrap gap-1">
        {patch.map((entry) => (
          <Button
            key={entry.id}
            size="xs"
            variant={entry.id === selected.id ? "active" : "secondary"}
            onClick={() => onSelectPatch(entry.id)}
          >
            {entry.name}
          </Button>
        ))}
      </div>

      {/* Intensity & Shutter */}
      <div className="space-y-3 rounded-md border border-zinc-800/80 bg-zinc-900/40 p-3">
        <div className="space-y-1">
          <div className="flex items-center justify-between text-[11px]">
            <span className="text-zinc-400">Dimmer</span>
            <span className="font-mono text-zinc-300 tabular-nums">
              {Math.round(state.dimmer * 100)}%
            </span>
          </div>
          <Slider
            accent="amber"
            min={0}
            max={1}
            step={0.01}
            value={[state.dimmer]}
            onValueChange={([v]) => update({ dimmer: v })}
          />
        </div>

        <div className="flex items-center justify-between pt-0.5">
          <span className="text-[11px] text-zinc-400">Shutter Open</span>
          <Switch
            checked={state.shutterOpen}
            onCheckedChange={(checked) => update({ shutterOpen: checked })}
          />
        </div>

        <div className="space-y-1">
          <div className="flex items-center justify-between text-[11px]">
            <span className="text-zinc-400">Strobe</span>
            <span className="font-mono text-zinc-300 tabular-nums">
              {state.strobeHz > 0.05 ? `${state.strobeHz.toFixed(1)} Hz` : "Off"}
            </span>
          </div>
          <Slider
            accent="cyan"
            min={0}
            max={18}
            step={0.5}
            value={[state.strobeHz]}
            onValueChange={([v]) => update({ strobeHz: v })}
          />
        </div>

        {profile.physical.beamAngleMaxDeg > profile.physical.beamAngleMinDeg && (
          <div className="space-y-1">
            <div className="flex items-center justify-between text-[11px]">
              <span className="text-zinc-400">Zoom / Beam</span>
              <span className="font-mono text-zinc-300 tabular-nums">
                {beamDeg.toFixed(1)}°
              </span>
            </div>
            <Slider
              min={0}
              max={1}
              step={0.01}
              value={[state.zoom]}
              onValueChange={([v]) => update({ zoom: v })}
            />
          </div>
        )}
      </div>

      {/* Pan / Tilt XY Pad (Moving Heads & Laser X/Y) */}
      {(profile.fixtureType === "movingHead" || profile.fixtureType === "laser") && (
        <div className="rounded-md border border-zinc-800/80 bg-zinc-900/40 p-3">
          <PanTiltPad
            panDeg={state.panDeg}
            tiltDeg={state.tiltDeg}
            panRangeDeg={profile.physical.panRangeDeg}
            tiltRangeDeg={profile.physical.tiltRangeDeg}
            onChange={(panDeg, tiltDeg) => update({ panDeg, tiltDeg })}
          />
        </div>
      )}

      {/* Color Picker */}
      <div className="space-y-2 rounded-md border border-zinc-800/80 bg-zinc-900/40 p-3">
        <div className="flex items-center justify-between">
          <span className="text-[11px] font-medium text-zinc-400">Farbe</span>
          <label className="flex items-center gap-1.5 cursor-pointer">
            <span className="font-mono text-[10px] uppercase text-zinc-500">
              {rgbToHex(state.color)}
            </span>
            <input
              type="color"
              value={rgbToHex(state.color)}
              onChange={(e) => update({ color: hexToRgb(e.target.value) })}
              className="h-5 w-5 cursor-pointer rounded border border-zinc-700 bg-transparent p-0"
            />
          </label>
        </div>
        <div className="grid grid-cols-8 gap-1.5">
          {COLOR_SWATCHES.map((swatch) => (
            <button
              key={swatch.name}
              title={swatch.name}
              onClick={() => update({ color: swatch.rgb })}
              className="h-6 w-full rounded border border-zinc-700/70 transition-transform hover:scale-105 cursor-pointer"
              style={{ backgroundColor: swatch.hex }}
            />
          ))}
        </div>
      </div>

      {/* Stage Haze */}
      <div className="space-y-1 rounded-md border border-zinc-800/80 bg-zinc-900/40 p-3">
        <div className="flex items-center justify-between text-[11px]">
          <span className="text-zinc-400">Bühnen-Nebel (Haze)</span>
          <span className="font-mono text-zinc-300 tabular-nums">
            {Math.round(stage.hazeDensity * 100)}%
          </span>
        </div>
        <Slider
          min={0}
          max={1}
          step={0.02}
          value={[stage.hazeDensity]}
          onValueChange={([v]) => onUpdateStage({ ...stage, hazeDensity: v })}
        />
      </div>
    </div>
  );
}
