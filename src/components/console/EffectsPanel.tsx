import type { EffectLayer, MibConfig, ShowPhase } from "../../types/beamline";
import { Button } from "../ui/button";
import { Slider } from "../ui/slider";
import { Switch } from "../ui/switch";

interface EffectsPanelProps {
  effects: EffectLayer[];
  shows: ShowPhase[];
  activePhaseId: string | null;
  mib: MibConfig;
  onUpdateEffect: (effect: EffectLayer) => void;
  onSelectPhase: (phaseId: string | null) => void;
  onUpdateMib: (mib: MibConfig) => void;
}

export function EffectsPanel({
  effects,
  shows,
  activePhaseId,
  mib,
  onUpdateEffect,
  onSelectPhase,
  onUpdateMib,
}: EffectsPanelProps) {
  return (
    <div className="space-y-4">
      {/* Show Phases */}
      <div className="space-y-2 rounded-md border border-zinc-800/80 bg-zinc-900/40 p-3">
        <div className="text-[11px] font-medium text-zinc-400">Show-Phase</div>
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

      {/* Composable Abstract Effect Layers */}
      <div className="space-y-2">
        <div className="text-[11px] font-medium text-zinc-400">Effekt-Layer</div>
        {effects.map((fx) => {
          const isMotion = fx.kind === "panTiltCircle" || fx.kind === "panTiltFigure8";
          const isStrobe = fx.kind === "strobe";
          const sizeMax = isMotion ? 90 : isStrobe ? 20 : 1;
          const sizeStep = isMotion ? 1 : isStrobe ? 0.5 : 0.05;
          const sizeLabel = isMotion
            ? `${fx.size.toFixed(0)}°`
            : isStrobe
              ? `${fx.size.toFixed(1)} Hz`
              : `${Math.round(fx.size * 100)}%`;

          return (
            <div
              key={fx.id}
              className="space-y-2.5 rounded-md border border-zinc-800/80 bg-zinc-900/40 p-3"
            >
              <div className="flex items-center justify-between">
                <span className="text-xs font-medium text-zinc-200">{fx.name}</span>
                <Switch
                  checked={fx.enabled}
                  onCheckedChange={(enabled) => onUpdateEffect({ ...fx, enabled })}
                />
              </div>

              {fx.enabled && (
                <div className="space-y-2 pt-1 border-t border-zinc-800/60">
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
              )}
            </div>
          );
        })}
      </div>
    </div>
  );
}
