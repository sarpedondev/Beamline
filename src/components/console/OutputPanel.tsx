import { Radio } from "lucide-react";
import type { OutputConfig, OutputProtocol } from "../../types/beamline";
import { Input } from "../ui/input";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "../ui/select";
import { Switch } from "../ui/switch";

interface OutputPanelProps {
  config: OutputConfig;
  lastError: string | null;
  projectDir: string;
  onUpdateConfig: (next: OutputConfig) => void;
}

export function OutputPanel({
  config,
  lastError,
  projectDir,
  onUpdateConfig,
}: OutputPanelProps) {
  const handleProtocolChange = (protocol: OutputProtocol) => {
    const defaultPort = protocol === "artNet" ? 6454 : protocol === "sacn" ? 5568 : 0;
    onUpdateConfig({ ...config, protocol, port: defaultPort });
  };

  return (
    <div className="space-y-4">
      <div className="space-y-3 rounded-md border border-zinc-800/80 bg-zinc-900/40 p-3">
        <div className="flex items-center justify-between">
          <div className="flex items-center gap-2">
            <Radio
              className={`h-3.5 w-3.5 ${
                config.enabled && config.protocol !== "none"
                  ? "text-emerald-400"
                  : "text-zinc-500"
              }`}
            />
            <span className="text-xs font-medium text-zinc-200">DMX-Ausgabe</span>
          </div>
          <Switch
            checked={config.enabled}
            onCheckedChange={(enabled) => onUpdateConfig({ ...config, enabled })}
          />
        </div>

        <label className="block space-y-1">
          <span className="text-[10px] text-zinc-500">Protokoll</span>
          <Select
            value={config.protocol}
            onValueChange={(v) => handleProtocolChange(v as OutputProtocol)}
          >
            <SelectTrigger>
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              <SelectItem value="sacn">sACN / E1.31 (empfohlen für OLA)</SelectItem>
              <SelectItem value="artNet">Art-Net 4 (UDP 6454)</SelectItem>
              <SelectItem value="none">Aus (nur 3D-Visualizer)</SelectItem>
            </SelectContent>
          </Select>
        </label>

        <div className="grid grid-cols-3 gap-2">
          <label className="col-span-2 space-y-1">
            <span className="text-[10px] text-zinc-500">Ziel-Host (z. B. OLA)</span>
            <Input
              value={config.targetHost}
              onChange={(e) => onUpdateConfig({ ...config, targetHost: e.target.value })}
              placeholder="127.0.0.1"
            />
          </label>
          <label className="space-y-1">
            <span className="text-[10px] text-zinc-500">Port</span>
            <Input
              type="number"
              value={config.port}
              onChange={(e) =>
                onUpdateConfig({ ...config, port: Number(e.target.value) || 0 })
              }
            />
          </label>
        </div>

        {lastError && (
          <div className="rounded border border-red-500/40 bg-red-500/10 px-2.5 py-1.5 text-[11px] text-red-300">
            {lastError}
          </div>
        )}

        <p className="text-[10px] leading-relaxed text-zinc-500">
          Sendet 44 Hz DMX-Frames per UDP an OLA (<code className="text-zinc-400">127.0.0.1</code>)
          oder direkt an ein Art-Net/sACN-Interface im Netzwerk.
        </p>
      </div>

      <div className="space-y-1 rounded-md border border-zinc-800/80 bg-zinc-900/40 p-3">
        <div className="text-[10px] font-medium uppercase tracking-wider text-zinc-500">
          Projektordner (JSON)
        </div>
        <div className="break-all font-mono text-[10px] text-zinc-400">{projectDir}</div>
      </div>
    </div>
  );
}
