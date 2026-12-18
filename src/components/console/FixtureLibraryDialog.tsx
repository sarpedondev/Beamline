import { useEffect, useMemo, useState } from "react";
import { Copy, Plus, RotateCcw, Save, Trash2, Undo2 } from "lucide-react";
import type {
  ChannelRole,
  ChannelSpec,
  ColorWheelSlot,
  DimmerStrobeSpec,
  FixtureMode,
  FixtureOrigin,
  FixtureProfile,
  FixtureType,
  PatchEntry,
  ShutterRange,
} from "../../types/beamline";
import { Button } from "../ui/button";
import { Dialog, DialogContent, DialogDescription, DialogTitle } from "../ui/dialog";
import { Input } from "../ui/input";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "../ui/select";
import { Switch } from "../ui/switch";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "../ui/tabs";

const FIXTURE_TYPE_LABELS: Record<FixtureType, string> = {
  movingHead: "Moving Head",
  staticLight: "Scheinwerfer / PAR",
  lightBar: "LED-Bar",
  beamEffect: "Beam-Effekt",
  laser: "Laser",
};

const ROLE_LABELS: Record<ChannelRole, string> = {
  dimmer: "Dimmer",
  shutterStrobe: "Shutter / Strobe",
  dimmerStrobeCombo: "Dimmer + Strobe (kombiniert)",
  laserMode: "Laser-Modus",
  pan: "Pan",
  tilt: "Tilt",
  red: "Rot",
  green: "Grün",
  blue: "Blau",
  white: "Weiß",
  amber: "Amber",
  uv: "UV",
  colorWheel: "Farbrad",
  zoom: "Zoom / Größe",
  focus: "Fokus",
  gobo: "Gobo / Muster",
  speed: "Speed",
  motor: "Motor",
  control: "Steuerung",
  generic: "Sonstiges (fester Wert)",
};

const ORIGIN_LABELS: Record<FixtureOrigin, { label: string; className: string }> = {
  builtin: { label: "Eingebaut", className: "border-zinc-700 text-zinc-400" },
  customized: { label: "Angepasst", className: "border-amber-500/50 text-amber-300" },
  user: { label: "Eigenes", className: "border-sky-500/50 text-sky-300" },
};

const DEFAULT_SHUTTER: ShutterRange = {
  closedValue: 0,
  openValue: 255,
  strobeStart: 16,
  strobeEnd: 239,
  strobeMinHz: 1,
  strobeMaxHz: 20,
  hasClosedState: true,
};

const DEFAULT_DIMMER_STROBE: DimmerStrobeSpec = {
  closedEnd: 7,
  dimmerStart: 8,
  dimmerEnd: 134,
  dimmerInverted: false,
  strobeStart: 135,
  strobeEnd: 239,
  strobeMinHz: 1,
  strobeMaxHz: 20,
  openStart: 240,
};

function slugify(text: string): string {
  return (
    text
      .toLowerCase()
      .normalize("NFKD")
      .replace(/[\u0300-\u036f]/g, "")
      .replace(/[^a-z0-9]+/g, "-")
      .replace(/^-+|-+$/g, "") || "fixture"
  );
}

function uniqueId(base: string, taken: Set<string>): string {
  if (!taken.has(base)) return base;
  for (let i = 2; ; i++) {
    const candidate = `${base}-${i}`;
    if (!taken.has(candidate)) return candidate;
  }
}

function newProfileTemplate(): FixtureProfile {
  return {
    schemaVersion: 1,
    id: "",
    name: "Neues Gerät",
    manufacturer: "",
    fixtureType: "staticLight",
    segmentCount: 1,
    physical: {
      panRangeDeg: 0,
      tiltRangeDeg: 0,
      panSpeedDegPerSec: 0,
      tiltSpeedDegPerSec: 0,
      beamAngleMinDeg: 25,
      beamAngleMaxDeg: 25,
      maxLumens: 1000,
    },
    modes: [
      {
        name: "3ch RGB",
        channelCount: 3,
        channels: [
          { name: "Rot", role: "red", offset: 0, segment: 0, defaultValue: 0 },
          { name: "Grün", role: "green", offset: 1, segment: 0, defaultValue: 0 },
          { name: "Blau", role: "blue", offset: 2, segment: 0, defaultValue: 0 },
        ],
      },
    ],
  };
}

/** Removes role-specific data that does not belong to the channel's role. */
function withRole(ch: ChannelSpec, role: ChannelRole): ChannelSpec {
  const next: ChannelSpec = { ...ch, role };
  if (role !== "colorWheel") delete next.colorWheelSlots;
  else if (!next.colorWheelSlots?.length)
    next.colorWheelSlots = [{ name: "Offen", dmxStart: 0, dmxEnd: 9, rgb: [255, 255, 255] }];
  if (role !== "shutterStrobe") delete next.shutterRange;
  else next.shutterRange ??= { ...DEFAULT_SHUTTER };
  if (role !== "dimmerStrobeCombo") delete next.dimmerStrobe;
  else next.dimmerStrobe ??= { ...DEFAULT_DIMMER_STROBE };
  return next;
}

function firstFreeSlot(mode: FixtureMode): number {
  const used = new Set<number>();
  for (const ch of mode.channels) {
    used.add(ch.offset);
    if (ch.fineOffset !== undefined) used.add(ch.fineOffset);
  }
  let slot = 0;
  while (used.has(slot)) slot++;
  return slot;
}

function rgbToHex(rgb: [number, number, number]): string {
  return `#${rgb.map((v) => Math.round(v).toString(16).padStart(2, "0")).join("")}`;
}

function hexToRgb(hex: string): [number, number, number] {
  const n = Number.parseInt(hex.slice(1), 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

const clampByte = (v: number) => Math.max(0, Math.min(255, Math.round(v)));

interface NumberFieldProps {
  label: string;
  value: number;
  onChange: (value: number) => void;
  min?: number;
  max?: number;
  step?: number;
}

function NumberField({ label, value, onChange, min, max, step }: NumberFieldProps) {
  return (
    <label className="space-y-1">
      <span className="text-[10px] text-zinc-500">{label}</span>
      <Input
        type="number"
        value={value}
        min={min}
        max={max}
        step={step}
        onChange={(e) => {
          let v = Number(e.target.value);
          if (!Number.isFinite(v)) v = 0;
          if (min !== undefined) v = Math.max(min, v);
          if (max !== undefined) v = Math.min(max, v);
          onChange(v);
        }}
      />
    </label>
  );
}

export interface FixtureLibraryDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  fixtures: FixtureProfile[];
  origins: Record<string, FixtureOrigin>;
  patch: PatchEntry[];
  /** Profile to select when the dialog opens. */
  initialFixtureId?: string | null;
  onSave: (profile: FixtureProfile) => Promise<void>;
  onReset: (fixtureId: string) => Promise<void>;
  onUpsertPatch: (entry: PatchEntry) => void;
}

export function FixtureLibraryDialog({
  open,
  onOpenChange,
  fixtures,
  origins,
  patch,
  initialFixtureId,
  onSave,
  onReset,
  onUpsertPatch,
}: FixtureLibraryDialogProps) {
  const [selectedId, setSelectedId] = useState<string | null>(null);
  /** Edited copy of the selected profile (or a new one, then `isNew`). */
  const [draft, setDraft] = useState<FixtureProfile | null>(null);
  /** JSON of the profile the draft was loaded from; differs from the draft when edited. */
  const [baseline, setBaseline] = useState("");
  const [isNew, setIsNew] = useState(false);
  /** Original mode names per draft mode index, to carry renames over to the patch. */
  const [modeOrigNames, setModeOrigNames] = useState<(string | null)[]>([]);
  const [modeIdx, setModeIdx] = useState(0);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [jsonText, setJsonText] = useState("");
  const [jsonError, setJsonError] = useState<string | null>(null);
  const [tab, setTab] = useState("form");

  const original = useMemo(
    () => (isNew ? null : (fixtures.find((f) => f.id === selectedId) ?? null)),
    [fixtures, selectedId, isNew],
  );
  const dirty = isNew || (draft !== null && JSON.stringify(draft) !== baseline);

  const loadProfile = (profile: FixtureProfile | null, asNew = false, keepView = false) => {
    setDraft(profile ? structuredClone(profile) : null);
    setBaseline(profile ? JSON.stringify(profile) : "");
    setIsNew(asNew);
    setModeOrigNames(asNew || !profile ? [] : profile.modes.map((m) => m.name));
    setModeIdx((i) => (keepView && profile ? Math.min(i, Math.max(0, profile.modes.length - 1)) : 0));
    setError(null);
    setJsonError(null);
    if (!keepView) setTab("form");
  };

  // Select a profile whenever the dialog opens.
  useEffect(() => {
    if (!open) return;
    const start =
      fixtures.find((f) => f.id === initialFixtureId) ?? fixtures.find((f) => f.id === selectedId) ?? fixtures[0] ?? null;
    setSelectedId(start?.id ?? null);
    loadProfile(start);
    // Only on open: later fixture updates are handled by the effect below.
  }, [open]);

  // The library changed underneath (reset to built-in, save round trip):
  // pick up the new version unless the user has unsaved edits.
  useEffect(() => {
    if (isNew || !original) return;
    const json = JSON.stringify(original);
    if (json === baseline) return;
    if (draft && JSON.stringify(draft) !== baseline) return;
    loadProfile(original, false, true);
  }, [original]);

  useEffect(() => {
    if (tab === "json" && draft) setJsonText(JSON.stringify(draft, null, 2));
    setJsonError(null);
  }, [tab]);

  const usage = (id: string) => patch.filter((p) => p.fixtureId === id);

  const selectProfile = (id: string) => {
    if (dirty) return;
    setSelectedId(id);
    loadProfile(fixtures.find((f) => f.id === id) ?? null);
  };

  const startNew = (base?: FixtureProfile) => {
    if (dirty) return;
    const template = base
      ? { ...structuredClone(base), id: "", name: `${base.name} (Kopie)` }
      : newProfileTemplate();
    delete template.oflSource;
    setSelectedId(null);
    loadProfile(template, true);
  };

  const update = (partial: Partial<FixtureProfile>) => setDraft((d) => (d ? { ...d, ...partial } : d));
  const updatePhysical = (partial: Partial<FixtureProfile["physical"]>) =>
    setDraft((d) => (d ? { ...d, physical: { ...d.physical, ...partial } } : d));
  const updateMode = (idx: number, fn: (m: FixtureMode) => FixtureMode) =>
    setDraft((d) => (d ? { ...d, modes: d.modes.map((m, i) => (i === idx ? fn(m) : m)) } : d));
  const updateChannel = (chIdx: number, fn: (c: ChannelSpec) => ChannelSpec) =>
    updateMode(modeIdx, (m) => ({ ...m, channels: m.channels.map((c, i) => (i === chIdx ? fn(c) : c)) }));

  const handleSave = async () => {
    if (!draft) return;
    setBusy(true);
    setError(null);
    try {
      let profile = draft;
      if (isNew) {
        const taken = new Set(fixtures.map((f) => f.id));
        const base = slugify([draft.manufacturer, draft.name].filter(Boolean).join(" "));
        profile = { ...draft, id: uniqueId(base, taken) };
      }
      await onSave(profile);

      // Carry renamed modes over to patch entries that use them.
      if (!isNew) {
        draft.modes.forEach((mode, i) => {
          const before = modeOrigNames[i];
          if (!before || before === mode.name) return;
          for (const entry of patch) {
            if (entry.fixtureId === profile.id && entry.modeName === before) {
              onUpsertPatch({ ...entry, modeName: mode.name });
            }
          }
        });
      }
      setSelectedId(profile.id);
      setIsNew(false);
      setDraft(profile);
      setBaseline(JSON.stringify(profile));
      setModeOrigNames(profile.modes.map((m) => m.name));
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  };

  const handleReset = async () => {
    if (!original) return;
    setBusy(true);
    setError(null);
    try {
      const wasBuiltin = origins[original.id] === "customized";
      await onReset(original.id);
      if (!wasBuiltin) {
        const next = fixtures.find((f) => f.id !== original.id) ?? null;
        setSelectedId(next?.id ?? null);
        loadProfile(next);
      }
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  };

  const origin = original ? origins[original.id] : undefined;
  const mode = draft?.modes[modeIdx];
  const usedModeNames = new Set(original ? usage(original.id).map((p) => p.modeName) : []);

  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (!next && dirty && !window.confirm("Ungespeicherte Änderungen am Profil verwerfen?")) return;
        onOpenChange(next);
      }}
    >
      <DialogContent className="flex h-[min(88vh,760px)] max-w-5xl flex-col">
        <DialogTitle>Fixture-Bibliothek</DialogTitle>
        <DialogDescription>
          Profile gelten für alle Projekte. Eingebaute Profile kannst du anpassen und jederzeit
          zurücksetzen.
        </DialogDescription>

        <div className="mt-4 flex min-h-0 flex-1 gap-4">
          {/* Profile list */}
          <div className="flex w-60 shrink-0 flex-col gap-2">
            <div className="flex gap-1.5">
              <Button size="sm" variant="default" className="flex-1" disabled={dirty} onClick={() => startNew()}>
                <Plus className="h-3.5 w-3.5" />
                Neu
              </Button>
              <Button
                size="sm"
                variant="secondary"
                disabled={dirty || !original}
                title="Als neues Profil kopieren"
                onClick={() => original && startNew(original)}
              >
                <Copy className="h-3.5 w-3.5" />
              </Button>
            </div>
            <div className="min-h-0 flex-1 space-y-1 overflow-y-auto pr-1">
              {fixtures.map((f) => {
                const o = ORIGIN_LABELS[origins[f.id] ?? "user"];
                const isSel = !isNew && f.id === selectedId;
                const count = usage(f.id).length;
                return (
                  <button
                    key={f.id}
                    type="button"
                    disabled={dirty && !isSel}
                    onClick={() => selectProfile(f.id)}
                    className={`w-full rounded-md border px-2.5 py-1.5 text-left text-xs transition-colors cursor-pointer disabled:cursor-not-allowed disabled:opacity-50 ${
                      isSel
                        ? "border-amber-500/40 bg-amber-500/10 text-zinc-100"
                        : "border-zinc-800/80 bg-zinc-900/40 text-zinc-300 hover:border-zinc-700"
                    }`}
                  >
                    <div className="truncate font-medium">{f.name}</div>
                    <div className="mt-0.5 flex items-center gap-1.5 text-[10px] text-zinc-500">
                      <span className="truncate">{f.manufacturer || "—"}</span>
                      <span className={`ml-auto shrink-0 rounded border px-1 ${o.className}`}>{o.label}</span>
                      {count > 0 && <span className="shrink-0 tabular-nums">{count}×</span>}
                    </div>
                  </button>
                );
              })}
            </div>
            {dirty && (
              <p className="text-[10px] leading-relaxed text-amber-300/80">
                Ungespeicherte Änderungen: erst speichern oder verwerfen.
              </p>
            )}
          </div>

          {/* Editor */}
          {draft ? (
            <div className="flex min-w-0 flex-1 flex-col">
              <div className="flex items-center gap-2 border-b border-zinc-800/70 pb-2">
                <div className="min-w-0">
                  <div className="truncate text-xs font-medium text-zinc-200">
                    {isNew ? "Neues Profil" : draft.name}
                  </div>
                  <div className="truncate font-mono text-[10px] text-zinc-500">
                    {isNew ? "ID wird beim Speichern vergeben" : draft.id}
                    {origin && ` · ${ORIGIN_LABELS[origin].label}`}
                  </div>
                </div>
                <div className="ml-auto flex shrink-0 gap-1.5">
                  {!isNew && origin === "customized" && (
                    <Button size="sm" variant="secondary" disabled={busy || dirty} onClick={handleReset}>
                      <RotateCcw className="h-3.5 w-3.5" />
                      Auf Standard zurücksetzen
                    </Button>
                  )}
                  {!isNew && origin === "user" && (
                    <Button
                      size="sm"
                      variant="danger"
                      disabled={busy || dirty || usage(draft.id).length > 0}
                      title={usage(draft.id).length > 0 ? "Wird im Patch verwendet" : "Profil löschen"}
                      onClick={handleReset}
                    >
                      <Trash2 className="h-3.5 w-3.5" />
                      Löschen
                    </Button>
                  )}
                  <Button
                    size="sm"
                    variant="ghost"
                    disabled={busy || !dirty}
                    onClick={() => {
                      if (isNew) {
                        const back = fixtures.find((f) => f.id === selectedId) ?? fixtures[0] ?? null;
                        setSelectedId(back?.id ?? null);
                        loadProfile(back);
                      } else {
                        loadProfile(original);
                      }
                    }}
                  >
                    <Undo2 className="h-3.5 w-3.5" />
                    Verwerfen
                  </Button>
                  <Button size="sm" variant="default" disabled={busy || !dirty || !!jsonError} onClick={handleSave}>
                    <Save className="h-3.5 w-3.5" />
                    Speichern
                  </Button>
                </div>
              </div>

              {error && (
                <div className="mt-2 rounded border border-red-500/40 bg-red-500/10 px-2.5 py-1.5 text-[11px] text-red-300">
                  {error}
                </div>
              )}

              <Tabs value={tab} onValueChange={setTab} className="mt-2 flex min-h-0 flex-1 flex-col">
                <TabsList className="w-64">
                  <TabsTrigger value="form">Editor</TabsTrigger>
                  <TabsTrigger value="json">JSON</TabsTrigger>
                </TabsList>

                <TabsContent value="form" className="mt-3 min-h-0 flex-1 space-y-4 overflow-y-auto pr-1">
                  {/* General */}
                  <section className="grid grid-cols-4 gap-2">
                    <label className="col-span-2 space-y-1">
                      <span className="text-[10px] text-zinc-500">Name</span>
                      <Input value={draft.name} onChange={(e) => update({ name: e.target.value })} />
                    </label>
                    <label className="space-y-1">
                      <span className="text-[10px] text-zinc-500">Hersteller</span>
                      <Input value={draft.manufacturer} onChange={(e) => update({ manufacturer: e.target.value })} />
                    </label>
                    <label className="space-y-1">
                      <span className="text-[10px] text-zinc-500">Typ</span>
                      <Select value={draft.fixtureType} onValueChange={(v) => update({ fixtureType: v as FixtureType })}>
                        <SelectTrigger>
                          <SelectValue />
                        </SelectTrigger>
                        <SelectContent>
                          {(Object.keys(FIXTURE_TYPE_LABELS) as FixtureType[]).map((t) => (
                            <SelectItem key={t} value={t}>
                              {FIXTURE_TYPE_LABELS[t]}
                            </SelectItem>
                          ))}
                        </SelectContent>
                      </Select>
                    </label>
                    <label className="col-span-4 space-y-1">
                      <span className="text-[10px] text-zinc-500">Notizen</span>
                      <textarea
                        rows={2}
                        value={draft.notes ?? ""}
                        onChange={(e) => update({ notes: e.target.value || undefined })}
                        className="w-full rounded-md border border-zinc-800 bg-zinc-900 px-2 py-1.5 text-xs text-zinc-200 focus:border-zinc-600 focus:outline-none"
                      />
                    </label>
                  </section>

                  {/* Physical */}
                  <section className="space-y-2">
                    <div className="text-[11px] font-medium text-zinc-400">Physik</div>
                    <div className="grid grid-cols-4 gap-2">
                      <NumberField label="Pan-Bereich (°)" value={draft.physical.panRangeDeg} min={0} onChange={(v) => updatePhysical({ panRangeDeg: v })} />
                      <NumberField label="Tilt-Bereich (°)" value={draft.physical.tiltRangeDeg} min={0} onChange={(v) => updatePhysical({ tiltRangeDeg: v })} />
                      <NumberField label="Pan-Speed (°/s)" value={draft.physical.panSpeedDegPerSec} min={0} onChange={(v) => updatePhysical({ panSpeedDegPerSec: v })} />
                      <NumberField label="Tilt-Speed (°/s)" value={draft.physical.tiltSpeedDegPerSec} min={0} onChange={(v) => updatePhysical({ tiltSpeedDegPerSec: v })} />
                      <NumberField label="Beam min (°)" value={draft.physical.beamAngleMinDeg} min={0} onChange={(v) => updatePhysical({ beamAngleMinDeg: v })} />
                      <NumberField label="Beam max (°)" value={draft.physical.beamAngleMaxDeg} min={0} onChange={(v) => updatePhysical({ beamAngleMaxDeg: v })} />
                      <NumberField label="Lumen" value={draft.physical.maxLumens} min={0} onChange={(v) => updatePhysical({ maxLumens: v })} />
                      <NumberField label="Segmente" value={draft.segmentCount} min={1} max={512} onChange={(v) => update({ segmentCount: Math.round(v) })} />
                    </div>
                  </section>

                  {/* Modes */}
                  <section className="space-y-2">
                    <div className="flex items-center gap-1.5">
                      <span className="text-[11px] font-medium text-zinc-400">DMX-Modi</span>
                      <div className="ml-2 flex flex-wrap gap-1">
                        {draft.modes.map((m, i) => (
                          <button
                            key={i}
                            type="button"
                            onClick={() => setModeIdx(i)}
                            className={`rounded border px-2 py-0.5 text-[11px] transition-colors cursor-pointer ${
                              i === modeIdx
                                ? "border-amber-500/50 bg-amber-500/15 text-amber-200"
                                : "border-zinc-800 bg-zinc-900 text-zinc-400 hover:border-zinc-700"
                            }`}
                          >
                            {m.name || "(ohne Name)"}
                          </button>
                        ))}
                      </div>
                      <Button
                        size="xs"
                        variant="ghost"
                        className="ml-auto"
                        onClick={() => {
                          const base = mode ?? { name: "Modus", channelCount: 1, channels: [] };
                          setDraft((d) => d && { ...d, modes: [...d.modes, { ...structuredClone(base), name: `${base.name} (Kopie)` }] });
                          setModeOrigNames((n) => [...n, null]);
                          setModeIdx(draft.modes.length);
                        }}
                      >
                        <Plus className="h-3 w-3" />
                        Modus
                      </Button>
                    </div>

                    {mode && (
                      <div className="space-y-2 rounded-md border border-zinc-800/80 bg-zinc-900/30 p-2.5">
                        <div className="grid grid-cols-4 items-end gap-2">
                          <label className="col-span-2 space-y-1">
                            <span className="text-[10px] text-zinc-500">Modusname</span>
                            <Input value={mode.name} onChange={(e) => updateMode(modeIdx, (m) => ({ ...m, name: e.target.value }))} />
                          </label>
                          <NumberField
                            label="Kanalanzahl"
                            value={mode.channelCount}
                            min={1}
                            max={512}
                            onChange={(v) => updateMode(modeIdx, (m) => ({ ...m, channelCount: Math.round(v) }))}
                          />
                          <Button
                            size="sm"
                            variant="danger"
                            disabled={
                              draft.modes.length <= 1 ||
                              (modeOrigNames[modeIdx] !== null && usedModeNames.has(modeOrigNames[modeIdx] ?? ""))
                            }
                            title={
                              usedModeNames.has(modeOrigNames[modeIdx] ?? "")
                                ? "Modus wird im Patch verwendet"
                                : "Modus löschen"
                            }
                            onClick={() => {
                              setDraft((d) => d && { ...d, modes: d.modes.filter((_, i) => i !== modeIdx) });
                              setModeOrigNames((n) => n.filter((_, i) => i !== modeIdx));
                              setModeIdx(0);
                            }}
                          >
                            <Trash2 className="h-3.5 w-3.5" />
                            Modus löschen
                          </Button>
                        </div>

                        <div className="space-y-1">
                          <div className="grid grid-cols-[1.4fr_1.4fr_0.5fr_0.5fr_0.5fr_auto_auto] gap-1.5 px-0.5 text-[10px] text-zinc-500">
                            <span>Kanalname</span>
                            <span>Funktion</span>
                            <span title="DMX-Kanal innerhalb des Modus (1 = Startadresse)">Kanal</span>
                            <span title="Zweiter Kanal für 16-Bit-Auflösung (leer = 8 Bit)">Fine</span>
                            <span title="Wert im Ruhezustand / bei festen Kanälen">Default</span>
                            <span title="DMX 0 = Maximum, 255 = Minimum">Inv.</span>
                            <span />
                          </div>
                          {mode.channels.map((ch, i) => (
                              <ChannelRow
                                key={i}
                                channel={ch}
                                segmentCount={draft.segmentCount}
                                onChange={(fn) => updateChannel(i, fn)}
                                onRemove={() =>
                                  updateMode(modeIdx, (m) => ({ ...m, channels: m.channels.filter((_, j) => j !== i) }))
                                }
                              />
                          ))}
                          <Button
                            size="xs"
                            variant="ghost"
                            onClick={() =>
                              updateMode(modeIdx, (m) => {
                                const offset = firstFreeSlot(m);
                                return {
                                  ...m,
                                  channelCount: Math.max(m.channelCount, offset + 1),
                                  channels: [
                                    ...m.channels,
                                    { name: `Kanal ${offset + 1}`, role: "generic", offset, segment: 0, defaultValue: 0 },
                                  ],
                                };
                              })
                            }
                          >
                            <Plus className="h-3 w-3" />
                            Kanal
                          </Button>
                        </div>
                      </div>
                    )}
                  </section>
                </TabsContent>

                <TabsContent value="json" className="mt-3 flex min-h-0 flex-1 flex-col gap-2">
                  <textarea
                    spellCheck={false}
                    value={jsonText}
                    onChange={(e) => {
                      setJsonText(e.target.value);
                      try {
                        const parsed = JSON.parse(e.target.value) as FixtureProfile;
                        if (!isNew && parsed.id !== draft.id) {
                          setJsonError("Die ID eines bestehenden Profils kann nicht geändert werden.");
                          return;
                        }
                        setDraft(parsed);
                        setJsonError(null);
                      } catch (err) {
                        setJsonError(String(err));
                      }
                    }}
                    className="min-h-0 flex-1 resize-none rounded-md border border-zinc-800 bg-zinc-900 p-2.5 font-mono text-[11px] text-zinc-200 focus:border-zinc-600 focus:outline-none"
                  />
                  {jsonError ? (
                    <div className="rounded border border-red-500/40 bg-red-500/10 px-2.5 py-1.5 text-[11px] text-red-300">
                      {jsonError}
                    </div>
                  ) : (
                    <p className="text-[10px] text-zinc-500">
                      Dasselbe Format wie die Profile in <code className="text-zinc-400">src-tauri/fixtures/</code>.
                      Gut zum Kopieren, Teilen und für Felder, die der Editor nicht zeigt.
                    </p>
                  )}
                </TabsContent>
              </Tabs>
            </div>
          ) : (
            <div className="flex flex-1 items-center justify-center text-xs text-zinc-500">Kein Profil ausgewählt</div>
          )}
        </div>
      </DialogContent>
    </Dialog>
  );
}

interface ChannelRowProps {
  channel: ChannelSpec;
  segmentCount: number;
  onChange: (fn: (c: ChannelSpec) => ChannelSpec) => void;
  onRemove: () => void;
}

function ChannelRow({ channel: ch, segmentCount, onChange, onRemove }: ChannelRowProps) {
  return (
    <div className="space-y-1.5 rounded border border-zinc-800/60 bg-zinc-950/40 p-1.5">
      <div className="grid grid-cols-[1.4fr_1.4fr_0.5fr_0.5fr_0.5fr_auto_auto] items-center gap-1.5">
        <Input value={ch.name} onChange={(e) => onChange((c) => ({ ...c, name: e.target.value }))} />
        <Select value={ch.role} onValueChange={(v) => onChange((c) => withRole(c, v as ChannelRole))}>
          <SelectTrigger>
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            {(Object.keys(ROLE_LABELS) as ChannelRole[]).map((r) => (
              <SelectItem key={r} value={r}>
                {ROLE_LABELS[r]}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
        <Input
          type="number"
          min={1}
          max={512}
          value={ch.offset + 1}
          onChange={(e) => onChange((c) => ({ ...c, offset: Math.max(1, Number(e.target.value) || 1) - 1 }))}
        />
        <Input
          type="number"
          min={1}
          max={512}
          placeholder="–"
          value={ch.fineOffset === undefined ? "" : ch.fineOffset + 1}
          onChange={(e) =>
            onChange((c) => {
              const next = { ...c };
              if (e.target.value === "") delete next.fineOffset;
              else next.fineOffset = Math.max(1, Number(e.target.value) || 1) - 1;
              return next;
            })
          }
        />
        <Input
          type="number"
          min={0}
          max={255}
          value={ch.defaultValue}
          onChange={(e) => onChange((c) => ({ ...c, defaultValue: clampByte(Number(e.target.value) || 0) }))}
        />
        <Switch
          checked={!!ch.inverted}
          onCheckedChange={(inverted) =>
            onChange((c) => {
              const next = { ...c };
              if (inverted) next.inverted = true;
              else delete next.inverted;
              return next;
            })
          }
        />
        <button
          type="button"
          onClick={onRemove}
          title="Kanal entfernen"
          className="rounded p-1 text-zinc-500 hover:bg-zinc-800 hover:text-red-400 cursor-pointer"
        >
          <Trash2 className="h-3 w-3" />
        </button>
      </div>

      <label className="flex items-center gap-1.5 text-[10px] text-zinc-500">
        Fester DMX-Wert
        <Input
          type="number"
          min={0}
          max={255}
          placeholder="aus"
          className="w-16"
          value={ch.fixedValue ?? ""}
          onChange={(e) =>
            onChange((c) => {
              const next = { ...c };
              if (e.target.value === "") delete next.fixedValue;
              else next.fixedValue = clampByte(Number(e.target.value) || 0);
              return next;
            })
          }
        />
        <span className="text-zinc-600">wird immer gesendet, egal was die Show macht</span>
      </label>

      {segmentCount > 1 && (
        <div className="grid grid-cols-6 gap-1.5">
          <NumberField
            label="Segment"
            value={ch.segment}
            min={0}
            max={segmentCount - 1}
            onChange={(v) => onChange((c) => ({ ...c, segment: Math.round(v) }))}
          />
        </div>
      )}

      {ch.role === "colorWheel" && (
        <ColorWheelEditor
          slots={ch.colorWheelSlots ?? []}
          onChange={(colorWheelSlots) => onChange((c) => ({ ...c, colorWheelSlots }))}
        />
      )}
      {ch.role === "shutterStrobe" && ch.shutterRange && (
        <ShutterEditor value={ch.shutterRange} onChange={(shutterRange) => onChange((c) => ({ ...c, shutterRange }))} />
      )}
      {ch.role === "dimmerStrobeCombo" && ch.dimmerStrobe && (
        <DimmerStrobeEditor value={ch.dimmerStrobe} onChange={(dimmerStrobe) => onChange((c) => ({ ...c, dimmerStrobe }))} />
      )}
    </div>
  );
}

function ColorWheelEditor({ slots, onChange }: { slots: ColorWheelSlot[]; onChange: (slots: ColorWheelSlot[]) => void }) {
  const set = (idx: number, partial: Partial<ColorWheelSlot>) =>
    onChange(slots.map((s, i) => (i === idx ? { ...s, ...partial } : s)));
  return (
    <div className="space-y-1 pl-2">
      <div className="text-[10px] text-zinc-500">Farbrad-Slots (DMX von–bis)</div>
      {slots.map((slot, i) => (
        <div key={i} className="grid grid-cols-[auto_1.5fr_0.6fr_0.6fr_auto] items-center gap-1.5">
          <input
            type="color"
            value={rgbToHex(slot.rgb)}
            onChange={(e) => set(i, { rgb: hexToRgb(e.target.value) })}
            className="h-7 w-8 cursor-pointer rounded border border-zinc-800 bg-zinc-900 p-0.5"
          />
          <Input value={slot.name} onChange={(e) => set(i, { name: e.target.value })} />
          <Input type="number" min={0} max={255} value={slot.dmxStart} onChange={(e) => set(i, { dmxStart: clampByte(Number(e.target.value) || 0) })} />
          <Input type="number" min={0} max={255} value={slot.dmxEnd} onChange={(e) => set(i, { dmxEnd: clampByte(Number(e.target.value) || 0) })} />
          <button
            type="button"
            onClick={() => onChange(slots.filter((_, j) => j !== i))}
            className="rounded p-1 text-zinc-500 hover:bg-zinc-800 hover:text-red-400 cursor-pointer"
          >
            <Trash2 className="h-3 w-3" />
          </button>
        </div>
      ))}
      <Button
        size="xs"
        variant="ghost"
        onClick={() => {
          const start = Math.min(255, (slots[slots.length - 1]?.dmxEnd ?? -1) + 1);
          onChange([...slots, { name: "Farbe", dmxStart: start, dmxEnd: Math.min(255, start + 9), rgb: [255, 255, 255] }]);
        }}
      >
        <Plus className="h-3 w-3" />
        Slot
      </Button>
    </div>
  );
}

function ShutterEditor({ value, onChange }: { value: ShutterRange; onChange: (v: ShutterRange) => void }) {
  const set = (partial: Partial<ShutterRange>) => onChange({ ...value, ...partial });
  return (
    <div className="space-y-1.5 pl-2">
      <div className="flex items-center gap-2 text-[10px] text-zinc-500">
        Shutter-Bereiche
        <span className="ml-auto">Hat „geschlossen“-Wert</span>
        <Switch checked={value.hasClosedState ?? true} onCheckedChange={(hasClosedState) => set({ hasClosedState })} />
      </div>
      <div className="grid grid-cols-6 gap-1.5">
        <NumberField label="Zu" value={value.closedValue} min={0} max={255} onChange={(v) => set({ closedValue: clampByte(v) })} />
        <NumberField label="Offen" value={value.openValue} min={0} max={255} onChange={(v) => set({ openValue: clampByte(v) })} />
        <NumberField label="Strobe von" value={value.strobeStart} min={0} max={255} onChange={(v) => set({ strobeStart: clampByte(v) })} />
        <NumberField label="Strobe bis" value={value.strobeEnd} min={0} max={255} onChange={(v) => set({ strobeEnd: clampByte(v) })} />
        <NumberField label="Min Hz" value={value.strobeMinHz} min={0} step={0.5} onChange={(v) => set({ strobeMinHz: v })} />
        <NumberField label="Max Hz" value={value.strobeMaxHz} min={0} step={0.5} onChange={(v) => set({ strobeMaxHz: v })} />
      </div>
    </div>
  );
}

function DimmerStrobeEditor({ value, onChange }: { value: DimmerStrobeSpec; onChange: (v: DimmerStrobeSpec) => void }) {
  const set = (partial: Partial<DimmerStrobeSpec>) => onChange({ ...value, ...partial });
  return (
    <div className="space-y-1.5 pl-2">
      <div className="flex items-center gap-2 text-[10px] text-zinc-500">
        Dimmer/Strobe-Bereiche
        <span className="ml-auto">Dimmer invertiert</span>
        <Switch checked={value.dimmerInverted} onCheckedChange={(dimmerInverted) => set({ dimmerInverted })} />
      </div>
      <div className="grid grid-cols-5 gap-1.5">
        <NumberField label="Zu bis" value={value.closedEnd} min={0} max={255} onChange={(v) => set({ closedEnd: clampByte(v) })} />
        <NumberField label="Dimmer von" value={value.dimmerStart} min={0} max={255} onChange={(v) => set({ dimmerStart: clampByte(v) })} />
        <NumberField label="Dimmer bis" value={value.dimmerEnd} min={0} max={255} onChange={(v) => set({ dimmerEnd: clampByte(v) })} />
        <NumberField label="Strobe von" value={value.strobeStart} min={0} max={255} onChange={(v) => set({ strobeStart: clampByte(v) })} />
        <NumberField label="Strobe bis" value={value.strobeEnd} min={0} max={255} onChange={(v) => set({ strobeEnd: clampByte(v) })} />
        <NumberField label="Offen ab" value={value.openStart} min={0} max={255} onChange={(v) => set({ openStart: clampByte(v) })} />
        <NumberField label="Min Hz" value={value.strobeMinHz} min={0} step={0.5} onChange={(v) => set({ strobeMinHz: v })} />
        <NumberField label="Max Hz" value={value.strobeMaxHz} min={0} step={0.5} onChange={(v) => set({ strobeMaxHz: v })} />
      </div>
    </div>
  );
}
