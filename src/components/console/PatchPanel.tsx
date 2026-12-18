import { useEffect, useState } from "react";
import { AlertTriangle, FileUp, Library, Pencil, Plus, Trash2 } from "lucide-react";
import type {
  FixtureOrigin,
  FixtureProfile,
  FixtureType,
  PatchConflict,
  PatchEntry,
} from "../../types/beamline";
import { findMode } from "../../lib/dmxDecoder";
import { Button } from "../ui/button";
import { Dialog, DialogContent, DialogDescription, DialogTitle, DialogTrigger } from "../ui/dialog";
import { Input } from "../ui/input";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "../ui/select";
import { Switch } from "../ui/switch";
import { FixtureLibraryDialog } from "./FixtureLibraryDialog";

/** Default groups for newly patched fixtures, so effects and palettes pick them up. */
const GROUPS_BY_TYPE: Record<FixtureType, string[]> = {
  movingHead: ["moving-heads"],
  staticLight: ["pars"],
  lightBar: ["pars"],
  beamEffect: ["beam-effect"],
  laser: ["laser"],
};

const ORIGIN_HINT: Record<FixtureOrigin, string> = {
  builtin: "Eingebautes Profil",
  customized: "Eingebautes Profil, angepasst",
  user: "Eigenes Profil",
};

interface PatchPanelProps {
  fixtures: FixtureProfile[];
  fixtureOrigins: Record<string, FixtureOrigin>;
  patch: PatchEntry[];
  conflicts: PatchConflict[];
  selectedPatchId: string | null;
  onSelectPatch: (id: string) => void;
  onUpsertPatch: (entry: PatchEntry) => void;
  onRemovePatch: (patchId: string) => void;
  onUpsertFixture: (profile: FixtureProfile) => Promise<void>;
  onResetFixture: (fixtureId: string) => Promise<void>;
  onImportOfl: (oflJson: string, manufacturer?: string) => Promise<void>;
}

export function PatchPanel({
  fixtures,
  fixtureOrigins,
  patch,
  conflicts,
  selectedPatchId,
  onSelectPatch,
  onUpsertPatch,
  onRemovePatch,
  onUpsertFixture,
  onResetFixture,
  onImportOfl,
}: PatchPanelProps) {
  const [libraryOpen, setLibraryOpen] = useState(false);
  const [libraryFixtureId, setLibraryFixtureId] = useState<string | null>(null);
  const [oflOpen, setOflOpen] = useState(false);
  const [oflJson, setOflJson] = useState("");
  const [oflManufacturer, setOflManufacturer] = useState("");
  const [oflError, setOflError] = useState<string | null>(null);

  const selected = patch.find((p) => p.id === selectedPatchId) ?? patch[0] ?? null;
  const selectedProfile = selected
    ? fixtures.find((f) => f.id === selected.fixtureId)
    : undefined;

  const handleAddFixture = () => {
    const profile = fixtures[0];
    if (!profile) return;
    const mode = profile.modes[0];
    if (!mode) return;

    // Pick next free DMX address in universe 1
    let nextAddr = 1;
    for (const entry of patch) {
      if (entry.universe !== 1) continue;
      const p = fixtures.find((f) => f.id === entry.fixtureId);
      const m = p ? findMode(p, entry.modeName) : undefined;
      const end = entry.address + (m?.channelCount ?? 1);
      if (end > nextAddr) nextAddr = end;
    }

    const index = patch.length + 1;
    const sameProfile = patch.filter((p) => p.fixtureId === profile.id).length + 1;
    const offsetX = ((index % 2 === 0 ? 1 : -1) * Math.ceil(index / 2)) * 1.4;
    const newEntry: PatchEntry = {
      id: `fx-${Date.now()}`,
      name: `${profile.name} ${sameProfile}`,
      fixtureId: profile.id,
      modeName: mode.name,
      universe: 1,
      address: Math.min(nextAddr, 512),
      position: [Math.max(-3.6, Math.min(3.6, offsetX)), 4.2, -1.8],
      rotation: [180, 0, 0],
      panInvert: false,
      tiltInvert: false,
      panOffsetDeg: 0,
      tiltOffsetDeg: 0,
      groups: [...GROUPS_BY_TYPE[profile.fixtureType], "truss"],
    };
    onUpsertPatch(newEntry);
    onSelectPatch(newEntry.id);
  };

  const handleImportSubmit = async () => {
    setOflError(null);
    try {
      await onImportOfl(oflJson, oflManufacturer);
      setOflJson("");
      setOflManufacturer("");
      setOflOpen(false);
    } catch (err) {
      setOflError(String(err));
    }
  };

  const handleFileUpload = (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (!file) return;
    const reader = new FileReader();
    reader.onload = () => {
      if (typeof reader.result === "string") {
        setOflJson(reader.result);
      }
    };
    reader.readAsText(file);
  };

  const updatePatch = (partial: Partial<PatchEntry>) => {
    if (!selected) return;
    onUpsertPatch({ ...selected, ...partial });
  };

  const openLibrary = (fixtureId: string | null) => {
    setLibraryFixtureId(fixtureId);
    setLibraryOpen(true);
  };

  return (
    <div className="space-y-4">
      {/* Actions */}
      <div className="flex items-center gap-1.5">
        <Button size="sm" variant="default" className="flex-1" onClick={handleAddFixture}>
          <Plus className="h-3.5 w-3.5" />
          Fixture patchen
        </Button>

        <Button
          size="sm"
          variant="secondary"
          title="Fixture-Bibliothek: Profile ansehen, anlegen und bearbeiten"
          onClick={() => openLibrary(selectedProfile?.id ?? null)}
        >
          <Library className="h-3.5 w-3.5" />
          Bibliothek
        </Button>

        <FixtureLibraryDialog
          open={libraryOpen}
          onOpenChange={setLibraryOpen}
          fixtures={fixtures}
          origins={fixtureOrigins}
          patch={patch}
          initialFixtureId={libraryFixtureId}
          onSave={onUpsertFixture}
          onReset={onResetFixture}
          onUpsertPatch={onUpsertPatch}
        />

        <Dialog open={oflOpen} onOpenChange={setOflOpen}>
          <DialogTrigger asChild>
            <Button size="sm" variant="secondary">
              <FileUp className="h-3.5 w-3.5" />
              OFL Import
            </Button>
          </DialogTrigger>
          <DialogContent>
            <DialogTitle>Open Fixture Library (OFL) importieren</DialogTitle>
            <DialogDescription>
              Lade eine OFL-JSON-Datei hoch oder füge den JSON-Inhalt ein. Beamline übernimmt
              Kanäle, 16-Bit-Aliases, Farbräder, Shutter und Abstrahlwinkel.
            </DialogDescription>
            <div className="mt-4 space-y-3">
              <div className="flex items-center gap-2">
                <Input
                  placeholder="Hersteller (optional, z. B. Stairville)"
                  value={oflManufacturer}
                  onChange={(e) => setOflManufacturer(e.target.value)}
                />
                <label className="shrink-0">
                  <input
                    type="file"
                    accept=".json,application/json"
                    onChange={handleFileUpload}
                    className="hidden"
                  />
                  <span className="inline-flex h-7 items-center rounded-md border border-zinc-800 bg-zinc-900 px-2.5 text-xs text-zinc-200 hover:bg-zinc-800 cursor-pointer">
                    Datei wählen
                  </span>
                </label>
              </div>
              <textarea
                rows={8}
                placeholder='{"name": "MH-X25 LED", "categories": ["Moving Head"], ...}'
                value={oflJson}
                onChange={(e) => setOflJson(e.target.value)}
                className="w-full rounded-md border border-zinc-800 bg-zinc-900 p-2.5 font-mono text-[11px] text-zinc-200 placeholder:text-zinc-600 focus:border-zinc-600 focus:outline-none"
              />
              {oflError && (
                <div className="rounded border border-red-500/40 bg-red-500/10 px-2.5 py-1.5 text-xs text-red-400">
                  {oflError}
                </div>
              )}
              <div className="flex justify-end gap-2">
                <Button variant="ghost" onClick={() => setOflOpen(false)}>
                  Abbrechen
                </Button>
                <Button variant="default" disabled={!oflJson.trim()} onClick={handleImportSubmit}>
                  Importieren
                </Button>
              </div>
            </div>
          </DialogContent>
        </Dialog>
      </div>

      {/* Conflicts */}
      {conflicts.length > 0 && (
        <div className="space-y-1 rounded-md border border-red-500/40 bg-red-500/10 p-2.5">
          {conflicts.map((c, idx) => (
            <div key={idx} className="flex items-start gap-1.5 text-[11px] text-red-300">
              <AlertTriangle className="mt-0.5 h-3.5 w-3.5 shrink-0" />
              <span>{c.message}</span>
            </div>
          ))}
        </div>
      )}

      {/* Patched Fixtures List */}
      <div className="space-y-1">
        {patch.map((entry) => {
          const prof = fixtures.find((f) => f.id === entry.fixtureId);
          const mode = prof ? findMode(prof, entry.modeName) : undefined;
          const endAddr = entry.address + (mode?.channelCount ?? 1) - 1;
          const isSel = entry.id === selected?.id;

          return (
            <div
              key={entry.id}
              onClick={() => onSelectPatch(entry.id)}
              className={`flex items-center justify-between rounded-md border px-2.5 py-2 text-xs transition-colors cursor-pointer ${
                isSel
                  ? "border-amber-500/40 bg-amber-500/10 text-zinc-100"
                  : "border-zinc-800/80 bg-zinc-900/40 text-zinc-300 hover:border-zinc-700"
              }`}
            >
              <div className="min-w-0">
                <div className="truncate font-medium">{entry.name}</div>
                <div className="truncate text-[10px] text-zinc-500">
                  {prof?.name ?? entry.fixtureId} · {entry.modeName}
                </div>
              </div>
              <div className="flex items-center gap-2 shrink-0">
                <span className="font-mono text-[10px] text-zinc-400 tabular-nums">
                  U{entry.universe} · {entry.address}–{endAddr}
                </span>
                {patch.length > 1 && (
                  <button
                    onClick={(e) => {
                      e.stopPropagation();
                      onRemovePatch(entry.id);
                    }}
                    className="rounded p-1 text-zinc-500 hover:bg-zinc-800 hover:text-red-400 cursor-pointer"
                    title="Entfernen"
                  >
                    <Trash2 className="h-3 w-3" />
                  </button>
                )}
              </div>
            </div>
          );
        })}
      </div>

      {/* Selected Patch Details */}
      {selected && selectedProfile && (
        <div className="space-y-3 rounded-md border border-zinc-800/80 bg-zinc-900/40 p-3">
          <div className="text-[11px] font-medium text-zinc-400">Patch & 3D-Position</div>

          <div className="grid grid-cols-2 gap-2">
            <label className="col-span-2 space-y-1">
              <span className="text-[10px] text-zinc-500">Name</span>
              <Input
                value={selected.name}
                onChange={(e) => updatePatch({ name: e.target.value })}
              />
            </label>

            <label className="col-span-2 space-y-1">
              <span className="text-[10px] text-zinc-500">Profil</span>
              <Select
                value={selected.fixtureId}
                onValueChange={(fid) => {
                  const prof = fixtures.find((f) => f.id === fid);
                  updatePatch({
                    fixtureId: fid,
                    modeName: prof?.modes[0]?.name ?? selected.modeName,
                  });
                }}
              >
                <SelectTrigger>
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  {fixtures.map((f) => (
                    <SelectItem key={f.id} value={f.id}>
                      {f.manufacturer} {f.name}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
            </label>

            <label className="col-span-2 space-y-1">
              <span className="text-[10px] text-zinc-500">DMX-Mode</span>
              <Select
                value={selected.modeName}
                onValueChange={(modeName) => updatePatch({ modeName })}
              >
                <SelectTrigger>
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  {selectedProfile.modes.map((m) => (
                    <SelectItem key={m.name} value={m.name}>
                      {m.name} ({m.channelCount} Ch)
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
            </label>

            {selectedProfile.notes && (
              <div className="col-span-2 rounded border border-zinc-800 bg-zinc-950/70 px-2.5 py-1.5 text-[10px] leading-relaxed text-zinc-400">
                {selectedProfile.notes}
              </div>
            )}

            <label className="space-y-1">
              <span className="text-[10px] text-zinc-500">Universe</span>
              <Input
                type="number"
                min={1}
                max={63999}
                value={selected.universe}
                onChange={(e) =>
                  updatePatch({ universe: Math.max(1, Number(e.target.value) || 1) })
                }
              />
            </label>

            <label className="space-y-1">
              <span className="text-[10px] text-zinc-500">DMX-Adresse</span>
              <Input
                type="number"
                min={1}
                max={512}
                value={selected.address}
                onChange={(e) =>
                  updatePatch({
                    address: Math.min(512, Math.max(1, Number(e.target.value) || 1)),
                  })
                }
              />
            </label>
          </div>

          {/* 3D Position */}
          <div className="space-y-1">
            <span className="text-[10px] text-zinc-500">Position (m: X / Y / Z)</span>
            <div className="grid grid-cols-3 gap-1.5">
              {[0, 1, 2].map((axis) => (
                <Input
                  key={axis}
                  type="number"
                  step={0.1}
                  value={selected.position[axis]}
                  onChange={(e) => {
                    const next: [number, number, number] = [...selected.position];
                    next[axis] = Number(e.target.value) || 0;
                    updatePatch({ position: next });
                  }}
                />
              ))}
            </div>
          </div>

          {/* 3D Rotation */}
          <div className="space-y-1">
            <span className="text-[10px] text-zinc-500">Rotation (°: RX / RY / RZ)</span>
            <div className="grid grid-cols-3 gap-1.5">
              {[0, 1, 2].map((axis) => (
                <Input
                  key={axis}
                  type="number"
                  step={15}
                  value={selected.rotation[axis]}
                  onChange={(e) => {
                    const next: [number, number, number] = [...selected.rotation];
                    next[axis] = Number(e.target.value) || 0;
                    updatePatch({ rotation: next });
                  }}
                />
              ))}
            </div>
          </div>

          {/* Invert */}
          <div className="flex items-center justify-between pt-1">
            <span className="text-[11px] text-zinc-400">Pan invertieren</span>
            <Switch
              checked={selected.panInvert}
              onCheckedChange={(panInvert) => updatePatch({ panInvert })}
            />
          </div>
          <div className="flex items-center justify-between">
            <span className="text-[11px] text-zinc-400">Tilt invertieren</span>
            <Switch
              checked={selected.tiltInvert}
              onCheckedChange={(tiltInvert) => updatePatch({ tiltInvert })}
            />
          </div>

          {/* Pan / Tilt Hardware Offset Calibration */}
          {(selectedProfile.physical.panRangeDeg > 0 ||
            selectedProfile.physical.tiltRangeDeg > 0) && (
            <div className="space-y-2 border-t border-zinc-800/70 pt-2.5">
              <div className="flex items-center justify-between">
                <span className="text-[11px] font-medium text-zinc-400">
                  DMX-Kalibrierung (Offset)
                </span>
                <div className="flex items-center gap-1">
                  {[-90, 0, 90, 180].map((deg) => {
                    const active = Math.abs(selected.panOffsetDeg - deg) < 0.01;
                    return (
                      <button
                        key={deg}
                        type="button"
                        onClick={() => updatePatch({ panOffsetDeg: deg })}
                        title={`Pan-Offset auf ${deg > 0 ? `+${deg}` : deg}° setzen`}
                        className={`rounded border px-1.5 py-0.5 font-mono text-[9px] transition-colors cursor-pointer ${
                          active
                            ? "border-amber-500/60 bg-amber-500/15 text-amber-300"
                            : "border-zinc-800 bg-zinc-950/70 text-zinc-500 hover:border-zinc-700 hover:text-zinc-300"
                        }`}
                      >
                        {deg > 0 ? `+${deg}°` : `${deg}°`}
                      </button>
                    );
                  })}
                </div>
              </div>

              <div className="grid grid-cols-2 gap-2">
                <label className="space-y-1">
                  <span className="text-[10px] text-zinc-500">Pan-Offset (°)</span>
                  <Input
                    type="number"
                    step={5}
                    min={-270}
                    max={270}
                    value={selected.panOffsetDeg}
                    onChange={(e) =>
                      updatePatch({
                        panOffsetDeg: Math.max(
                          -270,
                          Math.min(270, Number(e.target.value) || 0),
                        ),
                      })
                    }
                  />
                </label>
                <label className="space-y-1">
                  <span className="text-[10px] text-zinc-500">Tilt-Offset (°)</span>
                  <Input
                    type="number"
                    step={5}
                    min={-135}
                    max={135}
                    value={selected.tiltOffsetDeg}
                    onChange={(e) =>
                      updatePatch({
                        tiltOffsetDeg: Math.max(
                          -135,
                          Math.min(135, Number(e.target.value) || 0),
                        ),
                      })
                    }
                  />
                </label>
              </div>
              <div className="space-y-1">
                <span className="text-[10px] text-zinc-500">
                  DMX-Grenzen (hart, z. B. Laser über dem Publikum halten)
                </span>
                <div className="grid grid-cols-2 gap-2">
                  {selectedProfile.physical.panRangeDeg > 0 && (
                    <DmxLimitField
                      label="Pan / X"
                      value={selected.panLimitDmx ?? null}
                      onChange={(panLimitDmx) => updatePatch({ panLimitDmx })}
                    />
                  )}
                  {selectedProfile.physical.tiltRangeDeg > 0 && (
                    <DmxLimitField
                      label="Tilt / Y"
                      value={selected.tiltLimitDmx ?? null}
                      onChange={(tiltLimitDmx) => updatePatch({ tiltLimitDmx })}
                    />
                  )}
                </div>
              </div>
              <p className="text-[10px] leading-relaxed text-zinc-500">
                Invert und Offset gleichen nur die echte Lampe ab, die 3D-Ansicht bleibt gleich. So
                einstellen, dass die echte Lampe genau das macht, was die 3D-Ansicht zeigt: falsche
                Richtung → Invert, falscher Ausgangspunkt → Offset (z. B. ±90° / 180°).
              </p>
            </div>
          )}

          {/* Profile */}
          <div className="flex items-center justify-between gap-2 border-t border-zinc-800/70 pt-2.5">
            <div className="min-w-0">
              <div className="truncate text-[11px] font-medium text-zinc-400">
                {selectedProfile.manufacturer} {selectedProfile.name}
              </div>
              <div className="text-[10px] text-zinc-500">
                {ORIGIN_HINT[fixtureOrigins[selectedProfile.id] ?? "user"]} · gilt für alle
                Projekte
              </div>
            </div>
            <Button size="sm" variant="secondary" onClick={() => openLibrary(selectedProfile.id)}>
              <Pencil className="h-3.5 w-3.5" />
              Profil bearbeiten
            </Button>
          </div>
        </div>
      )}
    </div>
  );
}

/**
 * Min/max DMX window of a pan or tilt channel. Both empty = no limit; the
 * value is saved when leaving the field.
 */
function DmxLimitField({
  label,
  value,
  onChange,
}: {
  label: string;
  value: [number, number] | null;
  onChange: (next: [number, number] | null) => void;
}) {
  const [min, setMin] = useState(value ? String(value[0]) : "");
  const [max, setMax] = useState(value ? String(value[1]) : "");
  useEffect(() => {
    setMin(value ? String(value[0]) : "");
    setMax(value ? String(value[1]) : "");
  }, [value?.[0], value?.[1]]);

  const commit = () => {
    if (min.trim() === "" && max.trim() === "") {
      if (value) onChange(null);
      return;
    }
    const lo = Math.round(Number(min.trim() === "" ? 0 : min));
    const hi = Math.round(Number(max.trim() === "" ? 255 : max));
    if (!Number.isFinite(lo) || !Number.isFinite(hi)) {
      setMin(value ? String(value[0]) : "");
      setMax(value ? String(value[1]) : "");
      return;
    }
    const a = Math.max(0, Math.min(255, Math.min(lo, hi)));
    const b = Math.max(0, Math.min(255, Math.max(lo, hi)));
    setMin(String(a));
    setMax(String(b));
    if (!value || value[0] !== a || value[1] !== b) onChange([a, b]);
  };
  const onKeyDown = (e: React.KeyboardEvent<HTMLInputElement>) => {
    if (e.key === "Enter") (e.target as HTMLInputElement).blur();
  };

  return (
    <label className="space-y-1">
      <span className="text-[10px] text-zinc-500">{label}</span>
      <div className="flex items-center gap-1">
        <Input
          inputMode="numeric"
          placeholder="0"
          value={min}
          onChange={(e) => setMin(e.target.value)}
          onBlur={commit}
          onKeyDown={onKeyDown}
        />
        <span className="text-[10px] text-zinc-600">–</span>
        <Input
          inputMode="numeric"
          placeholder="255"
          value={max}
          onChange={(e) => setMax(e.target.value)}
          onBlur={commit}
          onKeyDown={onKeyDown}
        />
      </div>
    </label>
  );
}
