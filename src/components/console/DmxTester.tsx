import { useEffect, useMemo, useState } from "react";
import { FlaskConical, RotateCcw } from "lucide-react";
import { api } from "../../lib/tauri";
import type { FixtureProfile, PatchEntry } from "../../types/beamline";
import { Button } from "../ui/button";
import { Input } from "../ui/input";
import { Slider } from "../ui/slider";
import { Switch } from "../ui/switch";

const UNIVERSE = 1;
const MAX_CHANNELS = 48;

/** Kept across tab switches; the tester itself always starts switched off. */
const memory = {
  start: 1,
  count: 16,
  blackoutOthers: false,
  values: new Array<number>(512).fill(0),
};

interface DmxTesterProps {
  patch: PatchEntry[];
  fixtures: FixtureProfile[];
  blackout: boolean;
}

interface Occupant {
  fixtureName: string;
  channelName: string | null;
}

function clamp(value: number, min: number, max: number) {
  return Math.min(max, Math.max(min, value));
}

/**
 * Raw DMX channel tester: drives `count` channels from `start` directly,
 * bypassing the show logic, to find out what an unknown fixture does.
 * Active only while this panel is mounted (i.e. the Output tab is open).
 */
export function DmxTester({ patch, fixtures, blackout }: DmxTesterProps) {
  const [active, setActive] = useState(false);
  const [start, setStart] = useState(memory.start);
  const [count, setCount] = useState(memory.count);
  const [blackoutOthers, setBlackoutOthers] = useState(memory.blackoutOthers);
  const [values, setValues] = useState<number[]>(memory.values);
  const [error, setError] = useState<string | null>(null);

  const visibleCount = Math.min(count, 513 - start);

  useEffect(() => {
    memory.start = start;
    memory.count = count;
    memory.blackoutOthers = blackoutOthers;
    memory.values = values;
  }, [start, count, blackoutOthers, values]);

  // Push the current window to the engine whenever something changes.
  useEffect(() => {
    const request = active
      ? api.setDmxTest({
          universe: UNIVERSE,
          startAddress: start,
          values: values.slice(start - 1, start - 1 + visibleCount),
          blackoutOthers,
        })
      : api.setDmxTest(null);
    request.then(() => setError(null)).catch((err) => setError(String(err)));
  }, [active, start, visibleCount, values, blackoutOthers]);

  // Leaving the tab (unmount) always hands the channels back to the show.
  useEffect(
    () => () => {
      void api.setDmxTest(null);
    },
    [],
  );

  /** Which patched fixture (and which of its channels) sits on each address. */
  const occupants = useMemo(() => {
    const map = new Map<number, Occupant>();
    for (const entry of patch) {
      if (entry.universe !== UNIVERSE) continue;
      const profile = fixtures.find((f) => f.id === entry.fixtureId);
      const mode = profile?.modes.find((m) => m.name === entry.modeName);
      if (!mode) continue;
      for (let offset = 0; offset < mode.channelCount; offset++) {
        const coarse = mode.channels.find((c) => c.offset === offset);
        const fine = mode.channels.find((c) => c.fineOffset === offset);
        map.set(entry.address + offset, {
          fixtureName: entry.name,
          channelName: coarse ? coarse.name : fine ? `${fine.name} (fein)` : null,
        });
      }
    }
    return map;
  }, [patch, fixtures]);

  const patchedChoices = useMemo(
    () =>
      patch
        .filter((p) => p.universe === UNIVERSE)
        .map((p) => {
          const mode = fixtures
            .find((f) => f.id === p.fixtureId)
            ?.modes.find((m) => m.name === p.modeName);
          return { entry: p, channelCount: mode?.channelCount ?? 8 };
        })
        .sort((a, b) => a.entry.address - b.entry.address),
    [patch, fixtures],
  );

  const setValue = (address: number, value: number) => {
    setValues((prev) => {
      const next = prev.slice();
      next[address - 1] = clamp(Math.round(value), 0, 255);
      return next;
    });
  };

  const zeroWindow = () => {
    setValues((prev) => {
      const next = prev.slice();
      for (let i = 0; i < visibleCount; i++) next[start - 1 + i] = 0;
      return next;
    });
  };

  const jumpToFixture = (patchId: string) => {
    const choice = patchedChoices.find((c) => c.entry.id === patchId);
    if (!choice) return;
    setStart(clamp(choice.entry.address, 1, 512));
    setCount(clamp(choice.channelCount, 1, MAX_CHANNELS));
  };

  return (
    <div className="space-y-3 rounded-md border border-zinc-800/80 bg-zinc-900/40 p-3">
      <div className="flex items-center justify-between">
        <div className="flex items-center gap-2">
          <FlaskConical
            className={`h-3.5 w-3.5 ${active ? "text-amber-400" : "text-zinc-500"}`}
          />
          <span className="text-xs font-medium text-zinc-200">DMX-Tester</span>
          {active && (
            <span className="rounded bg-amber-500/15 px-1.5 py-0.5 text-[10px] font-medium text-amber-300">
              Aktiv
            </span>
          )}
        </div>
        <Switch checked={active} onCheckedChange={setActive} />
      </div>

      <p className="text-[10px] leading-relaxed text-zinc-500">
        Steuert Kanäle direkt, an der Show vorbei. Am Gerät eine Startadresse einstellen, hier
        dieselbe eintragen und die Regler einzeln hochziehen. Der erste Kanal, bei dem das Gerät
        nicht mehr reagiert, zeigt seine Kanalanzahl. Nur aktiv, solange der Output-Tab offen ist.
      </p>

      <div className="grid grid-cols-2 gap-2">
        <label className="space-y-1">
          <span className="text-[10px] text-zinc-500">Startadresse</span>
          <Input
            type="number"
            min={1}
            max={512}
            value={start}
            onChange={(e) => setStart(clamp(Number(e.target.value) || 1, 1, 512))}
          />
        </label>
        <label className="space-y-1">
          <span className="text-[10px] text-zinc-500">Kanäle</span>
          <Input
            type="number"
            min={1}
            max={MAX_CHANNELS}
            value={count}
            onChange={(e) => setCount(clamp(Number(e.target.value) || 1, 1, MAX_CHANNELS))}
          />
        </label>
      </div>

      <div className="flex items-center gap-2">
        <select
          value=""
          onChange={(e) => jumpToFixture(e.target.value)}
          className="h-7 min-w-0 flex-1 rounded-md border border-zinc-800 bg-zinc-900 px-2 text-xs text-zinc-300 focus:border-zinc-600 focus:outline-none"
        >
          <option value="" disabled>
            Zu Gerät aus dem Patch springen…
          </option>
          {patchedChoices.map(({ entry, channelCount }) => (
            <option key={entry.id} value={entry.id}>
              {entry.name} · {entry.address}–{entry.address + channelCount - 1}
            </option>
          ))}
        </select>
        <Button size="xs" variant="ghost" onClick={zeroWindow} title="Alle Regler auf 0">
          <RotateCcw className="h-3 w-3" />
          Alle 0
        </Button>
      </div>

      <label className="flex items-center justify-between gap-2">
        <span className="text-[11px] text-zinc-400">Alle anderen Kanäle dunkel</span>
        <Switch checked={blackoutOthers} onCheckedChange={setBlackoutOthers} />
      </label>

      {active && blackout && (
        <div className="rounded border border-amber-500/40 bg-amber-500/10 px-2.5 py-1.5 text-[11px] text-amber-300">
          Blackout ist an und hat Vorrang. Ausschalten, damit die Testwerte rausgehen.
        </div>
      )}
      {error && (
        <div className="rounded border border-red-500/40 bg-red-500/10 px-2.5 py-1.5 text-[11px] text-red-300">
          {error}
        </div>
      )}

      <div className="space-y-1">
        {Array.from({ length: visibleCount }, (_, i) => {
          const address = start + i;
          const value = values[address - 1] ?? 0;
          const occupant = occupants.get(address);
          return (
            <div
              key={address}
              className="grid grid-cols-[56px_1fr_48px] items-center gap-2 rounded px-1 py-0.5 hover:bg-zinc-900"
            >
              <div className="min-w-0 leading-tight">
                <div className="text-[11px] font-medium text-zinc-200 tabular-nums">
                  Kanal {i + 1}
                </div>
                <div className="font-mono text-[9px] text-zinc-500">DMX {address}</div>
              </div>
              <div className="min-w-0">
                <Slider
                  accent={active ? "amber" : "zinc"}
                  min={0}
                  max={255}
                  step={1}
                  value={[value]}
                  onValueChange={([v]) => setValue(address, v)}
                />
                <div
                  className="truncate text-[9px] text-zinc-500"
                  title={
                    occupant
                      ? `${occupant.fixtureName} · ${occupant.channelName ?? "unbelegt"}`
                      : "Kein Gerät im Patch"
                  }
                >
                  {occupant
                    ? `${occupant.fixtureName} · ${occupant.channelName ?? "unbelegt"}`
                    : "frei"}
                </div>
              </div>
              <Input
                type="number"
                min={0}
                max={255}
                value={value}
                onChange={(e) => setValue(address, Number(e.target.value) || 0)}
                className="h-6 px-1.5 text-right text-[11px]"
              />
            </div>
          );
        })}
      </div>

      <p className="text-[10px] leading-relaxed text-zinc-500">
        Geht auch durch den MEGA BLACKOUT (dann ist alles andere dunkel). Normaler Blackout und
        Laser-Kill haben Vorrang. Vorsicht bei Laser-Kanälen.
      </p>
    </div>
  );
}
