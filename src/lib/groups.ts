import type { PatchEntry } from "../types/beamline";

export interface GroupOption {
  id: string;
  label: string;
  count: number;
}

export interface ColorPalette {
  key: string;
  name: string;
  hex: string;
  rgb: [number, number, number];
}

const KNOWN_GROUP_LABELS: Record<string, string> = {
  "moving-heads": "Moving Heads",
  pars: "PARs",
  "beam-effect": "BC-6",
  laser: "Laser",
  "tmh-6": "TMH-6",
  "muvy-spot": "MUVY Spot",
  nanopar: "NANO PAR",
  vymaksras: "Vymaksras",
  truss: "Truss",
  floor: "Floor",
};

const GROUP_PRIORITY: string[] = [
  "moving-heads",
  "pars",
  "beam-effect",
  "laser",
  "truss",
  "floor",
  "tmh-6",
  "muvy-spot",
  "nanopar",
  "vymaksras",
];

export function formatGroupLabel(groupId: string): string {
  return (
    KNOWN_GROUP_LABELS[groupId] ??
    groupId
      .split(/[-_]+/)
      .filter(Boolean)
      .map((s) => s[0].toUpperCase() + s.slice(1))
      .join(" ")
  );
}

/** Collect all unique fixture groups from the active patch, sorted by studio importance. */
export function collectFixtureGroups(patch: PatchEntry[]): GroupOption[] {
  const counts = new Map<string, number>();
  for (const entry of patch) {
    for (const group of entry.groups) {
      counts.set(group, (counts.get(group) ?? 0) + 1);
    }
  }

  return Array.from(counts.entries())
    .map(([id, count]) => ({
      id,
      label: formatGroupLabel(id),
      count,
    }))
    .sort((a, b) => {
      const ia = GROUP_PRIORITY.indexOf(a.id);
      const ib = GROUP_PRIORITY.indexOf(b.id);
      if (ia !== -1 && ib !== -1) return ia - ib;
      if (ia !== -1) return -1;
      if (ib !== -1) return 1;
      return a.label.localeCompare(b.label);
    });
}

/** Curated live color palettes bound to keyboard hotkeys 1–8. */
export const COLOR_PALETTES: ColorPalette[] = [
  { key: "1", name: "Warm Amber", hex: "#ffb347", rgb: [1.0, 0.7, 0.28] },
  { key: "2", name: "Ice Cyan", hex: "#22d3ee", rgb: [0.13, 0.83, 0.93] },
  { key: "3", name: "Deep Blue", hex: "#2563eb", rgb: [0.15, 0.39, 0.98] },
  { key: "4", name: "UV Violet", hex: "#9333ea", rgb: [0.58, 0.2, 0.95] },
  { key: "5", name: "Hot Magenta", hex: "#ec4899", rgb: [0.98, 0.18, 0.62] },
  { key: "6", name: "Crimson Red", hex: "#ef4444", rgb: [1.0, 0.14, 0.14] },
  { key: "7", name: "Acid Lime", hex: "#4ade80", rgb: [0.22, 1.0, 0.35] },
  { key: "8", name: "Pure White", hex: "#f8fafc", rgb: [1.0, 1.0, 1.0] },
];
