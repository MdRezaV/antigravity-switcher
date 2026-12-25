import { useEffect, useState } from "react";
import { Download, FolderOpen, Upload, X } from "lucide-react";
import type {
  CloseBehavior,
  ReopenBehavior,
  Settings,
  ThemeMode,
} from "../types";
import {
  exportBackup,
  importBackup,
  openFolder,
  pickJsonFile,
  pickSaveFile,
} from "../lib/api";

interface SettingsModalProps {
  isOpen: boolean;
  settings: Settings;
  configDir: string;
  onClose: () => void;
  onSave: (settings: Settings) => Promise<void>;
  onBackupImported: (count: number) => Promise<void>;
  onNotify: (message: string) => void;
}

export function SettingsModal({
  isOpen,
  settings,
  configDir,
  onClose,
  onSave,
  onBackupImported,
  onNotify,
}: SettingsModalProps) {
  const [draft, setDraft] = useState<Settings>(settings);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (isOpen) {
      setDraft(settings);
      setError(null);
      setSaving(false);
    }
  }, [isOpen, settings]);

  useEffect(() => {
    if (!isOpen) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape" && !saving) onClose();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [isOpen, saving, onClose]);

  if (!isOpen) return null;

  const handleSave = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!draft.auth_file_path.trim()) {
      setError("Auth file path cannot be empty.");
      return;
    }
    setSaving(true);
    setError(null);
    try {
      await onSave(draft);
      onClose();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
      setSaving(false);
    }
  };

  const handleExportAll = async () => {
    try {
      const dest = await pickSaveFile(
        "Export Antigravity Switcher Backup",
        "antigravity-switcher-backup.json",
      );
      if (!dest) return;
      const count = await exportBackup(dest);
      onNotify(`Exported ${count} profile${count === 1 ? "" : "s"} to backup.`);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  };

  const handleImportAll = async () => {
    try {
      const src = await pickJsonFile("Import Antigravity Switcher Backup");
      if (!src) return;
      const [count] = await importBackup(src);
      await onBackupImported(count);
      onNotify(`Imported ${count} profile${count === 1 ? "" : "s"} from backup.`);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  };

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/45 p-4"
      role="dialog"
      aria-modal="true"
      aria-labelledby="settings-modal-title"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget && !saving) onClose();
      }}
    >
      <div
        className="flex max-h-[calc(100dvh-2rem)] w-full max-w-xl flex-col rounded-xl border"
        style={{
          backgroundColor: "var(--bg-surface)",
          borderColor: "var(--border-hairline)",
          boxShadow: "var(--shadow-modal)",
        }}
      >
        <div
          className="flex items-center justify-between border-b px-5 py-4"
          style={{ borderColor: "var(--border-hairline)" }}
        >
          <h2 id="settings-modal-title" className="text-base font-semibold">
            Settings
          </h2>
          <button
            type="button"
            onClick={onClose}
            disabled={saving}
            aria-label="Close settings"
            className="rounded-lg p-1.5 transition-colors hover:bg-[var(--bg-subtle)]"
            style={{ color: "var(--text-muted)" }}
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <form
          onSubmit={handleSave}
          className="flex-1 space-y-5 overflow-y-auto p-5"
        >
          {/* Paths & launch */}
          <section className="space-y-3">
            <h3
              className="text-xs font-semibold uppercase tracking-wider"
              style={{ color: "var(--text-muted)" }}
            >
              Antigravity paths & launch
            </h3>

            <div>
              <label
                htmlFor="auth-path"
                className="mb-1 block text-sm font-medium"
              >
                Auth file path
              </label>
              <div className="flex gap-2">
                <input
                  id="auth-path"
                  type="text"
                  value={draft.auth_file_path}
                  onChange={(e) =>
                    setDraft({ ...draft, auth_file_path: e.target.value })
                  }
                  className="font-mono-code min-w-0 flex-1 rounded-lg border px-3 py-2 text-xs"
                  style={{
                    backgroundColor: "var(--bg-surface)",
                    borderColor: "var(--border-strong)",
                    color: "var(--text-primary)",
                  }}
                />
                <button
                  type="button"
                  onClick={async () => {
                    const p = await pickJsonFile("Select live auth file");
                    if (p) setDraft({ ...draft, auth_file_path: p });
                  }}
                  className="rounded-lg border px-3 py-2 text-xs font-medium transition-colors hover:bg-[var(--bg-subtle)]"
                  style={{ borderColor: "var(--border-strong)" }}
                >
                  Browse…
                </button>
              </div>
              <p className="mt-1 text-xs" style={{ color: "var(--text-muted)" }}>
                The OAuth token file Antigravity reads and writes (default{" "}
                <span className="font-mono-code">
                  ~/.gemini/jetski-standalone-oauth-token
                </span>
                ).
              </p>
            </div>

            <div>
              <label
                htmlFor="launch-cmd"
                className="mb-1 block text-sm font-medium"
              >
                Launch command
              </label>
              <input
                id="launch-cmd"
                type="text"
                value={draft.launch_command}
                onChange={(e) =>
                  setDraft({ ...draft, launch_command: e.target.value })
                }
                placeholder="antigravity"
                className="font-mono-code w-full rounded-lg border px-3 py-2 text-xs"
                style={{
                  backgroundColor: "var(--bg-surface)",
                  borderColor: "var(--border-strong)",
                  color: "var(--text-primary)",
                }}
              />
              <p className="mt-1 text-xs" style={{ color: "var(--text-muted)" }}>
                Command used when reopening or launching Antigravity.
              </p>
            </div>

            <label
              className="flex cursor-pointer items-start gap-2.5 rounded-lg border p-3"
              style={{ borderColor: "var(--border-hairline)" }}
            >
              <input
                type="checkbox"
                checked={draft.clean_companion_state}
                onChange={(e) =>
                  setDraft({
                    ...draft,
                    clean_companion_state: e.target.checked,
                  })
                }
                className="mt-0.5 h-4 w-4 accent-[var(--accent)]"
              />
              <div>
                <div className="text-sm font-medium">
                  Swap & clear companion login hints
                </div>
                <p
                  className="mt-0.5 text-xs leading-relaxed"
                  style={{ color: "var(--text-secondary)" }}
                >
                  Also rotates{" "}
                  <span className="font-mono-code">credential-user-scope</span>{" "}
                  and clears{" "}
                  <span className="font-mono-code">
                    agy.onboarding.lastLoginUsername
                  </span>{" "}
                  in <span className="font-mono-code">app_storage.json</span> so
                  new empty profiles show zero trace of previous accounts.
                </p>
              </div>
            </label>
          </section>

          {/* Switching behavior */}
          <section
            className="space-y-3 border-t pt-4"
            style={{ borderColor: "var(--border-hairline)" }}
          >
            <h3
              className="text-xs font-semibold uppercase tracking-wider"
              style={{ color: "var(--text-muted)" }}
            >
              Switching behavior
            </h3>

            <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
              <div>
                <label
                  htmlFor="close-behavior"
                  className="mb-1 block text-sm font-medium"
                >
                  When Antigravity is running
                </label>
                <select
                  id="close-behavior"
                  value={draft.close_behavior}
                  onChange={(e) =>
                    setDraft({
                      ...draft,
                      close_behavior: e.target.value as CloseBehavior,
                    })
                  }
                  className="w-full rounded-lg border px-3 py-2 text-sm"
                  style={{ borderColor: "var(--border-strong)" }}
                >
                  <option value="ask">Ask every time</option>
                  <option value="graceful">Gracefully close</option>
                  <option value="force">Force close</option>
                </select>
              </div>

              <div>
                <label
                  htmlFor="reopen-behavior"
                  className="mb-1 block text-sm font-medium"
                >
                  After switching profile
                </label>
                <select
                  id="reopen-behavior"
                  value={draft.reopen_behavior}
                  onChange={(e) =>
                    setDraft({
                      ...draft,
                      reopen_behavior: e.target.value as ReopenBehavior,
                    })
                  }
                  className="w-full rounded-lg border px-3 py-2 text-sm"
                  style={{ borderColor: "var(--border-strong)" }}
                >
                  <option value="ask">Ask every time</option>
                  <option value="always">Always reopen Antigravity</option>
                  <option value="never">Keep closed</option>
                </select>
              </div>
            </div>

            <div>
              <label
                htmlFor="theme-select"
                className="mb-1 block text-sm font-medium"
              >
                Appearance
              </label>
              <select
                id="theme-select"
                value={draft.theme}
                onChange={(e) =>
                  setDraft({ ...draft, theme: e.target.value as ThemeMode })
                }
                className="w-full rounded-lg border px-3 py-2 text-sm sm:w-56"
                style={{ borderColor: "var(--border-strong)" }}
              >
                <option value="system">Match system</option>
                <option value="light">Light</option>
                <option value="dark">Dark</option>
              </select>
            </div>
          </section>

          {/* Backup & storage */}
          <section
            className="space-y-3 border-t pt-4"
            style={{ borderColor: "var(--border-hairline)" }}
          >
            <h3
              className="text-xs font-semibold uppercase tracking-wider"
              style={{ color: "var(--text-muted)" }}
            >
              Backup & profile storage
            </h3>
            <p className="font-mono-code truncate text-xs" style={{ color: "var(--text-muted)" }}>
              {configDir}
            </p>
            <div className="flex flex-wrap gap-2">
              <button
                type="button"
                onClick={handleExportAll}
                className="inline-flex items-center gap-1.5 rounded-lg border px-3 py-1.5 text-xs font-medium transition-colors hover:bg-[var(--bg-subtle)]"
                style={{ borderColor: "var(--border-strong)" }}
              >
                <Download className="h-3.5 w-3.5" />
                Export All Profiles…
              </button>
              <button
                type="button"
                onClick={handleImportAll}
                className="inline-flex items-center gap-1.5 rounded-lg border px-3 py-1.5 text-xs font-medium transition-colors hover:bg-[var(--bg-subtle)]"
                style={{ borderColor: "var(--border-strong)" }}
              >
                <Upload className="h-3.5 w-3.5" />
                Import Backup…
              </button>
              <button
                type="button"
                onClick={() => void openFolder(configDir)}
                className="inline-flex items-center gap-1.5 rounded-lg border px-3 py-1.5 text-xs font-medium transition-colors hover:bg-[var(--bg-subtle)]"
                style={{ borderColor: "var(--border-strong)" }}
              >
                <FolderOpen className="h-3.5 w-3.5" />
                Open Storage Folder
              </button>
            </div>
          </section>

          {error && (
            <div
              role="alert"
              className="rounded-lg border px-3 py-2 text-sm"
              style={{
                backgroundColor: "var(--danger-soft)",
                borderColor: "var(--danger-border)",
                color: "var(--danger-ink)",
              }}
            >
              {error}
            </div>
          )}

          <div
            className="flex items-center justify-end gap-2 border-t pt-4"
            style={{ borderColor: "var(--border-hairline)" }}
          >
            <button
              type="button"
              onClick={onClose}
              disabled={saving}
              className="rounded-lg border px-3.5 py-2 text-sm font-medium transition-colors hover:bg-[var(--bg-subtle)] disabled:opacity-50"
              style={{
                borderColor: "var(--border-hairline)",
                color: "var(--text-secondary)",
              }}
            >
              Cancel
            </button>
            <button
              type="submit"
              disabled={saving}
              className="rounded-lg px-4 py-2 text-sm font-medium transition-colors hover:bg-[var(--accent-solid-hover)] disabled:opacity-50"
              style={{
                backgroundColor: "var(--accent-solid)",
                color: "var(--accent-on-solid)",
              }}
            >
              {saving ? "Saving…" : "Save Settings"}
            </button>
          </div>
        </form>
      </div>
    </div>
  );
}
