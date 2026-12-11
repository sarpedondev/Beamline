import { ChevronDown, ChevronUp } from "lucide-react";
import type { FixtureProfile, PatchEntry } from "../../types/beamline";
import { findMode } from "../../lib/dmxDecoder";

interface DmxMonitorProps {
  open: boolean;
  onToggle: () => void;
  universe: number;
  dmxValues: Uint8Array;
  patch: PatchEntry[];
  fixtures: FixtureProfile[];
}

export function DmxMonitor({
  open,
  onToggle,
  universe,
  dmxValues,
  patch,
  fixtures,
}: DmxMonitorProps) {
  // Build channel label lookup for the displayed universe
  const channelLabels = new Map<number, { label: string; fixture: string }>();
  let maxUsedChannel = 32;

  for (const entry of patch) {
    if (entry.universe !== universe) continue;
    const profile = fixtures.find((f) => f.id === entry.fixtureId);
    if (!profile) continue;
    const mode = findMode(profile, entry.modeName);
    if (!mode) continue;

    maxUsedChannel = Math.max(maxUsedChannel, entry.address + mode.channelCount - 1);
    for (const ch of mode.channels) {
      const addr = entry.address + ch.offset;
      channelLabels.set(addr, { label: ch.name, fixture: entry.name });
      if (ch.fineOffset !== undefined) {
        channelLabels.set(entry.address + ch.fineOffset, {
          label: `${ch.name} Fine`,
          fixture: entry.name,
        });
      }
    }
  }

  const displayCount = Math.min(512, Math.max(24, Math.ceil(maxUsedChannel / 8) * 8));

  return (
    <div className="border-t border-zinc-800/80 bg-zinc-950/95">
      <button
        onClick={onToggle}
        className="flex h-7 w-full items-center justify-between px-3 text-[11px] text-zinc-400 hover:bg-zinc-900/60 hover:text-zinc-200 cursor-pointer"
      >
        <div className="flex items-center gap-2">
          <span className="font-medium uppercase tracking-wider text-[10px]">
            DMX Monitor
          </span>
          <span className="font-mono text-[10px] text-zinc-500">
            Universe {universe} · Ch 1–{displayCount}
          </span>
        </div>
        {open ? <ChevronDown className="h-3.5 w-3.5" /> : <ChevronUp className="h-3.5 w-3.5" />}
      </button>

      {open && (
        <div className="max-h-36 overflow-y-auto px-3 pb-2.5 pt-1">
          <div className="grid grid-cols-8 gap-1 sm:grid-cols-12 md:grid-cols-16">
            {Array.from({ length: displayCount }, (_, i) => {
              const ch = i + 1;
              const val = dmxValues[i] ?? 0;
              const pct = (val / 255) * 100;
              const info = channelLabels.get(ch);

              return (
                <div
                  key={ch}
                  title={info ? `${info.fixture}: ${info.label} (Ch ${ch}) = ${val}` : `Ch ${ch} = ${val}`}
                  className={`relative overflow-hidden rounded border px-1.5 py-1 ${
                    info
                      ? "border-zinc-700/80 bg-zinc-900/80"
                      : "border-zinc-900 bg-zinc-950/60 opacity-55"
                  }`}
                >
                  <div
                    className="pointer-events-none absolute inset-x-0 bottom-0 bg-amber-500/20 transition-[height] duration-75"
                    style={{ height: `${pct}%` }}
                  />
                  <div className="relative flex items-baseline justify-between gap-0.5">
                    <span className="font-mono text-[9px] text-zinc-500">{ch}</span>
                    <span className="font-mono text-[10px] font-medium text-zinc-200 tabular-nums">
                      {val}
                    </span>
                  </div>
                  <div className="relative truncate text-[8px] text-zinc-500">
                    {info ? info.label : "—"}
                  </div>
                </div>
              );
            })}
          </div>
        </div>
      )}
    </div>
  );
}
