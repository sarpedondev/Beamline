import { useMemo } from "react";
import { Layers } from "lucide-react";
import type {
  AbstractFixtureState,
  FixtureProfile,
  PatchEntry,
  StageConfig,
} from "../../types/beamline";
import { COLOR_PALETTES, collectFixtureGroups, formatGroupLabel } from "../../lib/groups";
import { Button } from "../ui/button";
import { Slider } from "../ui/slider";
import { Switch } from "../ui/switch";
import { PanTiltPad } from "./PanTiltPad";

interface LiveControlPanelProps {
  patch: PatchEntry[];
  fixtures: FixtureProfile[];
  selectedPatchId: string | null;
  selectedGroup: string | null;
  onSelectPatch: (id: string) => void;
  onSelectGroup: (group: string | null) => void;
  baseStates: Record<string, AbstractFixtureState>;
  stage: StageConfig;
  onUpdateBaseState: (patchId: string, next: AbstractFixtureState) => void;
  onApplyGroupState: (params: {
    targetGroups: string[];
    color?: [number, number, number] | null;
    dimmer?: number | null;
    shutterOpen?: boolean | null;
    strobeHz?: number | null;
  }) => void;
  onUpdateStage: (next: StageConfig) => void;
}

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
  selectedGroup,
  onSelectPatch,
  onSelectGroup,
  baseStates,
  stage,
  onUpdateBaseState,
  onApplyGroupState,
  onUpdateStage,
}: LiveControlPanelProps) {
  const groups = useMemo(() => collectFixtureGroups(patch), [patch]);

  const selected = patch.find((p) => p.id === selectedPatchId) ?? patch[0] ?? null;
  const profile = selected ? fixtures.find((f) => f.id === selected.fixtureId) : undefined;

  const groupMembers = useMemo(() => {
    if (selectedGroup === null) return [];
    if (selectedGroup === "__all__") return patch;
    return patch.filter((p) => p.groups.includes(selectedGroup));
  }, [patch, selectedGroup]);

  const isGroupMode = selectedGroup !== null && groupMembers.length > 0;
  const activeTargetGroups =
    selectedGroup === "__all__" ? [] : selectedGroup ? [selectedGroup] : [];

  const representativeEntry = isGroupMode ? groupMembers[0] : selected;
  const state: AbstractFixtureState = (representativeEntry &&
    baseStates[representativeEntry.id]) || {
    dimmer: 0.8,
    shutterOpen: true,
    strobeHz: 0,
    panDeg: 0,
    tiltDeg: -35,
    color: [0.35, 0.75, 1],
    zoom: 0.35,
  };

  if (patch.length === 0 || !selected || !profile) {
    return (
      <div className="py-8 text-center text-xs text-zinc-500">
        Kein Fixture gepatcht. Im Tab &bdquo;Patch&ldquo; ein Gerät anlegen.
      </div>
    );
  }

  const updateDimmer = (dimmer: number) => {
    if (isGroupMode) {
      onApplyGroupState({ targetGroups: activeTargetGroups, dimmer });
    } else {
      onUpdateBaseState(selected.id, { ...state, dimmer });
    }
  };

  const updateShutter = (shutterOpen: boolean) => {
    if (isGroupMode) {
      onApplyGroupState({ targetGroups: activeTargetGroups, shutterOpen });
    } else {
      onUpdateBaseState(selected.id, { ...state, shutterOpen });
    }
  };

  const updateStrobe = (strobeHz: number) => {
    if (isGroupMode) {
      onApplyGroupState({ targetGroups: activeTargetGroups, strobeHz });
    } else {
      onUpdateBaseState(selected.id, { ...state, strobeHz });
    }
  };

  const updateColor = (color: [number, number, number]) => {
    if (isGroupMode) {
      onApplyGroupState({ targetGroups: activeTargetGroups, color });
    } else {
      onUpdateBaseState(selected.id, { ...state, color });
    }
  };

  const updateSingle = (partial: Partial<AbstractFixtureState>) => {
    onUpdateBaseState(selected.id, { ...state, ...partial });
  };

  const beamDeg =
    profile.physical.beamAngleMinDeg +
    state.zoom * (profile.physical.beamAngleMaxDeg - profile.physical.beamAngleMinDeg);

  return (
    <div className="space-y-4">
      {/* Group Selector */}
      <div className="space-y-1.5">
        <div className="flex items-center justify-between text-[10px] font-medium uppercase tracking-wider text-zinc-500">
          <span className="inline-flex items-center gap-1">
            <Layers className="h-3 w-3" />
            Gruppen
          </span>
          {isGroupMode && (
            <span className="font-mono text-amber-400">
              {selectedGroup === "__all__" ? "Alle" : formatGroupLabel(selectedGroup)} (
              {groupMembers.length})
            </span>
          )}
        </div>
        <div className="flex flex-wrap gap-1">
          <Button
            size="xs"
            variant={selectedGroup === "__all__" ? "active" : "secondary"}
            onClick={() => onSelectGroup(selectedGroup === "__all__" ? null : "__all__")}
          >
            Alle ({patch.length})
          </Button>
          {groups.slice(0, 6).map((g) => (
            <Button
              key={g.id}
              size="xs"
              variant={selectedGroup === g.id ? "active" : "secondary"}
              onClick={() => onSelectGroup(selectedGroup === g.id ? null : g.id)}
            >
              {g.label}
            </Button>
          ))}
        </div>
      </div>

      {/* Individual Fixture Selector Pills */}
      <div className="space-y-1.5">
        <div className="text-[10px] font-medium uppercase tracking-wider text-zinc-500">
          Einzel-Fixtures
        </div>
        <div className="flex flex-wrap gap-1">
          {patch.map((entry) => {
            const highlighted = isGroupMode
              ? groupMembers.some((m) => m.id === entry.id)
              : entry.id === selected.id;
            return (
              <Button
                key={entry.id}
                size="xs"
                variant={highlighted ? "active" : "secondary"}
                onClick={() => {
                  onSelectGroup(null);
                  onSelectPatch(entry.id);
                }}
              >
                {entry.name}
              </Button>
            );
          })}
        </div>
      </div>

      {/* Intensity & Shutter */}
      <div className="space-y-3 rounded-md border border-zinc-800/80 bg-zinc-900/40 p-3">
        <div className="space-y-1">
          <div className="flex items-center justify-between text-[11px]">
            <span className="text-zinc-400">
              Dimmer {isGroupMode ? "· Gruppe" : ""}
            </span>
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
            onValueChange={([v]) => updateDimmer(v)}
          />
        </div>

        <div className="flex items-center justify-between pt-0.5">
          <span className="text-[11px] text-zinc-400">Shutter Open</span>
          <Switch checked={state.shutterOpen} onCheckedChange={updateShutter} />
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
            onValueChange={([v]) => updateStrobe(v)}
          />
        </div>

        {!isGroupMode && profile.physical.beamAngleMaxDeg > profile.physical.beamAngleMinDeg && (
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
              onValueChange={([v]) => updateSingle({ zoom: v })}
            />
          </div>
        )}
      </div>

      {/* Pan / Tilt XY Pad (Individual Moving Head or Laser) */}
      {!isGroupMode &&
        (profile.fixtureType === "movingHead" || profile.fixtureType === "laser") && (
          <div className="rounded-md border border-zinc-800/80 bg-zinc-900/40 p-3">
            <PanTiltPad
              panDeg={state.panDeg}
              tiltDeg={state.tiltDeg}
              panRangeDeg={profile.physical.panRangeDeg}
              tiltRangeDeg={profile.physical.tiltRangeDeg}
              onChange={(panDeg, tiltDeg) => updateSingle({ panDeg, tiltDeg })}
            />
          </div>
        )}

      {/* Color Picker & Palettes */}
      <div className="space-y-2 rounded-md border border-zinc-800/80 bg-zinc-900/40 p-3">
        <div className="flex items-center justify-between">
          <span className="text-[11px] font-medium text-zinc-400">
            Farbe {isGroupMode ? "· Gruppe" : ""}
          </span>
          <label className="flex items-center gap-1.5 cursor-pointer">
            <span className="font-mono text-[10px] uppercase text-zinc-500">
              {rgbToHex(state.color)}
            </span>
            <input
              type="color"
              value={rgbToHex(state.color)}
              onChange={(e) => updateColor(hexToRgb(e.target.value))}
              className="h-5 w-5 cursor-pointer rounded border border-zinc-700 bg-transparent p-0"
            />
          </label>
        </div>
        <div className="grid grid-cols-8 gap-1.5">
          {COLOR_PALETTES.map((swatch) => (
            <button
              key={swatch.name}
              title={`${swatch.name} (Taste ${swatch.key})`}
              onClick={() => updateColor(swatch.rgb)}
              className="group relative h-6 w-full rounded border border-zinc-700/70 transition-transform hover:scale-105 cursor-pointer"
              style={{ backgroundColor: swatch.hex }}
            >
              <span className="absolute bottom-0 right-0.5 text-[8px] font-mono font-bold text-black/60 opacity-0 transition-opacity group-hover:opacity-100">
                {swatch.key}
              </span>
            </button>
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
