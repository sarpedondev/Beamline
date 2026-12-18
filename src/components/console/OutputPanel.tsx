import { Radio, RefreshCw } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { api } from "../../lib/tauri";
import type {
  FixtureProfile,
  OutputConfig,
  OutputProtocol,
  PatchEntry,
  SerialPortSummary,
} from "../../types/beamline";
import { Button } from "../ui/button";
import { Input } from "../ui/input";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "../ui/select";
import { Switch } from "../ui/switch";
import { DmxTester } from "./DmxTester";

interface OutputPanelProps {
  config: OutputConfig;
  lastError: string | null;
  projectDir: string;
  onUpdateConfig: (next: OutputConfig) => void;
  patch: PatchEntry[];
  fixtures: FixtureProfile[];
  blackout: boolean;
}

export function OutputPanel({
  config,
  lastError,
  projectDir,
  onUpdateConfig,
  patch,
  fixtures,
  blackout,
}: OutputPanelProps) {
  const [serialPorts, setSerialPorts] = useState<SerialPortSummary[]>([]);
  const [scanning, setScanning] = useState(false);
  const isOpenDmx = config.protocol === "openDmx";

  const refreshSerialPorts = useCallback(async () => {
    setScanning(true);
    try {
      const ports = await api.listSerialPorts();
      setSerialPorts(ports);
      return ports;
    } catch {
      setSerialPorts([]);
      return [];
    } finally {
      setScanning(false);
    }
  }, []);

  useEffect(() => {
    if (isOpenDmx) void refreshSerialPorts();
  }, [isOpenDmx, refreshSerialPorts]);

  const handleProtocolChange = async (protocol: OutputProtocol) => {
    if (protocol === "openDmx") {
      let serialPort = config.serialPort;
      if (!serialPort) {
        const ports = await refreshSerialPorts();
        serialPort = (ports.find((p) => p.isFtdi) ?? ports[0])?.name ?? "";
      }
      onUpdateConfig({ ...config, protocol, serialPort });
      return;
    }
    const defaultPort = protocol === "artNet" ? 6454 : protocol === "sacn" ? 5568 : 0;
    onUpdateConfig({ ...config, protocol, port: defaultPort });
  };

  // Keep a configured-but-unplugged port selectable so the choice stays visible.
  const portOptions =
    config.serialPort && !serialPorts.some((p) => p.name === config.serialPort)
      ? [
          { name: config.serialPort, description: "nicht gefunden", isFtdi: false },
          ...serialPorts,
        ]
      : serialPorts;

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
            onValueChange={(v) => void handleProtocolChange(v as OutputProtocol)}
          >
            <SelectTrigger>
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              <SelectItem value="openDmx">USB-DMX-Kabel (FTDI / Open DMX)</SelectItem>
              <SelectItem value="sacn">sACN / E1.31 (empfohlen für OLA)</SelectItem>
              <SelectItem value="artNet">Art-Net 4 (UDP 6454)</SelectItem>
              <SelectItem value="none">Aus (nur 3D-Visualizer)</SelectItem>
            </SelectContent>
          </Select>
        </label>

        {isOpenDmx ? (
          <div className="grid grid-cols-3 gap-2">
            <div className="col-span-2 space-y-1">
              <span className="text-[10px] text-zinc-500">Serieller Port</span>
              <div className="flex gap-1.5">
                <Select
                  value={config.serialPort || undefined}
                  onValueChange={(serialPort) => onUpdateConfig({ ...config, serialPort })}
                >
                  <SelectTrigger>
                    <SelectValue
                      placeholder={scanning ? "Suche…" : "Kein USB-DMX-Kabel gefunden"}
                    />
                  </SelectTrigger>
                  <SelectContent>
                    {portOptions.map((p) => (
                      <SelectItem key={p.name} value={p.name}>
                        {p.name}
                        {p.description ? ` · ${p.description}` : ""}
                        {p.isFtdi ? " (FTDI)" : ""}
                      </SelectItem>
                    ))}
                  </SelectContent>
                </Select>
                <Button
                  size="icon"
                  variant="ghost"
                  title="Ports neu suchen"
                  disabled={scanning}
                  onClick={() => void refreshSerialPorts()}
                >
                  <RefreshCw className={`h-3.5 w-3.5 ${scanning ? "animate-spin" : ""}`} />
                </Button>
              </div>
            </div>
            <label className="space-y-1">
              <span className="text-[10px] text-zinc-500">Universe</span>
              <Input
                type="number"
                min={1}
                value={config.universe}
                onChange={(e) =>
                  onUpdateConfig({ ...config, universe: Math.max(1, Number(e.target.value) || 1) })
                }
              />
            </label>
          </div>
        ) : (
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
        )}

        {lastError && (
          <div className="rounded border border-red-500/40 bg-red-500/10 px-2.5 py-1.5 text-[11px] text-red-300">
            {lastError}
          </div>
        )}

        {isOpenDmx ? (
          <p className="text-[10px] leading-relaxed text-zinc-500">
            Steuert ein günstiges FTDI-USB-DMX-Kabel direkt an (~40 Hz, ein Universe), ohne OLA.
            Unter Windows erscheint das Kabel als COM-Port (FTDI-VCP-Treiber), unter Linux als{" "}
            <code className="text-zinc-400">/dev/ttyUSB0</code>. Andere Programme (z. B. OLA)
            dürfen das Kabel nicht gleichzeitig benutzen.
          </p>
        ) : (
          <p className="text-[10px] leading-relaxed text-zinc-500">
            Sendet 44 Hz DMX-Frames per UDP an OLA (<code className="text-zinc-400">127.0.0.1</code>)
            oder direkt an ein Art-Net/sACN-Interface im Netzwerk.
          </p>
        )}
      </div>

      <DmxTester patch={patch} fixtures={fixtures} blackout={blackout} />

      <div className="space-y-1 rounded-md border border-zinc-800/80 bg-zinc-900/40 p-3">
        <div className="text-[10px] font-medium uppercase tracking-wider text-zinc-500">
          Projektordner (JSON)
        </div>
        <div className="break-all font-mono text-[10px] text-zinc-400">{projectDir}</div>
      </div>
    </div>
  );
}
