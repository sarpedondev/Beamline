import { invoke } from "@tauri-apps/api/core";
import type {
  AbstractFixtureState,
  BackupImportResult,
  DmxTestConfig,
  EffectLayer,
  EngineSnapshot,
  FileExportResult,
  FixtureOverride,
  FixtureProfile,
  LivePerformanceState,
  MibConfig,
  MidiConfig,
  MidiState,
  OutputConfig,
  PatchEntry,
  ProjectSummary,
  ProjectTemplate,
  SerialPortSummary,
  ShowPhase,
  StageConfig,
} from "../types/beamline";

export const api = {
  getEngineSnapshot: () => invoke<EngineSnapshot>("get_engine_snapshot"),

  /** Fetches raw binary DMX universe frame bytes directly from Rust without JSON overhead. */
  getDmxFrame: async (): Promise<Map<number, Uint8Array>> => {
    const raw = await invoke<ArrayBuffer>("get_dmx_frame");
    return parseBinaryDmxFrame(raw);
  },

  setBlackout: (blackout: boolean) => invoke<EngineSnapshot>("set_blackout", { blackout }),
  /** Panic switch: all DMX channels of all universes to 0. */
  setMegaBlackout: (active: boolean) =>
    invoke<EngineSnapshot>("set_mega_blackout", { active }),
  setGrandMaster: (value: number) => invoke<EngineSnapshot>("set_grand_master", { value }),
  setBpm: (bpm: number) => invoke<EngineSnapshot>("set_bpm", { bpm }),
  setMibConfig: (mib: MibConfig) => invoke<EngineSnapshot>("set_mib_config", { mib }),
  setStageConfig: (stage: StageConfig) => invoke<EngineSnapshot>("set_stage_config", { stage }),

  setFixtureBaseState: (patchId: string, state: AbstractFixtureState) =>
    invoke<EngineSnapshot>("set_fixture_base_state", { patchId, state }),
  setFixtureOverride: (patchId: string, overrideState: FixtureOverride) =>
    invoke<EngineSnapshot>("set_fixture_override", { patchId, overrideState }),
  clearFixtureOverride: (patchId: string) =>
    invoke<EngineSnapshot>("clear_fixture_override", { patchId }),

  upsertEffect: (effect: EffectLayer) => invoke<EngineSnapshot>("upsert_effect", { effect }),
  deleteEffect: (effectId: string) => invoke<EngineSnapshot>("delete_effect", { effectId }),
  upsertShowPhase: (phase: ShowPhase) => invoke<EngineSnapshot>("upsert_show_phase", { phase }),
  deleteShowPhase: (phaseId: string) => invoke<EngineSnapshot>("delete_show_phase", { phaseId }),
  setActivePhase: (phaseId: string | null) =>
    invoke<EngineSnapshot>("set_active_phase", { phaseId }),
  setManualPausesEffects: (paused: boolean) =>
    invoke<EngineSnapshot>("set_manual_pauses_effects", { paused }),
  setLivePerformance: (performance: LivePerformanceState) =>
    invoke<EngineSnapshot>("set_live_performance", { performance }),
  applyGroupState: (params: {
    targetGroups: string[];
    color?: [number, number, number] | null;
    dimmer?: number | null;
    shutterOpen?: boolean | null;
    strobeHz?: number | null;
    gobo?: number | null;
  }) =>
    invoke<EngineSnapshot>("apply_group_state", {
      targetGroups: params.targetGroups,
      color: params.color ?? null,
      dimmer: params.dimmer ?? null,
      shutterOpen: params.shutterOpen ?? null,
      strobeHz: params.strobeHz ?? null,
      gobo: params.gobo ?? null,
    }),

  upsertPatchEntry: (entry: PatchEntry) => invoke<EngineSnapshot>("upsert_patch_entry", { entry }),
  removePatchEntry: (patchId: string) => invoke<EngineSnapshot>("remove_patch_entry", { patchId }),
  upsertFixtureProfile: (profile: FixtureProfile) =>
    invoke<EngineSnapshot>("upsert_fixture_profile", { profile }),
  /** Reverts a customized built-in profile or deletes an unused user profile. */
  resetFixtureProfile: (fixtureId: string) =>
    invoke<EngineSnapshot>("reset_fixture_profile", { fixtureId }),
  importOflFixture: (oflJson: string, manufacturer?: string) =>
    invoke<EngineSnapshot>("import_ofl_fixture", {
      oflJson,
      manufacturer: manufacturer?.trim() ? manufacturer : null,
    }),

  setOutputConfig: (config: OutputConfig) =>
    invoke<EngineSnapshot>("set_output_config", { config }),
  listSerialPorts: () => invoke<SerialPortSummary[]>("list_serial_ports"),
  /** Sets the DMX tester's raw channel values; null switches the tester off. */
  setDmxTest: (test: DmxTestConfig | null) => invoke<void>("set_dmx_test", { test }),

  saveProject: (directory?: string) =>
    invoke<EngineSnapshot>("save_project", { directory: directory ?? null }),
  loadProject: (directory: string) => invoke<EngineSnapshot>("load_project", { directory }),
  resetDefaultProject: () => invoke<EngineSnapshot>("reset_default_project"),
  listProjects: () => invoke<ProjectSummary[]>("list_projects"),
  createProject: (name: string, template: ProjectTemplate) =>
    invoke<EngineSnapshot>("create_project", { name, template }),
  renameProject: (name: string) => invoke<EngineSnapshot>("rename_project", { name }),
  deleteProject: (directory: string) => invoke<ProjectSummary[]>("delete_project", { directory }),
  exportProjectJson: () => invoke<string>("export_project_json"),
  importProjectJson: (json: string, name?: string) =>
    invoke<EngineSnapshot>("import_project_json", {
      json,
      name: name?.trim() ? name : null,
    }),
  /** Writes the active project into the Downloads folder and reveals it. */
  exportProjectFile: () => invoke<FileExportResult>("export_project_file"),
  /** Writes a full backup (all projects, own fixtures, settings) into Downloads. */
  exportBackup: () => invoke<FileExportResult>("export_backup"),
  importBackup: (json: string) => invoke<BackupImportResult>("import_backup", { json }),
  /** Opens the Beamline data folder in the file manager; returns its path. */
  openDataDir: () => invoke<string>("open_data_dir"),

  getMidiState: () => invoke<MidiState>("get_midi_state"),
  /** Replaces the MIDI mapping and saves midi.json. */
  setMidiConfig: (config: MidiConfig) => invoke<MidiState>("set_midi_config", { config }),
  /** Replaces all mappings with the MPD218 suggestion. */
  resetMidiPreset: () => invoke<MidiState>("reset_midi_preset"),
};

export function parseBinaryDmxFrame(buffer: ArrayBuffer): Map<number, Uint8Array> {
  const result = new Map<number, Uint8Array>();
  if (buffer.byteLength < 2) return result;
  const view = new DataView(buffer);
  const count = view.getUint16(0, true);
  let offset = 2;
  for (let i = 0; i < count; i++) {
    if (offset + 514 > buffer.byteLength) break;
    const universe = view.getUint16(offset, true);
    offset += 2;
    const slice = new Uint8Array(buffer, offset, 512);
    result.set(universe, slice);
    offset += 512;
  }
  return result;
}
