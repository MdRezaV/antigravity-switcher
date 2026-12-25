import { useEffect, useRef, useState } from "react";
import { FileUp, FolderOpen, Sparkles, UserCheck, X } from "lucide-react";
import type { CreateProfileMode, LiveAuthStatus, Profile } from "../types";
import { pickJsonFile } from "../lib/api";
import { maskEmail } from "../lib/format";

interface ProfileModalProps {
  isOpen: boolean;
  editingProfile: Profile | null;
  liveAuth: LiveAuthStatus;
  maskEmails: boolean;
  onClose: () => void;
  onCreate: (params: {
    name: string;
    note: string;
    mode: CreateProfileMode;
    switchImmediately: boolean;
  }) => Promise<void>;
  onUpdate: (id: string, name: string, note: string) => Promise<void>;
}

type ModeChoice = "empty" | "capture_live" | "import_file";

export function ProfileModal({
  isOpen,
  editingProfile,
  liveAuth,
  maskEmails,
  onClose,
  onCreate,
  onUpdate,
}: ProfileModalProps) {
  const isEditing = editingProfile !== null;
  const [name, setName] = useState(editingProfile?.name ?? "");
  const [note, setNote] = useState(editingProfile?.note ?? "");
  const [mode, setMode] = useState<ModeChoice>("empty");
  const [importPath, setImportPath] = useState("");
  const [switchImmediately, setSwitchImmediately] = useState(false);
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const inputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (!isOpen) return;
    setName(editingProfile?.name ?? "");
    setNote(editingProfile?.note ?? "");
    setMode("empty");
    setImportPath("");
    setSwitchImmediately(false);
    setError(null);
    setSubmitting(false);
    const id = requestAnimationFrame(() => inputRef.current?.focus());
    return () => cancelAnimationFrame(id);
  }, [isOpen, editingProfile]);

  useEffect(() => {
    if (!isOpen) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape" && !submitting) onClose();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [isOpen, submitting, onClose]);

  if (!isOpen) return null;

  const handleBrowse = async () => {
    const picked = await pickJsonFile("Select Antigravity auth file");
    if (picked) {
      setImportPath(picked);
      setError(null);
    }
  };

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    const trimmedName = name.trim();
    if (!trimmedName) {
      setError("Enter a profile name.");
      inputRef.current?.focus();
      return;
    }

    if (!isEditing && mode === "import_file" && !importPath.trim()) {
      setError("Choose an auth file to import, or pick Empty profile.");
      return;
    }

    setSubmitting(true);
    setError(null);
    try {
      if (isEditing && editingProfile) {
        await onUpdate(editingProfile.id, trimmedName, note.trim());
      } else {
        const createMode: CreateProfileMode =
          mode === "empty"
            ? { mode: "empty" }
            : mode === "capture_live"
              ? { mode: "capture_live" }
              : { mode: "import_file", path: importPath.trim() };

        await onCreate({
          name: trimmedName,
          note: note.trim(),
          mode: createMode,
          switchImmediately,
        });
      }
      onClose();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
      setSubmitting(false);
    }
  };

  const liveEmailLabel = liveAuth.email
    ? maskEmails
      ? maskEmail(liveAuth.email)
      : liveAuth.email
    : "Current auth file";

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/45 p-4"
      role="dialog"
      aria-modal="true"
      aria-labelledby="profile-modal-title"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget && !submitting) onClose();
      }}
    >
      <div
        className="w-full max-w-lg rounded-xl border p-0"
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
          <h2
            id="profile-modal-title"
            className="text-base font-semibold tracking-tight"
          >
            {isEditing ? "Edit Profile" : "New Profile"}
          </h2>
          <button
            type="button"
            onClick={onClose}
            disabled={submitting}
            aria-label="Close dialog"
            className="rounded-lg p-1.5 transition-colors hover:bg-[var(--bg-subtle)]"
            style={{ color: "var(--text-muted)" }}
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <form onSubmit={handleSubmit} className="space-y-4 p-5">
          <div>
            <label
              htmlFor="profile-name"
              className="mb-1.5 block text-sm font-medium"
            >
              Profile name
            </label>
            <input
              ref={inputRef}
              id="profile-name"
              type="text"
              value={name}
              onChange={(e) => {
                setName(e.target.value);
                if (error) setError(null);
              }}
              placeholder="e.g. Work, Personal, Account 2…"
              autoComplete="off"
              className="w-full rounded-lg border px-3 py-2 text-sm transition-colors"
              style={{
                backgroundColor: "var(--bg-surface)",
                borderColor: "var(--border-strong)",
                color: "var(--text-primary)",
              }}
            />
          </div>

          <div>
            <label
              htmlFor="profile-note"
              className="mb-1.5 block text-sm font-medium"
            >
              Note{" "}
              <span
                className="font-normal"
                style={{ color: "var(--text-muted)" }}
              >
                (optional)
              </span>
            </label>
            <input
              id="profile-note"
              type="text"
              value={note}
              onChange={(e) => setNote(e.target.value)}
              placeholder="e.g. Pro plan, testing workspace…"
              autoComplete="off"
              className="w-full rounded-lg border px-3 py-2 text-sm transition-colors"
              style={{
                backgroundColor: "var(--bg-surface)",
                borderColor: "var(--border-strong)",
                color: "var(--text-primary)",
              }}
            />
          </div>

          {!isEditing && (
            <fieldset className="space-y-2">
              <legend className="mb-1.5 text-sm font-medium">
                Starting auth state
              </legend>

              <label
                className="flex cursor-pointer items-start gap-3 rounded-lg border p-3 transition-colors"
                style={{
                  borderColor:
                    mode === "empty"
                      ? "var(--accent)"
                      : "var(--border-hairline)",
                  backgroundColor:
                    mode === "empty" ? "var(--accent-soft)" : "transparent",
                }}
              >
                <input
                  type="radio"
                  name="profile-mode"
                  value="empty"
                  checked={mode === "empty"}
                  onChange={() => setMode("empty")}
                  className="mt-0.5 accent-[var(--accent)]"
                />
                <div className="min-w-0 flex-1">
                  <div className="flex items-center gap-1.5 text-sm font-medium">
                    <Sparkles className="h-3.5 w-3.5" style={{ color: "var(--accent)" }} />
                    <span>Empty profile — sign in manually in Antigravity</span>
                  </div>
                  <p
                    className="mt-0.5 text-xs leading-relaxed"
                    style={{ color: "var(--text-secondary)" }}
                  >
                    Starts with no account. Switching to this profile clears
                    Antigravity’s auth file so you can sign in manually, and
                    saves the new auth file automatically once you log in.
                  </p>
                </div>
              </label>

              {liveAuth.exists && (
                <label
                  className="flex cursor-pointer items-start gap-3 rounded-lg border p-3 transition-colors"
                  style={{
                    borderColor:
                      mode === "capture_live"
                        ? "var(--accent)"
                        : "var(--border-hairline)",
                    backgroundColor:
                      mode === "capture_live"
                        ? "var(--accent-soft)"
                        : "transparent",
                  }}
                >
                  <input
                    type="radio"
                    name="profile-mode"
                    value="capture_live"
                    checked={mode === "capture_live"}
                    onChange={() => setMode("capture_live")}
                    className="mt-0.5 accent-[var(--accent)]"
                  />
                  <div className="min-w-0 flex-1">
                    <div className="flex items-center gap-1.5 text-sm font-medium">
                      <UserCheck className="h-3.5 w-3.5" style={{ color: "var(--accent)" }} />
                      <span>Capture current Antigravity session</span>
                    </div>
                    <p
                      className="mt-0.5 truncate text-xs"
                      style={{ color: "var(--text-secondary)" }}
                    >
                      Saves the currently signed-in auth file ({liveEmailLabel}).
                    </p>
                  </div>
                </label>
              )}

              <label
                className="flex cursor-pointer items-start gap-3 rounded-lg border p-3 transition-colors"
                style={{
                  borderColor:
                    mode === "import_file"
                      ? "var(--accent)"
                      : "var(--border-hairline)",
                  backgroundColor:
                    mode === "import_file"
                      ? "var(--accent-soft)"
                      : "transparent",
                }}
              >
                <input
                  type="radio"
                  name="profile-mode"
                  value="import_file"
                  checked={mode === "import_file"}
                  onChange={() => setMode("import_file")}
                  className="mt-0.5 accent-[var(--accent)]"
                />
                <div className="min-w-0 flex-1">
                  <div className="flex items-center gap-1.5 text-sm font-medium">
                    <FileUp className="h-3.5 w-3.5" style={{ color: "var(--accent)" }} />
                    <span>Import existing auth file…</span>
                  </div>
                  <p
                    className="mt-0.5 text-xs"
                    style={{ color: "var(--text-secondary)" }}
                  >
                    Load a previously saved{" "}
                    <span className="font-mono-code">
                      jetski-standalone-oauth-token
                    </span>{" "}
                    JSON file.
                  </p>
                  {mode === "import_file" && (
                    <div className="mt-2.5 flex gap-2">
                      <input
                        type="text"
                        value={importPath}
                        onChange={(e) => setImportPath(e.target.value)}
                        placeholder="/path/to/jetski-standalone-oauth-token…"
                        className="font-mono-code min-w-0 flex-1 rounded-md border px-2.5 py-1.5 text-xs"
                        style={{
                          backgroundColor: "var(--bg-surface)",
                          borderColor: "var(--border-strong)",
                          color: "var(--text-primary)",
                        }}
                      />
                      <button
                        type="button"
                        onClick={handleBrowse}
                        className="inline-flex items-center gap-1.5 rounded-md border px-2.5 py-1.5 text-xs font-medium transition-colors hover:bg-[var(--bg-subtle)]"
                        style={{
                          borderColor: "var(--border-strong)",
                          color: "var(--text-primary)",
                        }}
                      >
                        <FolderOpen className="h-3.5 w-3.5" />
                        Browse…
                      </button>
                    </div>
                  )}
                </div>
              </label>

              <label className="flex cursor-pointer items-center gap-2 pt-1 text-sm">
                <input
                  type="checkbox"
                  checked={switchImmediately}
                  onChange={(e) => setSwitchImmediately(e.target.checked)}
                  className="h-4 w-4 accent-[var(--accent)]"
                />
                <span>Switch to this profile immediately after creating</span>
              </label>
            </fieldset>
          )}

          {error && (
            <div
              role="alert"
              className="rounded-lg border px-3 py-2 text-sm font-medium"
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
              disabled={submitting}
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
              disabled={submitting}
              className="rounded-lg px-4 py-2 text-sm font-medium transition-colors hover:bg-[var(--accent-solid-hover)] disabled:opacity-50"
              style={{
                backgroundColor: "var(--accent-solid)",
                color: "var(--accent-on-solid)",
              }}
            >
              {submitting
                ? isEditing
                  ? "Saving…"
                  : "Creating…"
                : isEditing
                  ? "Save Changes"
                  : switchImmediately
                    ? "Create & Switch"
                    : "Create Profile"}
            </button>
          </div>
        </form>
      </div>
    </div>
  );
}
