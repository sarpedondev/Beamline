import { useCallback, useEffect, useRef, useState } from "react";
import {
  Activity,
  Check,
  Eye,
  EyeOff,
  OctagonX,
  Power,
  Radio,
  Save,
  Sliders,
  Sparkles,
  Wrench,
} from "lucide-react";
import { listen } from "@tauri-apps/api/event";
import type { EngineSnapshot, LivePerformanceState } from "./types/beamline";
import { api } from "./lib/tauri";
import { COLOR_PALETTES } from "./lib/groups";
import { Button } from "./components/ui/button";
import { Slider } from "./components/ui/slider";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "./components/ui/tabs";
import { StageVisualizer } from "./components/visualizer/StageVisualizer";
import { LiveControlPanel } from "./components/console/LiveControlPanel";
import { EffectsPanel } from "./components/console/EffectsPanel";
import { PatchPanel } from "./components/console/PatchPanel";
import { OutputPanel } from "./components/console/OutputPanel";
import { DmxMonitor } from "./components/console/DmxMonitor";
import { PerformanceBar } from "./components/console/PerformanceBar";
import { UpdateButton } from "./components/console/UpdateButton";
import { ProjectManagerDialog } from "./components/console/ProjectManagerDialog";
import { MidiDialog } from "./components/console/MidiDialog";

const EMPTY_UNIVERSE = new Uint8Array(512);

/** Per-machine UI preference: is the 3D visualizer rendered? */
const VISUALIZER_PREF_KEY = "beamline.visualizerEnabled";

function readVisualizerPref(): boolean {
  try {
    return window.localStorage.getItem(VISUALIZER_PREF_KEY) !== "false";
  } catch {
    return true;
  }
}

const DEFAULT_LIVE_PERF: LivePerformanceState = {
  strobeFlash: false,
  blinderFlash: false,
  whiteFlash: false,
  laserKill: false,
  freeze: false,
};

export function App() {
  const [snapshot, setSnapshot] = useState<EngineSnapshot | null>(null);
  const [selectedPatchId, setSelectedPatchId] = useState<string | null>(null);
  const [selectedGroup, setSelectedGroup] = useState<string | null>(null);
  const [paletteGroup, setPaletteGroup] = useState<string>("__all__");
  const [monitorOpen, setMonitorOpen] = useState(true);
  const [monitorDmx, setMonitorDmx] = useState<Uint8Array>(EMPTY_UNIVERSE);
  const [savedNotice, setSavedNotice] = useState(false);
  const [visualizerEnabled, setVisualizerEnabled] = useState(readVisualizerPref);

  // Shared mutable DMX universe map for zero-re-render 60fps Three.js consumption
  const dmxRef = useRef<Map<number, Uint8Array>>(new Map());
  const monitorOpenRef = useRef(monitorOpen);
  monitorOpenRef.current = monitorOpen;
  const visualizerEnabledRef = useRef(visualizerEnabled);
  visualizerEnabledRef.current = visualizerEnabled;

  useEffect(() => {
    try {
      window.localStorage.setItem(VISUALIZER_PREF_KEY, String(visualizerEnabled));
    } catch {
      // Preference just isn't remembered.
    }
  }, [visualizerEnabled]);

  const snapshotRef = useRef<EngineSnapshot | null>(snapshot);
  snapshotRef.current = snapshot;

  // Synchronous ref for livePerformance so rapid multi-key flash presses (e.g. F1+F2) never clobber each other
  const livePerfRef = useRef<LivePerformanceState>(DEFAULT_LIVE_PERF);
  if (snapshot) {
    livePerfRef.current = snapshot.livePerformance;
  }

  const paletteGroupRef = useRef(paletteGroup);
  paletteGroupRef.current = paletteGroup;

  // Initial load from Rust engine
  useEffect(() => {
    let mounted = true;
    api
      .getEngineSnapshot()
      .then((snap) => {
        if (!mounted) return;
        setSnapshot(snap);
        if (snap.project.patch[0]) {
          setSelectedPatchId(snap.project.patch[0].id);
        }
      })
      .catch(console.error);
    return () => {
      mounted = false;
    };
  }, []);

  // The MIDI controller changes the engine behind the UI's back; reload the
  // snapshot then, at most every 80 ms so a turning knob stays smooth.
  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | null = null;
    let timer: number | null = null;
    let inFlight = false;
    let again = false;

    const refresh = async () => {
      timer = null;
      if (inFlight) {
        again = true;
        return;
      }
      inFlight = true;
      try {
        const snap = await api.getEngineSnapshot();
        if (!disposed) setSnapshot(snap);
      } catch (err) {
        console.error(err);
      } finally {
        inFlight = false;
        if (again && !disposed) {
          again = false;
          timer = window.setTimeout(refresh, 80);
        }
      }
    };

    listen("engine-changed", () => {
      if (timer === null && !disposed) timer = window.setTimeout(refresh, 80);
    })
      .then((un) => {
        if (disposed) un();
        else unlisten = un;
      })
      .catch(console.error);

    return () => {
      disposed = true;
      unlisten?.();
      if (timer !== null) window.clearTimeout(timer);
    };
  }, []);

  // Poll binary DMX frame from Rust at ~33 Hz without re-rendering Three.js React tree
  useEffect(() => {
    let active = true;
    let inFlight = false;
    let tick = 0;

    const timer = window.setInterval(async () => {
      if (!active || inFlight) return;
      const wantVisualizer = visualizerEnabledRef.current;
      // Nobody looks at the frames: skip the IPC round trip entirely.
      if (!wantVisualizer && !monitorOpenRef.current) return;
      tick++;
      // The monitor alone only needs every second frame (~16 Hz).
      if (!wantVisualizer && tick % 2 !== 0) return;
      inFlight = true;
      try {
        const frame = await api.getDmxFrame();
        if (!active) return;
        dmxRef.current = frame;
        if (monitorOpenRef.current && tick % 2 === 0) {
          const u1 = frame.get(1);
          if (u1) setMonitorDmx(new Uint8Array(u1));
        }
      } catch {
        // Ignore transient errors during hot reload
      } finally {
        inFlight = false;
      }
    }, 30);

    return () => {
      active = false;
      window.clearInterval(timer);
    };
  }, []);

  const handleSelectPatch = useCallback((id: string) => {
    setSelectedPatchId(id);
    setSelectedGroup(null);
  }, []);

  const toggleBlackout = useCallback(() => {
    const snap = snapshotRef.current;
    if (!snap) return;
    api.setBlackout(!snap.blackout).then(setSnapshot).catch(console.error);
  }, []);

  const toggleMegaBlackout = useCallback(() => {
    const snap = snapshotRef.current;
    if (!snap) return;
    api.setMegaBlackout(!snap.megaBlackout).then(setSnapshot).catch(console.error);
  }, []);

  const setFlash = useCallback(
    (key: "strobeFlash" | "blinderFlash" | "whiteFlash", active: boolean) => {
      const current = livePerfRef.current;
      if (current[key] === active) return;
      const next: LivePerformanceState = { ...current, [key]: active };
      livePerfRef.current = next;
      api.setLivePerformance(next).then(setSnapshot).catch(console.error);
    },
    [],
  );

  const togglePerformance = useCallback((key: "laserKill" | "freeze") => {
    const current = livePerfRef.current;
    const next: LivePerformanceState = { ...current, [key]: !current[key] };
    livePerfRef.current = next;
    api.setLivePerformance(next).then(setSnapshot).catch(console.error);
  }, []);

  const clearMomentaryFlashes = useCallback(() => {
    const current = livePerfRef.current;
    if (!current.strobeFlash && !current.blinderFlash && !current.whiteFlash) return;
    const next: LivePerformanceState = {
      ...current,
      strobeFlash: false,
      blinderFlash: false,
      whiteFlash: false,
    };
    livePerfRef.current = next;
    api.setLivePerformance(next).then(setSnapshot).catch(console.error);
  }, []);

  const applyPalette = useCallback((rgb: [number, number, number]) => {
    const group = paletteGroupRef.current;
    api
      .applyGroupState({
        targetGroups: group === "__all__" ? [] : [group],
        color: rgb,
      })
      .then(setSnapshot)
      .catch(console.error);
  }, []);

  // Global console hotkeys: 1-8 Color Palettes, F1-F3 Momentary Flashes, F4 Laser Kill, F5 Freeze, Space/F8 Blackout, F9 MEGA Blackout
  useEffect(() => {
    const isTypingTarget = (target: EventTarget | null) => {
      const el = target as HTMLElement | null;
      if (!el) return false;
      const tag = el.tagName;
      return (
        tag === "INPUT" ||
        tag === "TEXTAREA" ||
        tag === "SELECT" ||
        el.isContentEditable
      );
    };

    const onKeyDown = (e: KeyboardEvent) => {
      if (isTypingTarget(e.target)) return;

      if (e.code === "Space" || e.code === "F8") {
        e.preventDefault();
        if (!e.repeat) toggleBlackout();
        return;
      }

      if (e.code === "F9") {
        e.preventDefault();
        if (!e.repeat) toggleMegaBlackout();
        return;
      }

      if (e.code === "F1") {
        e.preventDefault();
        if (!e.repeat) setFlash("strobeFlash", true);
        return;
      }
      if (e.code === "F2") {
        e.preventDefault();
        if (!e.repeat) setFlash("blinderFlash", true);
        return;
      }
      if (e.code === "F3") {
        e.preventDefault();
        if (!e.repeat) setFlash("whiteFlash", true);
        return;
      }
      if (e.code === "F4") {
        e.preventDefault();
        if (!e.repeat) togglePerformance("laserKill");
        return;
      }
      if (e.code === "F5") {
        e.preventDefault();
        if (!e.repeat) togglePerformance("freeze");
        return;
      }

      if (!e.ctrlKey && !e.metaKey && !e.altKey && e.key >= "1" && e.key <= "8") {
        const idx = Number(e.key) - 1;
        const palette = COLOR_PALETTES[idx];
        if (palette) {
          e.preventDefault();
          if (!e.repeat) applyPalette(palette.rgb);
        }
      }
    };

    const onKeyUp = (e: KeyboardEvent) => {
      if (e.code === "F1") {
        setFlash("strobeFlash", false);
      } else if (e.code === "F2") {
        setFlash("blinderFlash", false);
      } else if (e.code === "F3") {
        setFlash("whiteFlash", false);
      }
    };

    window.addEventListener("keydown", onKeyDown);
    window.addEventListener("keyup", onKeyUp);
    window.addEventListener("blur", clearMomentaryFlashes);
    return () => {
      window.removeEventListener("keydown", onKeyDown);
      window.removeEventListener("keyup", onKeyUp);
      window.removeEventListener("blur", clearMomentaryFlashes);
    };
  }, [
    toggleBlackout,
    toggleMegaBlackout,
    setFlash,
    togglePerformance,
    clearMomentaryFlashes,
    applyPalette,
  ]);

  const handleSaveProject = async () => {
    try {
      const next = await api.saveProject();
      setSnapshot(next);
      setSavedNotice(true);
      window.setTimeout(() => setSavedNotice(false), 1600);
    } catch (err) {
      console.error(err);
    }
  };

  if (!snapshot) {
    return (
      <div className="flex h-full w-full items-center justify-center bg-[#09090b] text-xs text-zinc-500">
        Beamline Engine wird gestartet…
      </div>
    );
  }

  const outputActive =
    snapshot.outputConfig.enabled && snapshot.outputConfig.protocol !== "none";

  return (
    <div className="flex h-screen w-screen flex-col overflow-hidden bg-[#09090b] text-zinc-200">
      {/* Minimal Top Bar */}
      <header className="flex h-11 shrink-0 items-center justify-between gap-3 border-b border-zinc-800/80 bg-zinc-950/90 px-3">
        {/* Brand & Save */}
        <div className="flex items-center gap-3 min-w-0">
          <div className="flex items-center gap-2">
            <img
              src="/beamline.svg"
              alt="Beamline"
              className="h-5 w-5 rounded-[5px] shadow-[0_0_10px_rgba(245,158,11,0.28)]"
            />
            <span className="text-xs font-semibold tracking-wide text-zinc-100">
              BEAMLINE
            </span>
          </div>

          <span className="hidden text-[11px] text-zinc-600 sm:inline">/</span>
          <ProjectManagerDialog
            snapshot={snapshot}
            onProjectChange={(next) => {
              setSnapshot(next);
              setSelectedGroup(null);
              setPaletteGroup("__all__");
              setSelectedPatchId((prev) =>
                prev && next.project.patch.some((p) => p.id === prev)
                  ? prev
                  : (next.project.patch[0]?.id ?? null),
              );
            }}
          />

          <Button size="xs" variant="ghost" onClick={handleSaveProject} title="Projekt speichern">
            {savedNotice ? (
              <Check className="h-3 w-3 text-emerald-400" />
            ) : (
              <Save className="h-3 w-3" />
            )}
            <span className="hidden md:inline">{savedNotice ? "Gespeichert" : "Speichern"}</span>
          </Button>

          <MidiDialog snapshot={snapshot} />

          <UpdateButton />
        </div>

        {/* Center / Right Console Master Strip */}
        <div className="flex items-center gap-3">
          {/* BPM */}
          <div className="flex items-center gap-1 rounded-md border border-zinc-800 bg-zinc-900/70 px-1.5 py-0.5">
            <button
              onClick={() =>
                api
                  .setBpm(Math.max(40, snapshot.project.meta.bpm - 1))
                  .then(setSnapshot)
              }
              className="px-1 text-xs text-zinc-400 hover:text-zinc-100 cursor-pointer"
            >
              −
            </button>
            <span className="min-w-[54px] text-center font-mono text-[11px] text-zinc-200 tabular-nums">
              {snapshot.project.meta.bpm.toFixed(0)} BPM
            </span>
            <button
              onClick={() =>
                api
                  .setBpm(Math.min(240, snapshot.project.meta.bpm + 1))
                  .then(setSnapshot)
              }
              className="px-1 text-xs text-zinc-400 hover:text-zinc-100 cursor-pointer"
            >
              +
            </button>
          </div>

          {/* Output indicator */}
          <div
            className="hidden items-center gap-1.5 rounded-md border border-zinc-800 bg-zinc-900/60 px-2 py-1 text-[10px] text-zinc-400 lg:flex"
            title={
              outputActive
                ? snapshot.outputConfig.protocol === "openDmx"
                  ? `OPEN DMX → ${snapshot.outputConfig.serialPort} (Universe ${snapshot.outputConfig.universe})`
                  : `${snapshot.outputConfig.protocol.toUpperCase()} → ${snapshot.outputConfig.targetHost}:${snapshot.outputConfig.port}`
                : "DMX-Ausgabe deaktiviert (nur Visualizer)"
            }
          >
            <span
              className={`h-1.5 w-1.5 rounded-full ${
                outputActive ? "bg-emerald-400" : "bg-zinc-600"
              }`}
            />
            <span className="uppercase tracking-wider">
              {outputActive ? snapshot.outputConfig.protocol : "Previz"}
            </span>
          </div>

          {/* Grand Master */}
          <div className="hidden w-28 items-center gap-2 sm:flex">
            <span className="text-[10px] uppercase tracking-wider text-zinc-500">GM</span>
            <Slider
              accent="amber"
              min={0}
              max={1}
              step={0.01}
              value={[snapshot.grandMaster]}
              onValueChange={([v]) => api.setGrandMaster(v).then(setSnapshot)}
            />
            <span className="w-7 text-right font-mono text-[10px] text-zinc-400 tabular-nums">
              {Math.round(snapshot.grandMaster * 100)}
            </span>
          </div>

          {/* Blackout Button */}
          <Button
            size="sm"
            variant={snapshot.blackout ? "danger" : "secondary"}
            onClick={toggleBlackout}
            title="Blackout (Leertaste / F8)"
            className="min-w-[92px] font-semibold tracking-wide"
          >
            <Power className="h-3.5 w-3.5" />
            BLACKOUT
          </Button>

          {/* MEGA Blackout: every channel 0 */}
          <button
            type="button"
            onClick={toggleMegaBlackout}
            title="MEGA BLACKOUT: alle DMX-Kanäle auf 0 (F9)"
            className={`flex h-8 items-center gap-1.5 rounded-md border px-3 text-xs font-black tracking-wider transition-colors cursor-pointer ${
              snapshot.megaBlackout
                ? "animate-pulse border-red-400 bg-red-600 text-white shadow-[0_0_18px_rgba(239,68,68,0.6)]"
                : "border-red-500/60 bg-red-950/60 text-red-300 hover:bg-red-900/70 hover:text-red-100"
            }`}
          >
            <OctagonX className="h-4 w-4" />
            MEGA BLACKOUT
          </button>
        </div>
      </header>

      {snapshot.megaBlackout && (
        <button
          type="button"
          onClick={toggleMegaBlackout}
          className="flex h-8 shrink-0 items-center justify-center gap-2 bg-red-600 text-xs font-bold tracking-wide text-white cursor-pointer hover:bg-red-500"
        >
          <OctagonX className="h-4 w-4" />
          MEGA BLACKOUT AKTIV: alle DMX-Kanäle auf 0 (außer aktivem DMX-Tester). Klicken oder F9
          zum Aufheben.
        </button>
      )}

      {/* Main Workspace */}
      <div className="flex min-h-0 flex-1 overflow-hidden">
        {/* Left / Center: 3D Stage Visualizer + Performance Bar + Live DMX Monitor */}
        <main className="flex min-w-0 flex-1 flex-col overflow-hidden">
          <div className="min-h-0 flex-1">
            {visualizerEnabled ? (
              <StageVisualizer
                fixtures={snapshot.project.fixtures}
                patch={snapshot.project.patch}
                stage={snapshot.project.stage}
                selectedPatchId={selectedPatchId}
                onSelectPatch={handleSelectPatch}
                onTransformPatch={(entry) => api.upsertPatchEntry(entry).then(setSnapshot)}
                onUpdateStage={(stage) => api.setStageConfig(stage).then(setSnapshot)}
                dmxRef={dmxRef}
                blackout={snapshot.blackout || snapshot.megaBlackout}
                fps={snapshot.fps}
                onDisable={() => setVisualizerEnabled(false)}
              />
            ) : (
              <div className="flex h-full w-full flex-col items-center justify-center gap-3 bg-[#070709] p-6 text-center">
                <EyeOff className="h-6 w-6 text-zinc-600" />
                <div className="space-y-1">
                  <p className="text-sm font-medium text-zinc-300">3D-Visualizer ist aus</p>
                  <p className="text-xs text-zinc-500">
                    Spart GPU und CPU. DMX-Ausgabe, Effekte und MIDI laufen normal weiter.
                  </p>
                </div>
                <Button size="sm" variant="secondary" onClick={() => setVisualizerEnabled(true)}>
                  <Eye className="h-3.5 w-3.5" />
                  3D einschalten
                </Button>
              </div>
            )}
          </div>

          <PerformanceBar
            patch={snapshot.project.patch}
            paletteGroup={paletteGroup}
            onSelectPaletteGroup={setPaletteGroup}
            performance={snapshot.livePerformance}
            onApplyPalette={applyPalette}
            onFlashChange={setFlash}
            onTogglePerformance={togglePerformance}
          />

          <DmxMonitor
            open={monitorOpen}
            onToggle={() => setMonitorOpen((v) => !v)}
            universe={1}
            dmxValues={monitorDmx}
            patch={snapshot.project.patch}
            fixtures={snapshot.project.fixtures}
          />
        </main>

        {/* Right Minimal Inspector Dock */}
        <aside className="flex w-[320px] shrink-0 flex-col border-l border-zinc-800/80 bg-zinc-950/90 lg:w-[344px]">
          <Tabs defaultValue="live" className="flex min-h-0 flex-1 flex-col">
            <div className="border-b border-zinc-800/80 p-2">
              <TabsList>
                <TabsTrigger value="live">
                  <Sliders className="h-3 w-3" />
                  Live
                </TabsTrigger>
                <TabsTrigger value="effects">
                  <Sparkles className="h-3 w-3" />
                  Effekte
                </TabsTrigger>
                <TabsTrigger value="patch">
                  <Wrench className="h-3 w-3" />
                  Patch
                </TabsTrigger>
                <TabsTrigger value="output">
                  <Radio className="h-3 w-3" />
                  Output
                </TabsTrigger>
              </TabsList>
            </div>

            <div className="min-h-0 flex-1 overflow-y-auto p-3">
              <TabsContent value="live">
                <LiveControlPanel
                  patch={snapshot.project.patch}
                  fixtures={snapshot.project.fixtures}
                  selectedPatchId={selectedPatchId}
                  selectedGroup={selectedGroup}
                  onSelectPatch={handleSelectPatch}
                  onSelectGroup={setSelectedGroup}
                  baseStates={snapshot.baseStates}
                  stage={snapshot.project.stage}
                  onUpdateBaseState={(patchId, state) =>
                    api.setFixtureBaseState(patchId, state).then(setSnapshot)
                  }
                  onApplyGroupState={(params) =>
                    api.applyGroupState(params).then(setSnapshot)
                  }
                  onUpdateStage={(stage) => api.setStageConfig(stage).then(setSnapshot)}
                />
              </TabsContent>

              <TabsContent value="effects">
                <EffectsPanel
                  effects={snapshot.project.effects}
                  shows={snapshot.project.shows}
                  patch={snapshot.project.patch}
                  activePhaseId={snapshot.activePhaseId}
                  manualPausesEffects={snapshot.manualPausesEffects}
                  mib={snapshot.project.meta.mib}
                  onUpdateEffect={(fx) => api.upsertEffect(fx).then(setSnapshot)}
                  onDeleteEffect={(effectId) => api.deleteEffect(effectId).then(setSnapshot)}
                  onUpdateShowPhase={(phase) => api.upsertShowPhase(phase).then(setSnapshot)}
                  onSelectPhase={(pid) => api.setActivePhase(pid).then(setSnapshot)}
                  onSetManualPausesEffects={(paused) =>
                    api.setManualPausesEffects(paused).then(setSnapshot)
                  }
                  onUpdateMib={(mib) => api.setMibConfig(mib).then(setSnapshot)}
                />
              </TabsContent>

              <TabsContent value="patch">
                <PatchPanel
                  fixtures={snapshot.project.fixtures}
                  patch={snapshot.project.patch}
                  conflicts={snapshot.conflicts}
                  selectedPatchId={selectedPatchId}
                  onSelectPatch={handleSelectPatch}
                  onUpsertPatch={(entry) => api.upsertPatchEntry(entry).then(setSnapshot)}
                  onRemovePatch={(patchId) => {
                    api.removePatchEntry(patchId).then((next) => {
                      setSnapshot(next);
                      if (selectedPatchId === patchId) {
                        setSelectedPatchId(next.project.patch[0]?.id ?? null);
                      }
                    });
                  }}
                  fixtureOrigins={snapshot.fixtureOrigins}
                  onUpsertFixture={(profile) =>
                    api.upsertFixtureProfile(profile).then(setSnapshot)
                  }
                  onResetFixture={(fixtureId) =>
                    api.resetFixtureProfile(fixtureId).then(setSnapshot)
                  }
                  onImportOfl={async (oflJson, manufacturer) => {
                    const next = await api.importOflFixture(oflJson, manufacturer);
                    setSnapshot(next);
                  }}
                />
              </TabsContent>

              <TabsContent value="output">
                <OutputPanel
                  config={snapshot.outputConfig}
                  lastError={snapshot.lastOutputError}
                  projectDir={snapshot.projectDir}
                  onUpdateConfig={(cfg) => api.setOutputConfig(cfg).then(setSnapshot)}
                  patch={snapshot.project.patch}
                  fixtures={snapshot.project.fixtures}
                  blackout={snapshot.blackout}
                />
              </TabsContent>
            </div>

            {/* Minimal Status Footer */}
            <div className="flex h-7 shrink-0 items-center justify-between border-t border-zinc-800/80 px-3 text-[10px] text-zinc-500">
              <div className="flex items-center gap-1.5">
                <Activity className="h-3 w-3 text-zinc-600" />
                <span>{snapshot.project.patch.length} Fixtures</span>
              </div>
              <span className="font-mono">1–8 · F1–F5 · Space · F9</span>
            </div>
          </Tabs>
        </aside>
      </div>
    </div>
  );
}

export default App;
