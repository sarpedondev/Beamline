import { useMemo, useState } from "react";
import {
  ChevronDown,
  ChevronRight,
  Copy,
  Pause,
  Plus,
  Trash2,
} from "lucide-react";
import type {
  EffectKind,
  EffectLayer,
  MibConfig,
  PatchEntry,
  ShowPhase,
} from "../../types/beamline";
import { collectFixtureGroups, formatGroupLabel } from "../../lib/groups";
import { Button } from "../ui/button";
import { Slider } from "../ui/slider";
import { Switch } from "../ui/switch";

interface EffectsPanelProps {
  effects: EffectLayer[];
  shows: ShowPhase[];
  patch: PatchEntry[];
  activePhaseId: string | null;
  manualPausesEffects: boolean;
  mib: MibConfig;
  onUpdateEffect: (effect: EffectLayer) => void;
  onDeleteEffect: (effectId: string) => void;
  onUpdateShowPhase: (phase: ShowPhase) => void;
  onSelectPhase: (phaseId: string | null) => void;
  onSetManualPausesEffects: (paused: boolean) => void;
  onUpdateMib: (mib: MibConfig) => void;
}

const EFFECT_KIND_META: Record<
  EffectKind,
  { label: string; defaultName: string; defaultSpeed: number; defaultSize: number; defaultSpread: number }
> = {
  panTiltCircle: {
    label: "Pan/Tilt Circle",
    defaultName: "Circle Sweep",
    defaultSpeed: 0.125,
    defaultSize: 28,
    defaultSpread: 90,
  },
  panTiltFigure8: {
    label: "Pan/Tilt Figure-8",
    defaultName: "Figure-8",
    defaultSpeed: 0.125,
    defaultSize: 32,
    defaultSpread: 90,
  },
  tiltSweep: {
    label: "Hoch/Runter (Tilt)",
    defaultName: "Hoch/Runter",
    defaultSpeed: 0.25,
    defaultSize: 15,
    defaultSpread: 0,
  },
  panSweep: {
    label: "Links/Rechts (Pan)",
    defaultName: "Links/Rechts",
    defaultSpeed: 0.25,
    defaultSize: 30,
    defaultSpread: 0,
  },
  dimmerPulse: {
    label: "Dimmer Pulse",
    defaultName: "Dimmer Pulse",
    defaultSpeed: 0.5,
    defaultSize: 0.75,
    defaultSpread: 45,
  },
  colorRainbow: {
    label: "Color Rainbow",
    defaultName: "Rainbow Flow",
    defaultSpeed: 0.0625,
    defaultSize: 1.0,
    defaultSpread: 35,
  },
  strobe: {
    label: "Strobe",
    defaultName: "Strobe Burst",
    defaultSpeed: 1.0,
    defaultSize: 10,
    defaultSpread: 0,
  },
};

export function EffectsPanel({
  effects,
  shows,
  patch,
  activePhaseId,
  manualPausesEffects,
  mib,
  onUpdateEffect,
  onDeleteEffect,
  onUpdateShowPhase,
  onSelectPhase,
  onSetManualPausesEffects,
  onUpdateMib,
}: EffectsPanelProps) {
  const [creating, setCreating] = useState(false);
  const [newKind, setNewKind] = useState<EffectKind>("dimmerPulse");
  const [newName, setNewName] = useState("");
  const [newGroups, setNewGroups] = useState<string[]>([]);
  const [expandedId, setExpandedId] = useState<string | null>(null);

  const groups = useMemo(() => collectFixtureGroups(patch), [patch]);
  const isManualPaused = activePhaseId === null && manualPausesEffects;

  const activePhase = shows.find((s) => s.id === activePhaseId) ?? null;

  const handleCreateEffect = (e: React.FormEvent) => {
    e.preventDefault();
    const meta = EFFECT_KIND_META[newKind];
    const id = `fx-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 6)}`;
    const nextPriority =
      effects.reduce((max, fx) => Math.max(max, fx.priority), 0) + 5;
    const created: EffectLayer = {
      id,
      name: newName.trim() || meta.defaultName,
      kind: newKind,
      enabled: !isManualPaused,
      targetGroups: newGroups,
      speedCyclesPerBeat: meta.defaultSpeed,
      size: meta.defaultSize,
      mix: 1.0,
      phaseSpreadDeg: meta.defaultSpread,
      priority: nextPriority,
    };
    onUpdateEffect(created);
    setCreating(false);
    setNewName("");
    setNewGroups([]);
    setExpandedId(id);
  };

  const handleDuplicate = (fx: EffectLayer) => {
    const id = `fx-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 6)}`;
    const copy: EffectLayer = {
      ...fx,
      id,
      name: `${fx.name} (Kopie)`,
      enabled: false,
      targetGroups: [...fx.targetGroups],
      priority: fx.priority + 1,
    };
    onUpdateEffect(copy);
    setExpandedId(id);
  };

  const toggleEffectGroup = (fx: EffectLayer, groupId: string) => {
    const has = fx.targetGroups.includes(groupId);
    const next = has
      ? fx.targetGroups.filter((g) => g !== groupId)
      : [...fx.targetGroups, groupId];
    onUpdateEffect({ ...fx, targetGroups: next });
  };

  const toggleEffectInPhase = (phase: ShowPhase, effectId: string) => {
    const has = phase.effectIds.includes(effectId);
    const effectIds = has
      ? phase.effectIds.filter((id) => id !== effectId)
      : [...phase.effectIds, effectId];
    onUpdateShowPhase({ ...phase, effectIds });
  };

  return (
    <div className="space-y-4">
      {/* Show Phases + Manual Pause */}
      <div className="space-y-2.5 rounded-md border border-zinc-800/80 bg-zinc-900/40 p-3">
        <div className="flex items-center justify-between">
          <span className="text-[11px] font-medium text-zinc-400">Show-Phase</span>
          {isManualPaused && (
            <span className="inline-flex items-center gap-1 rounded bg-zinc-800/90 px-1.5 py-0.5 text-[10px] text-zinc-400">
              <Pause className="h-2.5 w-2.5" />
              Auto-Bewegung pausiert
            </span>
          )}
        </div>

        <div className="flex flex-wrap gap-1">
          <Button
            size="xs"
            variant={activePhaseId === null ? "active" : "secondary"}
            onClick={() => onSelectPhase(null)}
          >
            Manuell
          </Button>
          {shows.map((phase) => (
            <Button
              key={phase.id}
              size="xs"
              variant={activePhaseId === phase.id ? "active" : "secondary"}
              onClick={() => onSelectPhase(phase.id)}
            >
              {phase.name}
            </Button>
          ))}
        </div>

        <div className="flex items-center justify-between border-t border-zinc-800/60 pt-2">
          <div className="pr-2">
            <div className="text-[11px] text-zinc-300">Manuell pausiert Effekte</div>
            <div className="text-[10px] text-zinc-500">
              Stoppt Auto-Effekte, Effekt-Motoren & Laser-Bewegung im Manuell-Modus
            </div>
          </div>
          <Switch
            checked={manualPausesEffects}
            onCheckedChange={onSetManualPausesEffects}
          />
        </div>
      </div>

      {/* Move in Black */}
      <div className="space-y-2.5 rounded-md border border-zinc-800/80 bg-zinc-900/40 p-3">
        <div className="flex items-center justify-between">
          <div>
            <div className="text-xs font-medium text-zinc-200">Move in Black</div>
            <div className="text-[10px] text-zinc-500">
              Dunkelfahrt anhand Pan/Tilt-Speed + Vorlauf
            </div>
          </div>
          <Switch
            checked={mib.enabled}
            onCheckedChange={(enabled) => onUpdateMib({ ...mib, enabled })}
          />
        </div>
        {mib.enabled && (
          <div className="space-y-1 pt-1">
            <div className="flex items-center justify-between text-[11px]">
              <span className="text-zinc-400">Vorlaufzeit</span>
              <span className="font-mono text-zinc-300 tabular-nums">
                {mib.leadTimeSec.toFixed(2)} s
              </span>
            </div>
            <Slider
              min={0}
              max={1}
              step={0.05}
              value={[mib.leadTimeSec]}
              onValueChange={([v]) => onUpdateMib({ ...mib, leadTimeSec: v })}
            />
          </div>
        )}
      </div>

      {/* Composable Abstract Effect Layers + Editor */}
      <div className="space-y-2">
        <div className="flex items-center justify-between">
          <span className="text-[11px] font-medium text-zinc-400">
            Effekt-Layer ({effects.length})
          </span>
          <Button
            size="xs"
            variant={creating ? "active" : "secondary"}
            onClick={() => setCreating((v) => !v)}
          >
            <Plus className="h-3 w-3" />
            Neu
          </Button>
        </div>

        {/* Inline New Effect Creator */}
        {creating && (
          <form
            onSubmit={handleCreateEffect}
            className="space-y-2.5 rounded-md border border-amber-500/35 bg-zinc-900/70 p-3"
          >
            <div className="grid grid-cols-2 gap-2">
              <div className="space-y-1">
                <label className="text-[10px] text-zinc-400">Effekt-Typ</label>
                <select
                  value={newKind}
                  onChange={(e) => setNewKind(e.target.value as EffectKind)}
                  className="h-7 w-full rounded border border-zinc-700 bg-zinc-950 px-2 text-[11px] text-zinc-200 outline-none focus:border-amber-500/60"
                >
                  {(Object.keys(EFFECT_KIND_META) as EffectKind[]).map((k) => (
                    <option key={k} value={k}>
                      {EFFECT_KIND_META[k].label}
                    </option>
                  ))}
                </select>
              </div>
              <div className="space-y-1">
                <label className="text-[10px] text-zinc-400">Name</label>
                <input
                  type="text"
                  value={newName}
                  onChange={(e) => setNewName(e.target.value)}
                  placeholder={EFFECT_KIND_META[newKind].defaultName}
                  className="h-7 w-full rounded border border-zinc-700 bg-zinc-950 px-2 text-[11px] text-zinc-200 outline-none focus:border-amber-500/60"
                />
              </div>
            </div>

            <div className="space-y-1">
              <div className="text-[10px] text-zinc-400">Ziel-Gruppen</div>
              <div className="flex flex-wrap gap-1">
                <button
                  type="button"
                  onClick={() => setNewGroups([])}
                  className={`rounded px-1.5 py-0.5 text-[10px] border cursor-pointer transition-colors ${
                    newGroups.length === 0
                      ? "border-amber-500/50 bg-amber-500/15 text-amber-300"
                      : "border-zinc-800 bg-zinc-950 text-zinc-400 hover:text-zinc-200"
                  }`}
                >
                  Alle
                </button>
                {groups.map((g) => {
                  const selected = newGroups.includes(g.id);
                  return (
                    <button
                      key={g.id}
                      type="button"
                      onClick={() =>
                        setNewGroups((prev) =>
                          selected ? prev.filter((id) => id !== g.id) : [...prev, g.id],
                        )
                      }
                      className={`rounded px-1.5 py-0.5 text-[10px] border cursor-pointer transition-colors ${
                        selected
                          ? "border-amber-500/50 bg-amber-500/15 text-amber-300"
                          : "border-zinc-800 bg-zinc-950 text-zinc-400 hover:text-zinc-200"
                      }`}
                    >
                      {g.label}
                    </button>
                  );
                })}
              </div>
            </div>

            <div className="flex justify-end gap-1.5 pt-0.5">
              <Button type="button" size="xs" variant="ghost" onClick={() => setCreating(false)}>
                Abbrechen
              </Button>
              <Button type="submit" size="xs" variant="default">
                Erstellen
              </Button>
            </div>
          </form>
        )}

        {effects.map((fx) => {
          const isSweep = fx.kind === "tiltSweep" || fx.kind === "panSweep";
          const isMotion =
            fx.kind === "panTiltCircle" || fx.kind === "panTiltFigure8" || isSweep;
          const isStrobe = fx.kind === "strobe";
          const sizeMax = isMotion ? 90 : isStrobe ? 20 : 1;
          // Sweeps also drive small lasers (a few degrees), so allow fine steps.
          const sizeStep = isSweep ? 0.1 : isMotion ? 1 : isStrobe ? 0.5 : 0.05;
          const sizeLabel = isMotion
            ? `${fx.size.toFixed(isSweep ? 1 : 0)}°`
            : isStrobe
              ? `${fx.size.toFixed(1)} Hz`
              : `${Math.round(fx.size * 100)}%`;

          const activeByPhase = activePhase?.effectIds.includes(fx.id) ?? false;
          const effectivelyRunning = !isManualPaused && (fx.enabled || activeByPhase);
          const isExpanded = expandedId === fx.id;

          return (
            <div
              key={fx.id}
              className={`space-y-2.5 rounded-md border p-2.5 transition-colors ${
                effectivelyRunning
                  ? "border-amber-500/35 bg-zinc-900/60"
                  : "border-zinc-800/80 bg-zinc-900/40"
              }`}
            >
              {/* Header row */}
              <div className="flex items-center gap-1.5">
                <button
                  type="button"
                  onClick={() => setExpandedId(isExpanded ? null : fx.id)}
                  className="flex min-w-0 flex-1 items-center gap-1.5 text-left cursor-pointer"
                >
                  {isExpanded ? (
                    <ChevronDown className="h-3.5 w-3.5 shrink-0 text-zinc-500" />
                  ) : (
                    <ChevronRight className="h-3.5 w-3.5 shrink-0 text-zinc-500" />
                  )}
                  <div className="min-w-0 flex-1">
                    <div className="flex items-center gap-1.5">
                      <span className="truncate text-xs font-medium text-zinc-200">{fx.name}</span>
                      {activeByPhase && (
                        <span className="shrink-0 rounded bg-cyan-500/15 px-1 py-0.2 text-[9px] font-medium text-cyan-300">
                          Phase
                        </span>
                      )}
                    </div>
                    <div className="truncate text-[10px] text-zinc-500">
                      {EFFECT_KIND_META[fx.kind].label} ·{" "}
                      {fx.targetGroups.length === 0
                        ? "Alle Fixtures"
                        : fx.targetGroups.map(formatGroupLabel).join(", ")}
                    </div>
                  </div>
                </button>

                <Button
                  size="icon"
                  variant="ghost"
                  className="h-6 w-6"
                  title="Effekt duplizieren"
                  onClick={() => handleDuplicate(fx)}
                >
                  <Copy className="h-3 w-3" />
                </Button>
                <Button
                  size="icon"
                  variant="ghost"
                  className="h-6 w-6 hover:text-red-400"
                  title="Effekt löschen"
                  onClick={() => onDeleteEffect(fx.id)}
                >
                  <Trash2 className="h-3 w-3" />
                </Button>
                <Switch
                  checked={fx.enabled}
                  onCheckedChange={(enabled) => onUpdateEffect({ ...fx, enabled })}
                />
              </div>

              {/* Expanded Editor Controls */}
              {isExpanded && (
                <div className="space-y-3 border-t border-zinc-800/60 pt-2.5">
                  {/* Name & Kind */}
                  <div className="grid grid-cols-2 gap-2">
                    <div className="space-y-1">
                      <label className="text-[10px] text-zinc-500">Name</label>
                      <input
                        type="text"
                        value={fx.name}
                        onChange={(e) => onUpdateEffect({ ...fx, name: e.target.value })}
                        className="h-6 w-full rounded border border-zinc-800 bg-zinc-950 px-2 text-[11px] text-zinc-200 outline-none focus:border-amber-500/50"
                      />
                    </div>
                    <div className="space-y-1">
                      <label className="text-[10px] text-zinc-500">Typ</label>
                      <select
                        value={fx.kind}
                        onChange={(e) => {
                          const nextKind = e.target.value as EffectKind;
                          const meta = EFFECT_KIND_META[nextKind];
                          onUpdateEffect({
                            ...fx,
                            kind: nextKind,
                            size: meta.defaultSize,
                            speedCyclesPerBeat: meta.defaultSpeed,
                          });
                        }}
                        className="h-6 w-full rounded border border-zinc-800 bg-zinc-950 px-1.5 text-[11px] text-zinc-200 outline-none focus:border-amber-500/50"
                      >
                        {(Object.keys(EFFECT_KIND_META) as EffectKind[]).map((k) => (
                          <option key={k} value={k}>
                            {EFFECT_KIND_META[k].label}
                          </option>
                        ))}
                      </select>
                    </div>
                  </div>

                  {/* Target Fixture Groups */}
                  <div className="space-y-1">
                    <div className="text-[10px] text-zinc-500">Ziel-Gruppen</div>
                    <div className="flex flex-wrap gap-1">
                      <button
                        type="button"
                        onClick={() => onUpdateEffect({ ...fx, targetGroups: [] })}
                        className={`rounded px-1.5 py-0.5 text-[10px] border cursor-pointer transition-colors ${
                          fx.targetGroups.length === 0
                            ? "border-amber-500/50 bg-amber-500/15 text-amber-300"
                            : "border-zinc-800 bg-zinc-950 text-zinc-400 hover:text-zinc-200"
                        }`}
                      >
                        Alle
                      </button>
                      {groups.map((g) => {
                        const active = fx.targetGroups.includes(g.id);
                        return (
                          <button
                            key={g.id}
                            type="button"
                            onClick={() => toggleEffectGroup(fx, g.id)}
                            className={`rounded px-1.5 py-0.5 text-[10px] border cursor-pointer transition-colors ${
                              active
                                ? "border-amber-500/50 bg-amber-500/15 text-amber-300"
                                : "border-zinc-800 bg-zinc-950 text-zinc-400 hover:text-zinc-200"
                            }`}
                          >
                            {g.label}
                          </button>
                        );
                      })}
                    </div>
                  </div>

                  {/* Show Phase membership */}
                  {shows.length > 0 && (
                    <div className="space-y-1">
                      <div className="text-[10px] text-zinc-500">Aktiv in Show-Phasen</div>
                      <div className="flex flex-wrap gap-1">
                        {shows.map((phase) => {
                          const linked = phase.effectIds.includes(fx.id);
                          return (
                            <button
                              key={phase.id}
                              type="button"
                              onClick={() => toggleEffectInPhase(phase, fx.id)}
                              className={`rounded px-1.5 py-0.5 text-[10px] border cursor-pointer transition-colors ${
                                linked
                                  ? "border-cyan-500/50 bg-cyan-500/15 text-cyan-300"
                                  : "border-zinc-800 bg-zinc-950 text-zinc-500 hover:text-zinc-200"
                              }`}
                            >
                              {phase.name}
                            </button>
                          );
                        })}
                      </div>
                    </div>
                  )}

                  {/* Parameter Sliders */}
                  <div className="space-y-2 pt-0.5">
                    {!isStrobe && (
                      <div className="space-y-0.5">
                        <div className="flex justify-between text-[10px] text-zinc-400">
                          <span>Speed (Zyklen/Beat)</span>
                          <span className="font-mono text-zinc-300 tabular-nums">
                            {fx.speedCyclesPerBeat.toFixed(2)}×
                          </span>
                        </div>
                        <Slider
                          accent="cyan"
                          min={0.03}
                          max={2}
                          step={0.01}
                          value={[fx.speedCyclesPerBeat]}
                          onValueChange={([v]) =>
                            onUpdateEffect({ ...fx, speedCyclesPerBeat: v })
                          }
                        />
                      </div>
                    )}

                    <div className="space-y-0.5">
                      <div className="flex justify-between text-[10px] text-zinc-400">
                        <span>{isStrobe ? "Frequenz" : "Größe / Tiefe"}</span>
                        <span className="font-mono text-zinc-300 tabular-nums">{sizeLabel}</span>
                      </div>
                      <Slider
                        accent="amber"
                        min={0}
                        max={sizeMax}
                        step={sizeStep}
                        value={[fx.size]}
                        onValueChange={([v]) => onUpdateEffect({ ...fx, size: v })}
                      />
                    </div>

                    {!isStrobe && (
                      <div className="space-y-0.5">
                        <div className="flex justify-between text-[10px] text-zinc-400">
                          <span>Phase-Spread</span>
                          <span className="font-mono text-zinc-300 tabular-nums">
                            {Math.round(fx.phaseSpreadDeg)}°
                          </span>
                        </div>
                        <Slider
                          min={0}
                          max={360}
                          step={5}
                          value={[fx.phaseSpreadDeg]}
                          onValueChange={([v]) =>
                            onUpdateEffect({ ...fx, phaseSpreadDeg: v })
                          }
                        />
                      </div>
                    )}

                    <div className="space-y-0.5">
                      <div className="flex justify-between text-[10px] text-zinc-400">
                        <span>Mix</span>
                        <span className="font-mono text-zinc-300 tabular-nums">
                          {Math.round(fx.mix * 100)}%
                        </span>
                      </div>
                      <Slider
                        min={0}
                        max={1}
                        step={0.05}
                        value={[fx.mix]}
                        onValueChange={([v]) => onUpdateEffect({ ...fx, mix: v })}
                      />
                    </div>
                  </div>
                </div>
              )}
            </div>
          );
        })}
      </div>
    </div>
  );
}
