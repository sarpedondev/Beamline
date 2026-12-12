import { useMemo } from "react";
import { Flame, ShieldOff, Snowflake, Sun, Zap } from "lucide-react";
import type { LivePerformanceState, PatchEntry } from "../../types/beamline";
import { COLOR_PALETTES, collectFixtureGroups } from "../../lib/groups";

interface PerformanceBarProps {
  patch: PatchEntry[];
  paletteGroup: string;
  onSelectPaletteGroup: (group: string) => void;
  performance: LivePerformanceState;
  onApplyPalette: (rgb: [number, number, number]) => void;
  onFlashChange: (key: "strobeFlash" | "blinderFlash" | "whiteFlash", active: boolean) => void;
  onTogglePerformance: (key: "laserKill" | "freeze") => void;
}

export function PerformanceBar({
  patch,
  paletteGroup,
  onSelectPaletteGroup,
  performance,
  onApplyPalette,
  onFlashChange,
  onTogglePerformance,
}: PerformanceBarProps) {
  const quickGroups = useMemo(() => {
    const all = collectFixtureGroups(patch);
    const preferred = ["moving-heads", "pars", "beam-effect", "laser"];
    return all.filter((g) => preferred.includes(g.id));
  }, [patch]);

  return (
    <div className="flex shrink-0 flex-wrap items-center justify-between gap-2 border-t border-zinc-800/80 bg-zinc-950/95 px-3 py-1.5">
      {/* Left: Target Group + Color Palettes (1-8) */}
      <div className="flex items-center gap-2 min-w-0">
        <select
          value={paletteGroup}
          onChange={(e) => onSelectPaletteGroup(e.target.value)}
          title="Ziel-Gruppe für Farb-Paletten (Tasten 1–8)"
          className="h-6 rounded border border-zinc-800 bg-zinc-900 px-1.5 text-[10px] font-medium text-zinc-300 outline-none hover:border-zinc-700 focus:border-amber-500/60 cursor-pointer"
        >
          <option value="__all__">Alle ({patch.length})</option>
          {quickGroups.map((g) => (
            <option key={g.id} value={g.id}>
              {g.label} ({g.count})
            </option>
          ))}
        </select>

        <div className="flex items-center gap-1">
          {COLOR_PALETTES.map((p) => (
            <button
              key={p.key}
              type="button"
              onClick={() => onApplyPalette(p.rgb)}
              title={`${p.name} (Taste ${p.key})`}
              className="group relative flex h-6 w-6 items-center justify-center rounded border border-zinc-700/80 transition-transform hover:scale-105 active:scale-95 cursor-pointer"
              style={{ backgroundColor: p.hex }}
            >
              <span className="font-mono text-[9px] font-bold text-zinc-950/70 drop-shadow-[0_0_2px_rgba(255,255,255,0.65)]">
                {p.key}
              </span>
            </button>
          ))}
        </div>
      </div>

      {/* Right: Momentary Flash & Safety Buttons (F1-F5) */}
      <div className="flex items-center gap-1.5">
        {/* F1 Strobe Momentary */}
        <button
          type="button"
          onPointerDown={() => onFlashChange("strobeFlash", true)}
          onPointerUp={() => onFlashChange("strobeFlash", false)}
          onPointerLeave={() => {
            if (performance.strobeFlash) onFlashChange("strobeFlash", false);
          }}
          onPointerCancel={() => onFlashChange("strobeFlash", false)}
          title="Strobe Flash – gedrückt halten (F1)"
          className={`inline-flex h-6 select-none items-center gap-1 rounded border px-2 text-[10px] font-medium transition-colors cursor-pointer ${
            performance.strobeFlash
              ? "border-cyan-400 bg-cyan-400/25 text-cyan-200 shadow-[0_0_10px_rgba(34,211,238,0.35)]"
              : "border-zinc-800 bg-zinc-900 text-zinc-300 hover:border-zinc-700 hover:bg-zinc-800"
          }`}
        >
          <Zap className="h-3 w-3" />
          <span>Strobe</span>
          <kbd className="ml-0.5 rounded bg-zinc-950/80 px-1 font-mono text-[9px] text-zinc-500">
            F1
          </kbd>
        </button>

        {/* F2 Blinder Momentary */}
        <button
          type="button"
          onPointerDown={() => onFlashChange("blinderFlash", true)}
          onPointerUp={() => onFlashChange("blinderFlash", false)}
          onPointerLeave={() => {
            if (performance.blinderFlash) onFlashChange("blinderFlash", false);
          }}
          onPointerCancel={() => onFlashChange("blinderFlash", false)}
          title="Warmweiß Blinder – gedrückt halten (F2)"
          className={`inline-flex h-6 select-none items-center gap-1 rounded border px-2 text-[10px] font-medium transition-colors cursor-pointer ${
            performance.blinderFlash
              ? "border-amber-400 bg-amber-400/25 text-amber-200 shadow-[0_0_10px_rgba(251,191,36,0.35)]"
              : "border-zinc-800 bg-zinc-900 text-zinc-300 hover:border-zinc-700 hover:bg-zinc-800"
          }`}
        >
          <Flame className="h-3 w-3" />
          <span>Blinder</span>
          <kbd className="ml-0.5 rounded bg-zinc-950/80 px-1 font-mono text-[9px] text-zinc-500">
            F2
          </kbd>
        </button>

        {/* F3 White Hit Momentary */}
        <button
          type="button"
          onPointerDown={() => onFlashChange("whiteFlash", true)}
          onPointerUp={() => onFlashChange("whiteFlash", false)}
          onPointerLeave={() => {
            if (performance.whiteFlash) onFlashChange("whiteFlash", false);
          }}
          onPointerCancel={() => onFlashChange("whiteFlash", false)}
          title="White Hit – gedrückt halten (F3)"
          className={`inline-flex h-6 select-none items-center gap-1 rounded border px-2 text-[10px] font-medium transition-colors cursor-pointer ${
            performance.whiteFlash
              ? "border-white bg-white/25 text-white shadow-[0_0_10px_rgba(255,255,255,0.35)]"
              : "border-zinc-800 bg-zinc-900 text-zinc-300 hover:border-zinc-700 hover:bg-zinc-800"
          }`}
        >
          <Sun className="h-3 w-3" />
          <span className="hidden xl:inline">White</span>
          <kbd className="ml-0.5 rounded bg-zinc-950/80 px-1 font-mono text-[9px] text-zinc-500">
            F3
          </kbd>
        </button>

        <div className="mx-0.5 h-4 w-px bg-zinc-800" />

        {/* F4 Laser Safety Kill (Toggle) */}
        <button
          type="button"
          onClick={() => onTogglePerformance("laserKill")}
          title="Laser-Safety: Schaltet alle Laser sofort aus (F4)"
          className={`inline-flex h-6 select-none items-center gap-1 rounded border px-2 text-[10px] font-medium transition-colors cursor-pointer ${
            performance.laserKill
              ? "border-red-500/70 bg-red-500/20 text-red-300"
              : "border-zinc-800 bg-zinc-900 text-zinc-400 hover:border-zinc-700 hover:text-zinc-200"
          }`}
        >
          <ShieldOff className="h-3 w-3" />
          <span>Laser Aus</span>
          <kbd className="ml-0.5 rounded bg-zinc-950/80 px-1 font-mono text-[9px] text-zinc-500">
            F4
          </kbd>
        </button>

        {/* F5 Freeze Motion (Toggle) */}
        <button
          type="button"
          onClick={() => onTogglePerformance("freeze")}
          title="Freeze: Friert Beat-Clock & Bewegung ein (F5)"
          className={`inline-flex h-6 select-none items-center gap-1 rounded border px-2 text-[10px] font-medium transition-colors cursor-pointer ${
            performance.freeze
              ? "border-cyan-500/60 bg-cyan-500/20 text-cyan-200"
              : "border-zinc-800 bg-zinc-900 text-zinc-400 hover:border-zinc-700 hover:text-zinc-200"
          }`}
        >
          <Snowflake className="h-3 w-3" />
          <span className="hidden lg:inline">Freeze</span>
          <kbd className="ml-0.5 rounded bg-zinc-950/80 px-1 font-mono text-[9px] text-zinc-500">
            F5
          </kbd>
        </button>
      </div>
    </div>
  );
}
