import { useEffect, useRef, useState } from "react";
import { Download, Loader2, RefreshCw } from "lucide-react";
import { check, type Update } from "@tauri-apps/plugin-updater";
import { relaunch } from "@tauri-apps/plugin-process";
import { Button } from "../ui/button";

type UpdatePhase = "idle" | "available" | "downloading" | "installing" | "error";

export function UpdateButton() {
  const [phase, setPhase] = useState<UpdatePhase>("idle");
  const [version, setVersion] = useState<string>("");
  const [notes, setNotes] = useState<string>("");
  const [progress, setProgress] = useState<number | null>(null);
  const [errorMsg, setErrorMsg] = useState<string>("");
  const updateRef = useRef<Update | null>(null);

  useEffect(() => {
    // Only check inside a real Tauri desktop webview (skip browser preview / dev without updater)
    if (typeof window === "undefined" || !("__TAURI_INTERNALS__" in window)) {
      return;
    }

    let cancelled = false;

    const timer = window.setTimeout(async () => {
      try {
        const update = await check();
        if (cancelled) {
          await update?.close().catch(() => {});
          return;
        }
        if (update) {
          updateRef.current = update;
          setVersion(update.version);
          setNotes(update.body ?? "");
          setPhase("available");
        }
      } catch {
        // Silently ignore offline / dev / unpublished release errors
      }
    }, 2000);

    return () => {
      cancelled = true;
      window.clearTimeout(timer);
      const pending = updateRef.current;
      updateRef.current = null;
      if (pending) {
        pending.close().catch(() => {});
      }
    };
  }, []);

  const handleInstall = async () => {
    const update = updateRef.current;
    if (!update || phase === "downloading" || phase === "installing") return;

    setPhase("downloading");
    setProgress(null);
    setErrorMsg("");

    let downloaded = 0;
    let total = 0;

    try {
      await update.downloadAndInstall((event) => {
        if (event.event === "Started") {
          total = event.data.contentLength ?? 0;
          downloaded = 0;
          setProgress(total > 0 ? 0 : null);
        } else if (event.event === "Progress") {
          downloaded += event.data.chunkLength;
          if (total > 0) {
            setProgress(Math.min(100, Math.round((downloaded / total) * 100)));
          }
        } else if (event.event === "Finished") {
          setProgress(100);
          setPhase("installing");
        }
      });

      updateRef.current = null;
      await relaunch();
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
      setPhase("error");
    }
  };

  if (phase === "idle") return null;

  if (phase === "downloading" || phase === "installing") {
    return (
      <Button
        size="xs"
        variant="active"
        disabled
        title="Update wird geladen und installiert…"
        className="tabular-nums"
      >
        <Loader2 className="h-3 w-3 animate-spin" />
        <span>
          {phase === "installing"
            ? "Installiere…"
            : progress !== null
              ? `Update ${progress}%`
              : "Lade Update…"}
        </span>
      </Button>
    );
  }

  if (phase === "error") {
    return (
      <Button
        size="xs"
        variant="danger"
        onClick={handleInstall}
        title={`Update fehlgeschlagen: ${errorMsg}`}
      >
        <RefreshCw className="h-3 w-3" />
        <span className="hidden md:inline">Update erneut</span>
      </Button>
    );
  }

  return (
    <Button
      size="xs"
      variant="active"
      onClick={handleInstall}
      title={
        notes
          ? `Beamline v${version} installieren\n\n${notes}`
          : `Beamline v${version} jetzt laden & installieren`
      }
    >
      <Download className="h-3 w-3" />
      <span>Update v{version}</span>
    </Button>
  );
}
