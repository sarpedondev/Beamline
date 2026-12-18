export type FixtureType =
  | "movingHead"
  | "laser"
  | "staticLight"
  | "lightBar"
  | "beamEffect";

export interface PhysicalSpec {
  panRangeDeg: number;
  tiltRangeDeg: number;
  panSpeedDegPerSec: number;
  tiltSpeedDegPerSec: number;
  beamAngleMinDeg: number;
  beamAngleMaxDeg: number;
  maxLumens: number;
}

export type ChannelRole =
  | "dimmer"
  | "shutterStrobe"
  | "dimmerStrobeCombo"
  | "laserMode"
  | "pan"
  | "tilt"
  | "red"
  | "green"
  | "blue"
  | "white"
  | "amber"
  | "uv"
  | "colorWheel"
  | "zoom"
  | "focus"
  | "gobo"
  | "speed"
  | "motor"
  | "control"
  | "generic";

export interface ColorWheelSlot {
  name: string;
  dmxStart: number;
  dmxEnd: number;
  rgb: [number, number, number];
}

export interface ShutterRange {
  closedValue: number;
  openValue: number;
  strobeStart: number;
  strobeEnd: number;
  strobeMinHz: number;
  strobeMaxHz: number;
  hasClosedState?: boolean;
}

export interface DimmerStrobeSpec {
  closedEnd: number;
  dimmerStart: number;
  dimmerEnd: number;
  dimmerInverted: boolean;
  strobeStart: number;
  strobeEnd: number;
  strobeMinHz: number;
  strobeMaxHz: number;
  openStart: number;
}

export interface ChannelSpec {
  name: string;
  role: ChannelRole;
  offset: number;
  fineOffset?: number;
  segment: number;
  defaultValue: number;
  inverted?: boolean;
  /** Always send this DMX value, whatever the state (e.g. laser scan speed). */
  fixedValue?: number;
  colorWheelSlots?: ColorWheelSlot[];
  shutterRange?: ShutterRange;
  dimmerStrobe?: DimmerStrobeSpec;
}

export interface FixtureMode {
  name: string;
  channelCount: number;
  channels: ChannelSpec[];
}

export interface FixtureProfile {
  schemaVersion: number;
  id: string;
  name: string;
  manufacturer: string;
  fixtureType: FixtureType;
  segmentCount: number;
  physical: PhysicalSpec;
  modes: FixtureMode[];
  oflSource?: string;
  notes?: string;
}

export interface PatchEntry {
  id: string;
  name: string;
  fixtureId: string;
  modeName: string;
  universe: number;
  address: number;
  position: [number, number, number];
  rotation: [number, number, number];
  panInvert: boolean;
  tiltInvert: boolean;
  panOffsetDeg: number;
  tiltOffsetDeg: number;
  /** Hard DMX window [min, max] of the pan channel; missing = no limit. */
  panLimitDmx?: [number, number] | null;
  /** Hard DMX window [min, max] of the tilt channel; missing = no limit. */
  tiltLimitDmx?: [number, number] | null;
  groups: string[];
}

export interface PatchConflict {
  patchId: string;
  message: string;
}

export interface AbstractFixtureState {
  dimmer: number;
  shutterOpen: boolean;
  strobeHz: number;
  panDeg: number;
  tiltDeg: number;
  color: [number, number, number];
  zoom: number;
  gobo: number;
}

export interface FixtureOverride {
  dimmer?: number | null;
  shutterOpen?: boolean | null;
  strobeHz?: number | null;
  panDeg?: number | null;
  tiltDeg?: number | null;
  color?: [number, number, number] | null;
  zoom?: number | null;
  gobo?: number | null;
}

export type EffectKind =
  | "panTiltCircle"
  | "panTiltFigure8"
  | "tiltSweep"
  | "panSweep"
  | "dimmerPulse"
  | "colorRainbow"
  | "strobe";

export interface EffectLayer {
  id: string;
  name: string;
  kind: EffectKind;
  enabled: boolean;
  targetGroups: string[];
  speedCyclesPerBeat: number;
  size: number;
  mix: number;
  phaseSpreadDeg: number;
  priority: number;
}

export interface MibConfig {
  enabled: boolean;
  leadTimeSec: number;
  jumpThresholdDeg: number;
}

export interface StageConfig {
  widthM: number;
  depthM: number;
  heightM: number;
  hazeDensity: number;
}

export interface ProjectMeta {
  schemaVersion: number;
  name: string;
  bpm: number;
  mib: MibConfig;
}

export interface ShowPhase {
  id: string;
  name: string;
  effectIds: string[];
}

export interface Project {
  meta: ProjectMeta;
  fixtures: FixtureProfile[];
  patch: PatchEntry[];
  stage: StageConfig;
  effects: EffectLayer[];
  shows: ShowPhase[];
}

export type OutputProtocol = "none" | "artNet" | "sacn" | "openDmx";

export interface OutputConfig {
  protocol: OutputProtocol;
  targetHost: string;
  port: number;
  enabled: boolean;
  /** Serial port of an FTDI "Open DMX" cable, e.g. "COM3" or "/dev/ttyUSB0". */
  serialPort: string;
  /** Universe sent to the Open DMX cable. */
  universe: number;
}

/** Raw channel values of the DMX tester (overrides the show on those channels). */
export interface DmxTestConfig {
  universe: number;
  /** 1-based DMX address of values[0]. */
  startAddress: number;
  values: number[];
  blackoutOthers: boolean;
}

export interface SerialPortSummary {
  name: string;
  description: string;
  isFtdi: boolean;
}

export interface ProjectSummary {
  id: string;
  name: string;
  directory: string;
  fixtureCount: number;
  bpm: number;
  isActive: boolean;
}

export type ProjectTemplate = "default_rig" | "empty" | "duplicate";

/** Result of writing an export file (project bundle or full backup). */
export interface FileExportResult {
  path: string;
  projectCount: number;
  fixtureCount: number;
  warnings: string[];
}

export interface BackupImportResult {
  snapshot: EngineSnapshot;
  projectsImported: number;
  projectsUnchanged: number;
  fixturesImported: number;
  /** False when the DMX output was running and its settings were left alone. */
  outputSettingsApplied: boolean;
  warnings: string[];
}

export interface LivePerformanceState {
  strobeFlash: boolean;
  blinderFlash: boolean;
  whiteFlash: boolean;
  laserKill: boolean;
  freeze: boolean;
}

/** builtin = shipped with Beamline, customized = built-in with user changes, user = own profile. */
export type FixtureOrigin = "builtin" | "customized" | "user";

export interface EngineSnapshot {
  project: Project;
  projectDir: string;
  baseStates: Record<string, AbstractFixtureState>;
  overrides: Record<string, FixtureOverride>;
  blackout: boolean;
  /** Panic switch: every DMX channel of every universe is sent as 0. */
  megaBlackout: boolean;
  grandMaster: number;
  activePhaseId: string | null;
  manualPausesEffects: boolean;
  livePerformance: LivePerformanceState;
  outputConfig: OutputConfig;
  lastOutputError: string | null;
  conflicts: PatchConflict[];
  beat: number;
  fps: number;
  fixtureOrigins: Record<string, FixtureOrigin>;
}

// ---- MIDI controller (midi.json) ----

/** What the controller sends; channel 1–16, null = any channel. */
export interface MidiTrigger {
  type: "note" | "cc";
  channel: number | null;
  number: number;
}

export type MidiAction =
  | { type: "effectToggle"; effectId: string }
  | { type: "effectHold"; effectId: string }
  | { type: "showPhase"; phaseId: string }
  | { type: "stopEffects" }
  | { type: "color"; rgb: [number, number, number]; groups: string[] }
  | { type: "blackout" }
  | { type: "megaBlackout" }
  | { type: "laserKill" }
  | { type: "freeze" }
  | { type: "strobeFlash" }
  | { type: "blinderFlash" }
  | { type: "whiteFlash" }
  | { type: "tapTempo" }
  | { type: "grandMaster" }
  | { type: "bpm"; min: number; max: number }
  | { type: "effectSpeed"; effectId: string; min: number; max: number }
  | { type: "effectSize"; effectId: string; min: number; max: number | null }
  | { type: "effectMix"; effectId: string }
  | { type: "groupDimmer"; groups: string[] }
  | { type: "hue"; groups: string[] };

export type MidiActionType = MidiAction["type"];

export interface MidiMapping {
  id: string;
  name: string;
  trigger: MidiTrigger;
  action: MidiAction;
}

export interface MidiConfig {
  schemaVersion: number;
  enabled: boolean;
  /** Part of the input port name (case-insensitive); empty = first input. */
  port: string;
  mappings: MidiMapping[];
}

export interface MidiMessage {
  kind: "note" | "cc";
  channel: number;
  number: number;
  value: number;
}

export interface MidiStatus {
  connectedPort: string | null;
  availablePorts: string[];
  error: string | null;
  lastMessage: MidiMessage | null;
}

export interface MidiState {
  config: MidiConfig;
  status: MidiStatus;
}
