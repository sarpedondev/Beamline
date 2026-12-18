import { useCallback, useEffect, useRef, useState } from "react";
import * as Dialog from "@radix-ui/react-dialog";
import {
  Archive,
  ArchiveRestore,
  Check,
  ChevronDown,
  Copy,
  Download,
  FolderCog,
  FolderOpen,
  Plus,
  RotateCcw,
  Trash2,
  Upload,
  X,
} from "lucide-react";
import type { EngineSnapshot, ProjectSummary, ProjectTemplate } from "../../types/beamline";
import { api } from "../../lib/tauri";
import { Button } from "../ui/button";

interface ProjectManagerDialogProps {
  snapshot: EngineSnapshot;
  onProjectChange: (next: EngineSnapshot) => void;
}

export function ProjectManagerDialog({
  snapshot,
  onProjectChange,
}: ProjectManagerDialogProps) {
  const [open, setOpen] = useState(false);
  const [projects, setProjects] = useState<ProjectSummary[]>([]);
  const [renameDraft, setRenameDraft] = useState(snapshot.project.meta.name);
  const [newName, setNewName] = useState("");
  const [newTemplate, setNewTemplate] = useState<ProjectTemplate>("default_rig");
  const [confirmDeleteDir, setConfirmDeleteDir] = useState<string | null>(null);
  const [statusMsg, setStatusMsg] = useState<string | null>(null);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const fileInputRef = useRef<HTMLInputElement | null>(null);
  const backupInputRef = useRef<HTMLInputElement | null>(null);
  const statusTimerRef = useRef<number | null>(null);

  const refreshProjects = useCallback(async () => {
    try {
      const list = await api.listProjects();
      setProjects(list);
    } catch (err) {
      setErrorMsg(String(err));
    }
  }, []);

  useEffect(() => {
    if (open) {
      setRenameDraft(snapshot.project.meta.name);
      setConfirmDeleteDir(null);
      setErrorMsg(null);
      refreshProjects();
    }
  }, [open, snapshot.project.meta.name, refreshProjects]);

  useEffect(
    () => () => {
      if (statusTimerRef.current !== null) window.clearTimeout(statusTimerRef.current);
    },
    [],
  );

  /** Shows a success message; `durationMs: null` keeps it until the next message. */
  const flashStatus = (msg: string, durationMs: number | null = 2400) => {
    if (statusTimerRef.current !== null) {
      window.clearTimeout(statusTimerRef.current);
      statusTimerRef.current = null;
    }
    setErrorMsg(null);
    setStatusMsg(msg);
    if (durationMs !== null) {
      statusTimerRef.current = window.setTimeout(() => {
        setStatusMsg(null);
        statusTimerRef.current = null;
      }, durationMs);
    }
  };

  const handleRename = async (e: React.FormEvent) => {
    e.preventDefault();
    const trimmed = renameDraft.trim();
    if (!trimmed || trimmed === snapshot.project.meta.name) return;
    try {
      const next = await api.renameProject(trimmed);
      onProjectChange(next);
      await refreshProjects();
      flashStatus("Projekt umbenannt");
    } catch (err) {
      setErrorMsg(String(err));
    }
  };

  const handleCreate = async (e: React.FormEvent) => {
    e.preventDefault();
    const name = newName.trim() || "Neue Venue";
    try {
      const next = await api.createProject(name, newTemplate);
      onProjectChange(next);
      setNewName("");
      await refreshProjects();
      flashStatus(`„${next.project.meta.name}“ erstellt`);
    } catch (err) {
      setErrorMsg(String(err));
    }
  };

  const handleDuplicate = async () => {
    try {
      const next = await api.createProject(`${snapshot.project.meta.name} Kopie`, "duplicate");
      onProjectChange(next);
      await refreshProjects();
      flashStatus(`Dupliziert als „${next.project.meta.name}“`);
    } catch (err) {
      setErrorMsg(String(err));
    }
  };

  const handleSwitch = async (dir: string) => {
    try {
      const next = await api.loadProject(dir);
      onProjectChange(next);
      setConfirmDeleteDir(null);
      await refreshProjects();
      flashStatus(`„${next.project.meta.name}“ geladen`);
    } catch (err) {
      setErrorMsg(String(err));
    }
  };

  const handleDelete = async (dir: string) => {
    if (confirmDeleteDir !== dir) {
      setConfirmDeleteDir(dir);
      return;
    }
    try {
      const nextList = await api.deleteProject(dir);
      setProjects(nextList);
      setConfirmDeleteDir(null);
      flashStatus("Projekt gelöscht");
    } catch (err) {
      setErrorMsg(String(err));
    }
  };

  const handleExport = async () => {
    try {
      const result = await api.exportProjectFile();
      flashStatus(`Projekt exportiert: ${result.path}`, null);
    } catch (err) {
      setErrorMsg(`Export fehlgeschlagen: ${String(err)}`);
    }
  };

  const handleExportBackup = async () => {
    try {
      const result = await api.exportBackup();
      const summary = `${result.projectCount} Projekt(e), ${result.fixtureCount} eigene Fixture-Profil(e) und Einstellungen gesichert: ${result.path}`;
      if (result.warnings.length > 0) {
        setStatusMsg(null);
        setErrorMsg(`${summary}\nAchtung: ${result.warnings.join(" · ")}`);
      } else {
        flashStatus(summary, null);
      }
    } catch (err) {
      setErrorMsg(`Backup fehlgeschlagen: ${String(err)}`);
    }
  };

  const handleImportBackupFile = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    e.target.value = "";
    if (!file) return;
    const ok = window.confirm(
      "Backup importieren?\n\n" +
        "• Projekte aus dem Backup werden hinzugefügt, vorhandene bleiben erhalten.\n" +
        "• Fixture-Profile aus dem Backup ersetzen gleichnamige Profile auf diesem Rechner.\n" +
        "• DMX-Ausgabe-Einstellungen werden übernommen (Ausgabe bleibt aus), außer die Ausgabe läuft gerade.\n" +
        "• Nicht gespeicherte Änderungen am aktuellen Projekt gehen verloren.",
    );
    if (!ok) return;
    try {
      const text = await file.text();
      const result = await api.importBackup(text);
      onProjectChange(result.snapshot);
      await refreshProjects();
      const parts = [
        `${result.projectsImported} Projekt(e) importiert`,
        result.projectsUnchanged > 0 ? `${result.projectsUnchanged} schon vorhanden` : null,
        `${result.fixturesImported} Fixture-Profil(e) übernommen`,
      ].filter(Boolean);
      const outputNote = result.outputSettingsApplied
        ? "DMX-Ausgabe im Output-Tab prüfen und einschalten."
        : "DMX-Ausgabe lief weiter, ihre Einstellungen wurden nicht verändert.";
      const summary = `${parts.join(", ")}. Aktiv: „${result.snapshot.project.meta.name}“. ${outputNote}`;
      if (result.warnings.length > 0) {
        setStatusMsg(null);
        setErrorMsg(`${summary}\nAchtung: ${result.warnings.join(" · ")}`);
      } else {
        flashStatus(summary, null);
      }
    } catch (err) {
      setErrorMsg(`Backup-Import fehlgeschlagen: ${String(err)}`);
    }
  };

  const handleOpenDataDir = async () => {
    try {
      const dir = await api.openDataDir();
      flashStatus(`Datenordner: ${dir}`, null);
    } catch (err) {
      setErrorMsg(`Datenordner konnte nicht geöffnet werden: ${String(err)}`);
    }
  };

  const handleImportFile = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    e.target.value = "";
    if (!file) return;
    try {
      const text = await file.text();
      const next = await api.importProjectJson(text);
      onProjectChange(next);
      await refreshProjects();
      flashStatus(`„${next.project.meta.name}“ importiert`);
    } catch (err) {
      setErrorMsg(`Import fehlgeschlagen: ${String(err)}`);
    }
  };

  const handleResetDefault = async () => {
    try {
      const next = await api.resetDefaultProject();
      onProjectChange(next);
      await refreshProjects();
      flashStatus("Standard-Rig wiederhergestellt");
    } catch (err) {
      setErrorMsg(String(err));
    }
  };

  return (
    <Dialog.Root open={open} onOpenChange={setOpen}>
      <Dialog.Trigger asChild>
        <button
          type="button"
          title={`Projekt wechseln oder verwalten (${snapshot.projectDir})`}
          className="flex min-w-0 max-w-[190px] items-center gap-1.5 rounded-md border border-transparent px-1.5 py-0.5 text-xs text-zinc-300 transition-colors hover:border-zinc-800 hover:bg-zinc-900/80 hover:text-zinc-100 cursor-pointer"
        >
          <FolderOpen className="h-3 w-3 shrink-0 text-zinc-500" />
          <span className="truncate">{snapshot.project.meta.name}</span>
          <ChevronDown className="h-3 w-3 shrink-0 text-zinc-500" />
        </button>
      </Dialog.Trigger>

      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-50 bg-black/70 backdrop-blur-[2px]" />
        <Dialog.Content className="fixed left-1/2 top-1/2 z-50 flex max-h-[85vh] w-[min(94vw,540px)] -translate-x-1/2 -translate-y-1/2 flex-col overflow-hidden rounded-xl border border-zinc-800 bg-zinc-950 text-zinc-200 shadow-2xl">
          {/* Header */}
          <div className="flex items-center justify-between border-b border-zinc-800/80 px-4 py-3">
            <div>
              <Dialog.Title className="text-sm font-semibold text-zinc-100">
                Projekte & Venues
              </Dialog.Title>
              <Dialog.Description className="text-[11px] text-zinc-500">
                Rigs, Bühnenmaße und Shows verwalten, wechseln oder teilen.
              </Dialog.Description>
            </div>
            <Dialog.Close asChild>
              <Button size="icon" variant="ghost" aria-label="Schließen">
                <X className="h-3.5 w-3.5" />
              </Button>
            </Dialog.Close>
          </div>

          <div className="flex-1 space-y-4 overflow-y-auto p-4">
            {/* Active Project */}
            <section className="space-y-2 rounded-lg border border-zinc-800/80 bg-zinc-900/40 p-3">
              <div className="flex items-center justify-between">
                <span className="text-[10px] font-medium uppercase tracking-wider text-zinc-500">
                  Aktives Projekt
                </span>
                <span className="font-mono text-[10px] text-zinc-500">
                  {snapshot.project.patch.length} Fixtures · {snapshot.project.stage.widthM}×
                  {snapshot.project.stage.depthM}m
                </span>
              </div>

              <form onSubmit={handleRename} className="flex items-center gap-2">
                <input
                  type="text"
                  value={renameDraft}
                  onChange={(e) => setRenameDraft(e.target.value)}
                  placeholder="Projektname"
                  className="h-7 flex-1 rounded-md border border-zinc-800 bg-zinc-950 px-2.5 text-xs text-zinc-100 outline-none focus:border-amber-500/60"
                />
                <Button
                  type="submit"
                  size="sm"
                  variant="secondary"
                  disabled={!renameDraft.trim() || renameDraft.trim() === snapshot.project.meta.name}
                >
                  <Check className="h-3 w-3" />
                  Umbenennen
                </Button>
              </form>

              <p className="truncate font-mono text-[10px] text-zinc-500" title={snapshot.projectDir}>
                {snapshot.projectDir}
              </p>

              <div className="flex flex-wrap items-center gap-1.5 pt-1">
                <Button size="xs" variant="secondary" onClick={handleDuplicate}>
                  <Copy className="h-3 w-3" />
                  Duplizieren
                </Button>
                <Button
                  size="xs"
                  variant="secondary"
                  onClick={handleExport}
                  title="Aktives Projekt als .beamline.json in den Downloads-Ordner exportieren"
                >
                  <Download className="h-3 w-3" />
                  Export (.json)
                </Button>
                <Button
                  size="xs"
                  variant="ghost"
                  onClick={handleResetDefault}
                  title="Aktuelles Projekt auf das Standard-Rig (Party Rig, 11 Fixtures) zurücksetzen"
                >
                  <RotateCcw className="h-3 w-3" />
                  Standard-Rig
                </Button>
              </div>
            </section>

            {/* Saved Projects List */}
            <section className="space-y-2">
              <div className="flex items-center justify-between">
                <span className="text-[10px] font-medium uppercase tracking-wider text-zinc-500">
                  Gespeicherte Projekte ({projects.length})
                </span>
                <input
                  ref={fileInputRef}
                  type="file"
                  accept=".json,.beamline.json,application/json"
                  className="hidden"
                  onChange={handleImportFile}
                />
                <Button
                  size="xs"
                  variant="ghost"
                  onClick={() => fileInputRef.current?.click()}
                >
                  <Upload className="h-3 w-3" />
                  JSON importieren
                </Button>
              </div>

              <div className="max-h-48 space-y-1 overflow-y-auto pr-0.5">
                {projects.map((item) => (
                  <div
                    key={item.directory}
                    className={`flex items-center justify-between gap-2 rounded-md border px-2.5 py-2 transition-colors ${
                      item.isActive
                        ? "border-amber-500/40 bg-amber-500/10"
                        : "border-zinc-800/80 bg-zinc-900/40 hover:border-zinc-700"
                    }`}
                  >
                    <button
                      type="button"
                      disabled={item.isActive}
                      onClick={() => handleSwitch(item.directory)}
                      className="flex min-w-0 flex-1 items-center gap-2 text-left disabled:cursor-default cursor-pointer"
                    >
                      <span
                        className={`h-1.5 w-1.5 shrink-0 rounded-full ${
                          item.isActive ? "bg-amber-400" : "bg-zinc-600"
                        }`}
                      />
                      <div className="min-w-0">
                        <div className="truncate text-xs font-medium text-zinc-100">
                          {item.name}
                        </div>
                        <div className="font-mono text-[10px] text-zinc-500">
                          {item.fixtureCount} Fixtures · {Math.round(item.bpm)} BPM
                        </div>
                      </div>
                    </button>

                    {item.isActive ? (
                      <span className="rounded bg-amber-500/15 px-1.5 py-0.5 text-[10px] font-medium text-amber-300">
                        Aktiv
                      </span>
                    ) : (
                      <div className="flex items-center gap-1">
                        <Button
                          size="xs"
                          variant="secondary"
                          onClick={() => handleSwitch(item.directory)}
                        >
                          Öffnen
                        </Button>
                        <Button
                          size="xs"
                          variant={confirmDeleteDir === item.directory ? "danger" : "ghost"}
                          onClick={() => handleDelete(item.directory)}
                          title={
                            confirmDeleteDir === item.directory
                              ? "Nochmals klicken zum endgültigen Löschen"
                              : "Projekt löschen"
                          }
                        >
                          <Trash2 className="h-3 w-3" />
                          {confirmDeleteDir === item.directory && <span>Löschen?</span>}
                        </Button>
                      </div>
                    )}
                  </div>
                ))}
              </div>
            </section>

            {/* Create New Project */}
            <section className="space-y-2 rounded-lg border border-zinc-800/80 bg-zinc-900/30 p-3">
              <span className="text-[10px] font-medium uppercase tracking-wider text-zinc-500">
                Neues Projekt anlegen
              </span>
              <form onSubmit={handleCreate} className="space-y-2">
                <div className="flex items-center gap-2">
                  <input
                    type="text"
                    value={newName}
                    onChange={(e) => setNewName(e.target.value)}
                    placeholder="z. B. Club Keller, Festival Mainstage…"
                    className="h-7 flex-1 rounded-md border border-zinc-800 bg-zinc-950 px-2.5 text-xs text-zinc-100 outline-none focus:border-amber-500/60"
                  />
                  <Button type="submit" size="sm" variant="default">
                    <Plus className="h-3.5 w-3.5" />
                    Anlegen
                  </Button>
                </div>
                <div className="flex items-center gap-1.5">
                  <button
                    type="button"
                    onClick={() => setNewTemplate("default_rig")}
                    className={`rounded px-2 py-1 text-[11px] transition-colors cursor-pointer ${
                      newTemplate === "default_rig"
                        ? "bg-amber-500/15 text-amber-300 border border-amber-500/40"
                        : "bg-zinc-900 text-zinc-400 border border-zinc-800 hover:text-zinc-200"
                    }`}
                  >
                    Standard-Rig (11 Fixtures)
                  </button>
                  <button
                    type="button"
                    onClick={() => setNewTemplate("empty")}
                    className={`rounded px-2 py-1 text-[11px] transition-colors cursor-pointer ${
                      newTemplate === "empty"
                        ? "bg-amber-500/15 text-amber-300 border border-amber-500/40"
                        : "bg-zinc-900 text-zinc-400 border border-zinc-800 hover:text-zinc-200"
                    }`}
                  >
                    Leere Bühne
                  </button>
                </div>
              </form>
            </section>

            {/* Backup & Transfer */}
            <section className="space-y-2 rounded-lg border border-zinc-800/80 bg-zinc-900/30 p-3">
              <div className="space-y-0.5">
                <span className="text-[10px] font-medium uppercase tracking-wider text-zinc-500">
                  Backup & Umzug
                </span>
                <p className="text-[11px] leading-snug text-zinc-500">
                  Eine Datei mit allen Projekten, eigenen Fixture-Profilen und Ausgabe-Einstellungen,
                  z. B. für einen anderen Laptop. Wird im Downloads-Ordner gespeichert.
                </p>
              </div>
              <input
                ref={backupInputRef}
                type="file"
                accept=".json,application/json"
                className="hidden"
                onChange={handleImportBackupFile}
              />
              <div className="flex flex-wrap items-center gap-1.5">
                <Button size="xs" variant="secondary" onClick={handleExportBackup}>
                  <Archive className="h-3 w-3" />
                  Komplett-Backup exportieren
                </Button>
                <Button
                  size="xs"
                  variant="secondary"
                  onClick={() => backupInputRef.current?.click()}
                >
                  <ArchiveRestore className="h-3 w-3" />
                  Backup importieren
                </Button>
                <Button
                  size="xs"
                  variant="ghost"
                  onClick={handleOpenDataDir}
                  title="Ordner mit allen JSON-Dateien (Projekte, Fixtures, settings.json) öffnen"
                >
                  <FolderCog className="h-3 w-3" />
                  Datenordner öffnen
                </Button>
              </div>
            </section>

            {/* Feedback Banner */}
            {statusMsg && (
              <div className="whitespace-pre-line wrap-anywhere rounded-md border border-emerald-500/30 bg-emerald-500/10 px-2.5 py-1.5 text-[11px] text-emerald-300">
                {statusMsg}
              </div>
            )}
            {errorMsg && (
              <div className="whitespace-pre-line wrap-anywhere rounded-md border border-red-500/30 bg-red-500/10 px-2.5 py-1.5 text-[11px] text-red-300">
                {errorMsg}
              </div>
            )}
          </div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
