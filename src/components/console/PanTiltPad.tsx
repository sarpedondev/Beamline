import { useCallback, useRef } from "react";
import { RotateCcw } from "lucide-react";
import { Button } from "../ui/button";

interface PanTiltPadProps {
  panDeg: number;
  tiltDeg: number;
  panRangeDeg: number;
  tiltRangeDeg: number;
  homeTiltDeg?: number;
  onChange: (panDeg: number, tiltDeg: number) => void;
}

export function PanTiltPad({
  panDeg,
  tiltDeg,
  panRangeDeg,
  tiltRangeDeg,
  homeTiltDeg = -35,
  onChange,
}: PanTiltPadProps) {
  const padRef = useRef<HTMLDivElement | null>(null);
  const draggingRef = useRef(false);

  const halfPan = Math.max(panRangeDeg * 0.5, 1);
  const halfTilt = Math.max(tiltRangeDeg * 0.5, 1);

  const updateFromPointer = useCallback(
    (clientX: number, clientY: number) => {
      const el = padRef.current;
      if (!el) return;
      const rect = el.getBoundingClientRect();
      const nx = Math.min(1, Math.max(0, (clientX - rect.left) / rect.width));
      const ny = Math.min(1, Math.max(0, (clientY - rect.top) / rect.height));
      const nextPan = (nx * 2 - 1) * halfPan;
      const nextTilt = (1 - ny * 2) * halfTilt;
      onChange(Math.round(nextPan * 10) / 10, Math.round(nextTilt * 10) / 10);
    },
    [halfPan, halfTilt, onChange],
  );

  const dotX = ((panDeg / halfPan) * 0.5 + 0.5) * 100;
  const dotY = (0.5 - (tiltDeg / halfTilt) * 0.5) * 100;

  return (
    <div className="space-y-2">
      <div className="flex items-center justify-between">
        <span className="text-[11px] font-medium text-zinc-400">Pan / Tilt</span>
        <div className="flex items-center gap-2">
          <span className="font-mono text-[10px] text-zinc-400 tabular-nums">
            P {panDeg.toFixed(0)}° · T {tiltDeg.toFixed(0)}°
          </span>
          <Button
            size="xs"
            variant="ghost"
            title="Zentrieren"
            onClick={() => onChange(0, homeTiltDeg)}
            className="h-5 px-1.5 text-[10px]"
          >
            <RotateCcw className="h-2.5 w-2.5" />
            Home
          </Button>
        </div>
      </div>

      <div
        ref={padRef}
        onPointerDown={(e) => {
          draggingRef.current = true;
          e.currentTarget.setPointerCapture(e.pointerId);
          updateFromPointer(e.clientX, e.clientY);
        }}
        onPointerMove={(e) => {
          if (!draggingRef.current) return;
          updateFromPointer(e.clientX, e.clientY);
        }}
        onPointerUp={(e) => {
          draggingRef.current = false;
          e.currentTarget.releasePointerCapture(e.pointerId);
        }}
        className="relative h-36 w-full cursor-crosshair overflow-hidden rounded-md border border-zinc-800 bg-zinc-950"
      >
        {/* Crosshair */}
        <div className="pointer-events-none absolute inset-x-0 top-1/2 h-px bg-zinc-800/80" />
        <div className="pointer-events-none absolute inset-y-0 left-1/2 w-px bg-zinc-800/80" />
        {/* Guide circle */}
        <div className="pointer-events-none absolute left-1/2 top-1/2 h-20 w-20 -translate-x-1/2 -translate-y-1/2 rounded-full border border-zinc-800/50" />

        {/* Active reticle */}
        <div
          className="pointer-events-none absolute h-3.5 w-3.5 -translate-x-1/2 -translate-y-1/2 rounded-full border-2 border-amber-400 bg-amber-400/25 shadow-[0_0_12px_rgba(245,158,11,0.5)]"
          style={{
            left: `${Math.min(100, Math.max(0, dotX))}%`,
            top: `${Math.min(100, Math.max(0, dotY))}%`,
          }}
        />
      </div>
    </div>
  );
}
