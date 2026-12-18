import { type ReactNode, useCallback, useEffect, useMemo, useRef, useState } from "react";
import * as Dialog from "@radix-ui/react-dialog";
import { listen } from "@tauri-apps/api/event";
import { Braces, Keyboard, Plus, RotateCcw, Trash2, X } from "lucide-react";
import type {
  EffectLayer,
  EngineSnapshot,
  MidiAction,
  MidiActionType,
  MidiConfig,
  MidiMapping,
  MidiMessage,
  MidiStatus,
  MidiTrigger,
  ShowPhase,
} from "../../types/beamline";
import { api } from "../../lib/tauri";
import { collectFixtureGroups, type GroupOption } from "../../lib/groups";
import { Button } from "../ui/button";
import { Input } from "../ui/input";
import { Switch } from "../ui/switch";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "../ui/select";

const ANY_PORT = "__any__";
const NEW_MAPPING = "__new__";

interface ActionInfo {
  label: string;
  /** Knob actions follow the value; button actions react to press/release. */
  knob: boolean;
}

const ACTIONS: Record<MidiActionType, ActionInfo> = {
  effectToggle: { label: "Effekt an/aus", knob: false },
  effectHold: { label: "Effekt solange gedrückt", knob: false },
  showPhase: { label: "Show-Phase an/aus", knob: false },
  stopEffects: { label: "Alle Effekte stopp", knob: false },
  color: { label: "Farbe setzen", knob: false },
  strobeFlash: { label: "Strobe-Flash (halten)", knob: false },
  blinderFlash: { label: "Blinder (halten)", knob: false },
  whiteFlash: { label: "White-Flash (halten)", knob: false },
  tapTempo: { label: "Tap Tempo", knob: false },
  blackout: { label: "Blackout an/aus", knob: false },
  megaBlackout: { label: "MEGA BLACKOUT an/aus", knob: false },
  laserKill: { label: "Laser-Kill an/aus", knob: false },
  freeze: { label: "Freeze an/aus", knob: false },
  grandMaster: { label: "Grand Master", knob: true },
  bpm: { label: "BPM", knob: true },
  effectSpeed: { label: "Effekt-Tempo", knob: true },
  effectSize: { label: "Effekt-Größe", knob: true },
  effectMix: { label: "Effekt-Mix", knob: true },
  groupDimmer: { label: "Dimmer (Gruppen)", knob: true },
  hue: { label: "Farbrad / Hue (Gruppen)", knob: true },
};

const BUTTON_TYPES = (Object.keys(ACTIONS) as MidiActionType[]).filter((t) => !ACTIONS[t].knob);
const KNOB_TYPES = (Object.keys(ACTIONS) as MidiActionType[]).filter((t) => ACTIONS[t].knob);

function actionEffectId(action: MidiAction): string | null {
  return "effectId" in action ? action.effectId : null;
}

function actionGroups(action: MidiAction): string[] {
  return "groups" in action ? action.groups : [];
}

/** A fresh action of `type`, keeping the effect and groups of `prev` where it fits. */
function makeAction(
  type: MidiActionType,
  effects: EffectLayer[],
  shows: ShowPhase[],
  prev?: MidiAction,
): MidiAction {
  const effectId = (prev && actionEffectId(prev)) || effects[0]?.id || "";
  const groups = prev ? actionGroups(prev) : [];
  switch (type) {
    case "effectToggle":
    case "effectHold":
    case "effectMix":
      return { type, effectId };
    case "effectSpeed":
      return { type, effectId, min: 0.03, max: 2 };
    case "effectSize":
      return { type, effectId, min: 0, max: null };
    case "showPhase":
      return { type, phaseId: shows[0]?.id ?? "" };
    case "color":
      return { type, rgb: [1, 1, 1], groups };
    case "groupDimmer":
    case "hue":
      return { type, groups };
    case "bpm":
      return { type, min: 60, max: 180 };
    default:
      return { type } as MidiAction;
  }
}

function newId(): string {
  return typeof crypto !== "undefined" && "randomUUID" in crypto
    ? crypto.randomUUID()
    : `midi-${Date.now()}-${Math.random().toString(16).slice(2)}`;
}

/** Pad / knob names of an MPD218 in its factory preset (bank A–C pads, bank A knobs). */
function mpd218Hint(trigger: MidiTrigger): string | null {
  if (trigger.type === "note" && trigger.number >= 36 && trigger.number <= 83) {
    const idx = trigger.number - 36;
    return `Pad ${"ABC"[Math.floor(idx / 16)]}${(idx % 16) + 1}`;
  }
  if (trigger.type === "cc") {
    const knob = [3, 9, 12, 13, 14, 15].indexOf(trigger.number);
    if (knob >= 0) return `Knob ${knob + 1}`;
  }
  return null;
}

function triggerLabel(trigger: MidiTrigger): string {
  const base = trigger.type === "note" ? `Note ${trigger.number}` : `CC ${trigger.number}`;
  return trigger.channel ? `${base} · Ch ${trigger.channel}` : base;
}

function messageLabel(msg: MidiMessage): string {
  const what = msg.kind === "note" ? `Note ${msg.number}` : `CC ${msg.number}`;
  const value = msg.kind === "note" ? (msg.value > 0 ? `an (${msg.value})` : "aus") : `${msg.value}`;
  return `${what} · Kanal ${msg.channel} · ${value}`;
}

function sameTrigger(a: MidiTrigger, b: MidiTrigger): boolean {
  if (a.type !== b.type || a.number !== b.number) return false;
  return a.channel === null || b.channel === null || a.channel === b.channel;
}

function matchesMessage(trigger: MidiTrigger, msg: MidiMessage): boolean {
  return (
    trigger.type === msg.kind &&
    trigger.number === msg.number &&
    (trigger.channel === null || trigger.channel === msg.channel)
  );
}

function rgbToHex(rgb: [number, number, number]): string {
  return `#${rgb
    .map((v) =>
      Math.round(Math.min(1, Math.max(0, v)) * 255)
        .toString(16)
        .padStart(2, "0"),
    )
    .join("")}`;
}

function hexToRgb(hex: string): [number, number, number] {
  const n = Number.parseInt(hex.slice(1), 16);
  return [((n >> 16) & 255) / 255, ((n >> 8) & 255) / 255, (n & 255) / 255];
}

function errorText(err: unknown): string {
  return typeof err === "string" ? err : err instanceof Error ? err.message : String(err);
}

interface MidiDialogProps {
  snapshot: EngineSnapshot;
}

export function MidiDialog({ snapshot }: MidiDialogProps) {
  const [open, setOpen] = useState(false);
  const [config, setConfig] = useState<MidiConfig | null>(null);
  const [status, setStatus] = useState<MidiStatus | null>(null);
  const [saveError, setSaveError] = useState<string | null>(null);
  const [learning, setLearning] = useState<string | null>(null);
  const [lastMsg, setLastMsg] = useState<{ msg: MidiMessage; at: number } | null>(null);
  const [showJson, setShowJson] = useState(false);
  const [jsonText, setJsonText] = useState("");
  const [jsonError, setJsonError] = useState<string | null>(null);

  const effects = snapshot.project.effects;
  const shows = snapshot.project.shows;
  const groups = useMemo(() => collectFixtureGroups(snapshot.project.patch), [snapshot.project.patch]);

  const snapshotEffectsRef = useRef(effects);
  snapshotEffectsRef.current = effects;
  const snapshotShowsRef = useRef(shows);
  snapshotShowsRef.current = shows;
  const configRef = useRef(config);
  configRef.current = config;
  const learningRef = useRef(learning);
  learningRef.current = learning;
  // Saves run one after another so a slow write never overtakes a newer one.
  const saveChain = useRef<Promise<unknown>>(Promise.resolve());

  const refreshState = useCallback(async (withConfig: boolean) => {
    try {
      const state = await api.getMidiState();
      setStatus(state.status);
      if (withConfig) setConfig(state.config);
    } catch (err) {
      console.error(err);
    }
  }, []);

  useEffect(() => {
    void refreshState(true);
  }, [refreshState]);

  const persist = useCallback((next: MidiConfig) => {
    setConfig(next);
    saveChain.current = saveChain.current
      .then(() => api.setMidiConfig(next))
      .then((state) => {
        setStatus(state.status);
        setSaveError(null);
      })
      .catch((err) => setSaveError(errorText(err)));
  }, []);

  const updateMapping = useCallback(
    (id: string, change: (m: MidiMapping) => MidiMapping) => {
      const current = configRef.current;
      if (!current) return;
      persist({
        ...current,
        mappings: current.mappings.map((m) => (m.id === id ? change(m) : m)),
      });
    },
    [persist],
  );

  // Status (connect / disconnect) is pushed by the backend; the dot in the
  // header follows it even while the dialog is closed.
  useEffect(() => {
    let disposed = false;
    const unlisteners: Array<() => void> = [];
    const add = (p: Promise<() => void>) =>
      p.then((un) => (disposed ? un() : unlisteners.push(un))).catch(console.error);

    add(listen("midi-status-changed", () => void refreshState(false)));
    add(
      listen<MidiMessage>("midi-event", (event) => {
        const msg = event.payload;
        setLastMsg({ msg, at: Date.now() });
        const target = learningRef.current;
        const current = configRef.current;
        if (!target || !current) return;
        // Learn on a press or a knob turn, never on a note-off.
        if (msg.kind === "note" && msg.value === 0) return;
        const trigger: MidiTrigger = { type: msg.kind, channel: msg.channel, number: msg.number };
        setLearning(null);
        if (target === NEW_MAPPING) {
          const hint = mpd218Hint(trigger);
          const mapping: MidiMapping = {
            id: newId(),
            name: hint ?? (msg.kind === "note" ? `Note ${msg.number}` : `CC ${msg.number}`),
            trigger,
            action: makeAction(
              msg.kind === "note" ? "effectToggle" : "effectSpeed",
              snapshotEffectsRef.current,
              snapshotShowsRef.current,
            ),
          };
          persist({ ...current, mappings: [...current.mappings, mapping] });
        } else {
          persist({
            ...current,
            mappings: current.mappings.map((m) => (m.id === target ? { ...m, trigger } : m)),
          });
        }
      }),
    );
    return () => {
      disposed = true;
      for (const un of unlisteners) un();
    };
  }, [persist, refreshState]);

  // Clear the row highlight shortly after the last message.
  useEffect(() => {
    if (!lastMsg || lastMsg.at === 0) return;
    const timer = window.setTimeout(() => setLastMsg((m) => (m === lastMsg ? { ...m, at: 0 } : m)), 350);
    return () => window.clearTimeout(timer);
  }, [lastMsg]);

  useEffect(() => {
    if (!open) setLearning(null);
    else void refreshState(true);
  }, [open, refreshState]);

  const connected = status?.connectedPort ?? null;
  const enabled = config?.enabled ?? false;
  const dotClass = !enabled
    ? "bg-zinc-600"
    : connected
      ? "bg-emerald-400"
      : "bg-amber-400 animate-pulse";

  const duplicates = useMemo(() => {
    const ids = new Set<string>();
    const list = config?.mappings ?? [];
    list.forEach((a, i) => {
      list.slice(i + 1).forEach((b) => {
        if (sameTrigger(a.trigger, b.trigger)) {
          ids.add(a.id);
          ids.add(b.id);
        }
      });
    });
    return ids;
  }, [config]);

  const portOptions = useMemo(() => {
    const ports = status?.availablePorts ?? [];
    const wanted = config?.port ?? "";
    return wanted && !ports.includes(wanted) ? [wanted, ...ports] : ports;
  }, [status, config?.port]);

  const loadPreset = async () => {
    if (!config) return;
    if (!window.confirm("Alle Zuordnungen durch den MPD218-Vorschlag ersetzen?")) return;
    try {
      await saveChain.current;
      const state = await api.resetMidiPreset();
      setConfig(state.config);
      setStatus(state.status);
    } catch (err) {
      setSaveError(errorText(err));
    }
  };

  const openJson = () => {
    setJsonText(JSON.stringify(config, null, 2));
    setJsonError(null);
    setShowJson(true);
  };

  const applyJson = async () => {
    let parsed: MidiConfig;
    try {
      parsed = JSON.parse(jsonText) as MidiConfig;
    } catch (err) {
      setJsonError(`Kein gültiges JSON: ${errorText(err)}`);
      return;
    }
    try {
      await saveChain.current;
      const state = await api.setMidiConfig(parsed);
      setConfig(state.config);
      setStatus(state.status);
      setJsonError(null);
      setShowJson(false);
    } catch (err) {
      setJsonError(errorText(err));
    }
  };

  const highlightMsg = lastMsg && lastMsg.at > 0 ? lastMsg.msg : null;

  return (
    <Dialog.Root open={open} onOpenChange={setOpen}>
      <Dialog.Trigger asChild>
        <Button
          size="xs"
          variant="ghost"
          title={
            !enabled
              ? "MIDI aus"
              : connected
                ? `MIDI verbunden: ${connected}`
                : "MIDI: kein Controller verbunden"
          }
        >
          <span className={`h-1.5 w-1.5 rounded-full ${dotClass}`} />
          <Keyboard className="h-3 w-3" />
          <span className="hidden md:inline">MIDI</span>
        </Button>
      </Dialog.Trigger>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-50 bg-black/70 backdrop-blur-[2px]" />
        <Dialog.Content className="fixed left-1/2 top-1/2 z-50 flex max-h-[88vh] w-[min(96vw,860px)] -translate-x-1/2 -translate-y-1/2 flex-col overflow-hidden rounded-xl border border-zinc-800 bg-zinc-950 text-zinc-200 shadow-2xl">
          {/* Header */}
          <div className="flex items-center justify-between border-b border-zinc-800/80 px-4 py-3">
            <div>
              <Dialog.Title className="text-sm font-semibold text-zinc-100">
                MIDI-Controller
              </Dialog.Title>
              <Dialog.Description className="text-[11px] text-zinc-500">
                Pads und Drehregler zuordnen: „Lernen“ klicken, dann Pad drücken oder Regler
                drehen. Alles wird sofort in midi.json gespeichert.
              </Dialog.Description>
            </div>
            <Dialog.Close asChild>
              <Button size="icon" variant="ghost" aria-label="Schließen">
                <X className="h-3.5 w-3.5" />
              </Button>
            </Dialog.Close>
          </div>

          {!config ? (
            <div className="p-6 text-xs text-zinc-500">Lade MIDI-Einstellungen…</div>
          ) : (
            <>
              {/* Connection */}
              <div className="flex flex-wrap items-center gap-3 border-b border-zinc-800/80 px-4 py-2.5">
                <label className="flex items-center gap-2 text-xs text-zinc-300">
                  <Switch
                    checked={config.enabled}
                    onCheckedChange={(v) => persist({ ...config, enabled: v })}
                  />
                  MIDI aktiv
                </label>
                <div className="w-64">
                  <Select
                    value={config.port || ANY_PORT}
                    onValueChange={(v) => persist({ ...config, port: v === ANY_PORT ? "" : v })}
                  >
                    <SelectTrigger>
                      <SelectValue />
                    </SelectTrigger>
                    <SelectContent>
                      <SelectItem value={ANY_PORT}>Erster gefundener Eingang</SelectItem>
                      {portOptions.map((p) => (
                        <SelectItem key={p} value={p}>
                          {status?.availablePorts.includes(p) ? p : `${p} (nicht gefunden)`}
                        </SelectItem>
                      ))}
                    </SelectContent>
                  </Select>
                </div>
                <span className="flex items-center gap-1.5 text-[11px]">
                  <span className={`h-1.5 w-1.5 rounded-full ${dotClass}`} />
                  {!config.enabled ? (
                    <span className="text-zinc-500">aus</span>
                  ) : connected ? (
                    <span className="text-emerald-300">verbunden: {connected}</span>
                  ) : (
                    <span className="text-amber-300">
                      {status?.availablePorts.length
                        ? "Eingang nicht gefunden"
                        : "kein MIDI-Gerät angeschlossen"}
                    </span>
                  )}
                </span>
                <span className="ml-auto font-mono text-[11px] text-zinc-400">
                  {lastMsg ? messageLabel(lastMsg.msg) : "noch keine MIDI-Daten"}
                </span>
              </div>
              {(status?.error || saveError) && (
                <div className="border-b border-red-900/60 bg-red-950/40 px-4 py-1.5 text-[11px] text-red-300">
                  {saveError ?? status?.error}
                </div>
              )}

              {/* Toolbar */}
              <div className="flex flex-wrap items-center gap-2 px-4 py-2">
                <Button
                  size="xs"
                  variant={learning === NEW_MAPPING ? "active" : "secondary"}
                  onClick={() => setLearning(learning === NEW_MAPPING ? null : NEW_MAPPING)}
                >
                  <Plus className="h-3 w-3" />
                  {learning === NEW_MAPPING ? "Jetzt Pad/Regler bewegen…" : "Neue Zuordnung (lernen)"}
                </Button>
                <Button size="xs" variant="ghost" onClick={loadPreset}>
                  <RotateCcw className="h-3 w-3" />
                  MPD218-Vorschlag laden
                </Button>
                <Button size="xs" variant={showJson ? "active" : "ghost"} onClick={() => (showJson ? setShowJson(false) : openJson())}>
                  <Braces className="h-3 w-3" />
                  JSON
                </Button>
                <span className="ml-auto text-[10px] text-zinc-500">
                  {config.mappings.length} Zuordnungen
                </span>
              </div>

              <div className="min-h-0 flex-1 overflow-y-auto px-4 pb-4">
                {showJson ? (
                  <div className="flex flex-col gap-2">
                    <textarea
                      value={jsonText}
                      onChange={(e) => setJsonText(e.target.value)}
                      spellCheck={false}
                      className="h-[52vh] w-full resize-none rounded-md border border-zinc-800 bg-zinc-900 p-2 font-mono text-[11px] text-zinc-200 focus:border-zinc-600 focus:outline-none"
                    />
                    {jsonError && <div className="text-[11px] text-red-300">{jsonError}</div>}
                    <div className="flex gap-2">
                      <Button size="xs" variant="active" onClick={applyJson}>
                        Übernehmen & speichern
                      </Button>
                      <Button size="xs" variant="ghost" onClick={() => setShowJson(false)}>
                        Abbrechen
                      </Button>
                    </div>
                  </div>
                ) : config.mappings.length === 0 ? (
                  <div className="py-8 text-center text-xs text-zinc-500">
                    Noch keine Zuordnungen. „Neue Zuordnung (lernen)“ oder den MPD218-Vorschlag
                    laden.
                  </div>
                ) : (
                  <div className="flex flex-col gap-1.5">
                    {config.mappings.map((mapping) => (
                      <MappingRow
                        key={mapping.id}
                        mapping={mapping}
                        effects={effects}
                        shows={shows}
                        groups={groups}
                        learning={learning === mapping.id}
                        duplicate={duplicates.has(mapping.id)}
                        active={!!highlightMsg && matchesMessage(mapping.trigger, highlightMsg)}
                        onLearn={() => setLearning(learning === mapping.id ? null : mapping.id)}
                        onChange={(change) => updateMapping(mapping.id, change)}
                        onDelete={() =>
                          persist({
                            ...config,
                            mappings: config.mappings.filter((m) => m.id !== mapping.id),
                          })
                        }
                      />
                    ))}
                  </div>
                )}
              </div>
            </>
          )}
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}

interface MappingRowProps {
  mapping: MidiMapping;
  effects: EffectLayer[];
  shows: ShowPhase[];
  groups: GroupOption[];
  learning: boolean;
  duplicate: boolean;
  active: boolean;
  onLearn: () => void;
  onChange: (change: (m: MidiMapping) => MidiMapping) => void;
  onDelete: () => void;
}

function MappingRow({
  mapping,
  effects,
  shows,
  groups,
  learning,
  duplicate,
  active,
  onLearn,
  onChange,
  onDelete,
}: MappingRowProps) {
  const { action, trigger } = mapping;
  const hint = mpd218Hint(trigger);
  const setAction = (next: MidiAction) => onChange((m) => ({ ...m, action: next }));
  const effectMissing =
    "effectId" in action && !effects.some((fx) => fx.id === action.effectId);
  const phaseMissing = action.type === "showPhase" && !shows.some((s) => s.id === action.phaseId);

  return (
    <div
      className={`rounded-md border px-2.5 py-2 transition-colors ${
        active
          ? "border-amber-500/60 bg-amber-500/10"
          : learning
            ? "border-amber-500/40 bg-zinc-900"
            : "border-zinc-800 bg-zinc-900/50"
      }`}
    >
      <div className="flex flex-wrap items-center gap-2">
        <button
          type="button"
          onClick={onLearn}
          title="Lernen: klicken, dann Pad drücken oder Regler drehen"
          className={`flex h-7 min-w-[132px] items-center justify-between gap-2 rounded-md border px-2 font-mono text-[11px] cursor-pointer ${
            learning
              ? "animate-pulse border-amber-500/70 bg-amber-500/15 text-amber-200"
              : "border-zinc-700 bg-zinc-950 text-zinc-200 hover:border-zinc-500"
          }`}
        >
          <span>{learning ? "drück/dreh…" : triggerLabel(trigger)}</span>
          <span className="text-[10px] text-zinc-500">{learning ? "" : "Lernen"}</span>
        </button>
        {hint && <span className="text-[10px] text-zinc-500">{hint}</span>}
        {duplicate && (
          <span
            className="rounded bg-amber-500/15 px-1.5 py-0.5 text-[10px] text-amber-300"
            title="Ein anderes Element nutzt dieselbe Taste – beide werden ausgelöst."
          >
            doppelt
          </span>
        )}
        <TextField
          value={mapping.name}
          placeholder="Name"
          className="w-44"
          onCommit={(name) => onChange((m) => ({ ...m, name }))}
        />
        <div className="w-52">
          <Select
            value={action.type}
            onValueChange={(v) =>
              setAction(makeAction(v as MidiActionType, effects, shows, action))
            }
          >
            <SelectTrigger>
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              <div className="px-2 py-1 text-[10px] uppercase tracking-wider text-zinc-500">
                Taste / Pad
              </div>
              {BUTTON_TYPES.map((t) => (
                <SelectItem key={t} value={t}>
                  {ACTIONS[t].label}
                </SelectItem>
              ))}
              <div className="px-2 py-1 text-[10px] uppercase tracking-wider text-zinc-500">
                Drehregler
              </div>
              {KNOB_TYPES.map((t) => (
                <SelectItem key={t} value={t}>
                  {ACTIONS[t].label}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        </div>
        {ACTIONS[action.type].knob && trigger.type === "note" && (
          <span className="text-[10px] text-zinc-500" title="Ein Pad setzt den Wert über die Anschlagstärke.">
            Wert = Anschlag
          </span>
        )}
        <Button
          size="icon"
          variant="ghost"
          className="ml-auto"
          onClick={onDelete}
          aria-label="Zuordnung löschen"
          title="Löschen"
        >
          <Trash2 className="h-3.5 w-3.5" />
        </Button>
      </div>

      <ActionParams
        action={action}
        effects={effects}
        shows={shows}
        groups={groups}
        onChange={setAction}
      />
      {(effectMissing || phaseMissing) && (
        <div className="mt-1 text-[10px] text-amber-300">
          {effectMissing ? "Effekt" : "Show-Phase"} gibt es im aktuellen Projekt nicht – bitte
          auswählen.
        </div>
      )}
    </div>
  );
}

interface ActionParamsProps {
  action: MidiAction;
  effects: EffectLayer[];
  shows: ShowPhase[];
  groups: GroupOption[];
  onChange: (next: MidiAction) => void;
}

function ActionParams({ action, effects, shows, groups, onChange }: ActionParamsProps) {
  const parts: ReactNode[] = [];

  if ("effectId" in action) {
    const known = effects.some((fx) => fx.id === action.effectId);
    parts.push(
      <div key="fx" className="w-52">
        <Select
          value={known ? action.effectId : ""}
          onValueChange={(effectId) => onChange({ ...action, effectId })}
        >
          <SelectTrigger>
            <SelectValue placeholder={action.effectId ? `? ${action.effectId}` : "Effekt wählen"} />
          </SelectTrigger>
          <SelectContent>
            {effects.map((fx) => (
              <SelectItem key={fx.id} value={fx.id}>
                {fx.name || fx.id}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
      </div>,
    );
  }

  if (action.type === "showPhase") {
    const known = shows.some((s) => s.id === action.phaseId);
    parts.push(
      <div key="phase" className="w-52">
        <Select
          value={known ? action.phaseId : ""}
          onValueChange={(phaseId) => onChange({ ...action, phaseId })}
        >
          <SelectTrigger>
            <SelectValue placeholder={action.phaseId ? `? ${action.phaseId}` : "Phase wählen"} />
          </SelectTrigger>
          <SelectContent>
            {shows.map((s) => (
              <SelectItem key={s.id} value={s.id}>
                {s.name || s.id}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
      </div>,
    );
  }

  if (action.type === "color") {
    parts.push(
      <label key="color" className="flex items-center gap-1.5 text-[11px] text-zinc-400">
        Farbe
        <input
          type="color"
          value={rgbToHex(action.rgb)}
          onChange={(e) => onChange({ ...action, rgb: hexToRgb(e.target.value) })}
          className="h-7 w-10 cursor-pointer rounded border border-zinc-700 bg-zinc-950 p-0.5"
        />
      </label>,
    );
  }

  if (action.type === "bpm" || action.type === "effectSpeed" || action.type === "effectSize") {
    const unit =
      action.type === "bpm" ? "BPM" : action.type === "effectSpeed" ? "Zyklen/Beat" : "";
    parts.push(
      <div key="range" className="flex items-center gap-1.5 text-[11px] text-zinc-400">
        von
        <NumberField
          value={action.min}
          onCommit={(min) => onChange({ ...action, min: min ?? action.min })}
        />
        bis
        {action.type === "effectSize" ? (
          <NumberField
            value={action.max}
            placeholder="auto"
            allowEmpty
            onCommit={(max) => onChange({ ...action, max })}
          />
        ) : (
          <NumberField
            value={action.max}
            onCommit={(max) => onChange({ ...action, max: max ?? action.max })}
          />
        )}
        {unit && <span className="text-zinc-500">{unit}</span>}
        {action.type === "effectSize" && (
          <span className="text-zinc-500" title="Grad bei Bewegung, 0–1 bei Dimmer/Farbe, Hz bei Strobe">
            (leer = passend zum Effekt)
          </span>
        )}
      </div>,
    );
  }

  if ("groups" in action) {
    parts.push(
      <GroupChips
        key="groups"
        groups={groups}
        selected={action.groups}
        onChange={(next) => onChange({ ...action, groups: next })}
      />,
    );
  }

  if (parts.length === 0) return null;
  return <div className="mt-2 flex flex-wrap items-center gap-2 pl-0.5">{parts}</div>;
}

function GroupChips({
  groups,
  selected,
  onChange,
}: {
  groups: GroupOption[];
  selected: string[];
  onChange: (next: string[]) => void;
}) {
  const chip = (activeChip: boolean) =>
    `rounded px-1.5 py-0.5 text-[10px] border cursor-pointer ${
      activeChip
        ? "border-amber-500/50 bg-amber-500/15 text-amber-200"
        : "border-zinc-800 bg-zinc-950 text-zinc-400 hover:text-zinc-200"
    }`;
  const unknown = selected.filter((g) => !groups.some((o) => o.id === g));
  return (
    <div className="flex flex-wrap items-center gap-1">
      <button type="button" className={chip(selected.length === 0)} onClick={() => onChange([])}>
        Alle
      </button>
      {groups.map((g) => {
        const on = selected.includes(g.id);
        return (
          <button
            key={g.id}
            type="button"
            className={chip(on)}
            onClick={() =>
              onChange(on ? selected.filter((s) => s !== g.id) : [...selected, g.id])
            }
          >
            {g.label}
          </button>
        );
      })}
      {unknown.map((g) => (
        <button
          key={g}
          type="button"
          className={chip(true)}
          title="Gruppe gibt es im aktuellen Patch nicht"
          onClick={() => onChange(selected.filter((s) => s !== g))}
        >
          ? {g}
        </button>
      ))}
    </div>
  );
}

/** Text input that saves on blur / Enter instead of on every key. */
function TextField({
  value,
  placeholder,
  className,
  onCommit,
}: {
  value: string;
  placeholder?: string;
  className?: string;
  onCommit: (value: string) => void;
}) {
  const [draft, setDraft] = useState(value);
  useEffect(() => setDraft(value), [value]);
  const commit = () => {
    if (draft !== value) onCommit(draft);
  };
  return (
    <Input
      value={draft}
      placeholder={placeholder}
      className={className}
      onChange={(e) => setDraft(e.target.value)}
      onBlur={commit}
      onKeyDown={(e) => {
        if (e.key === "Enter") (e.target as HTMLInputElement).blur();
      }}
    />
  );
}

/** Number input that saves on blur / Enter; invalid input snaps back. */
function NumberField({
  value,
  placeholder,
  allowEmpty,
  onCommit,
}: {
  value: number | null;
  placeholder?: string;
  allowEmpty?: boolean;
  onCommit: (value: number | null) => void;
}) {
  const text = value === null ? "" : String(value);
  const [draft, setDraft] = useState(text);
  useEffect(() => setDraft(text), [text]);
  const commit = () => {
    const trimmed = draft.trim().replace(",", ".");
    if (trimmed === "") {
      if (allowEmpty) {
        if (value !== null) onCommit(null);
      } else {
        setDraft(text);
      }
      return;
    }
    const n = Number(trimmed);
    if (!Number.isFinite(n)) {
      setDraft(text);
      return;
    }
    if (n !== value) onCommit(n);
  };
  return (
    <Input
      value={draft}
      placeholder={placeholder}
      inputMode="decimal"
      className="w-16"
      onChange={(e) => setDraft(e.target.value)}
      onBlur={commit}
      onKeyDown={(e) => {
        if (e.key === "Enter") (e.target as HTMLInputElement).blur();
      }}
    />
  );
}
