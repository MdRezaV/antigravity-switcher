import { useEffect, useState } from "react";
import { AlertTriangle, X } from "lucide-react";
import type {
  CloseBehavior,
  ProcessStatus,
  Profile,
  ReopenBehavior,
} from "../types";
import { maskEmail } from "../lib/format";

interface CloseAppModalProps {
  targetProfile: Profile | null;
  processStatus: ProcessStatus;
  defaultClose: CloseBehavior;
  defaultReopen: ReopenBehavior;
  maskEmails: boolean;
  busy: boolean;
  error: string | null;
  onCancel: () => void;
  onConfirm: (opts: {
    forceClose: boolean;
    reopen: boolean;
    rememberChoice: boolean;
  }) => void;
}

export function CloseAppModal({
  targetProfile,
  processStatus,
  defaultClose,
  defaultReopen,
  maskEmails,
  busy,
  error,
  onCancel,
  onConfirm,
}: CloseAppModalProps) {
  const [forceClose, setForceClose] = useState(defaultClose === "force");
  const [reopen, setReopen] = useState(defaultReopen !== "never");
  const [rememberChoice, setRememberChoice] = useState(false);

  useEffect(() => {
    if (!targetProfile) return;
    setForceClose(defaultClose === "force");
    setReopen(defaultReopen !== "never");
    setRememberChoice(false);
  }, [targetProfile, defaultClose, defaultReopen]);

  useEffect(() => {
    if (!targetProfile) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape" && !busy) onCancel();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [targetProfile, busy, onCancel]);

  if (!targetProfile) return null;

  const accountSummary = targetProfile.has_auth
    ? targetProfile.email
      ? maskEmails
        ? maskEmail(targetProfile.email)
        : targetProfile.email
      : "saved auth file"
    : "empty profile (logged out for manual sign-in)";

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/45 p-4"
      role="dialog"
      aria-modal="true"
      aria-labelledby="close-app-title"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget && !busy) onCancel();
      }}
    >
      <div
        className="w-full max-w-md rounded-xl border"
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
          <div className="flex items-center gap-2">
            <AlertTriangle
              className="h-4 w-4 shrink-0"
              style={{ color: "var(--warn-ink)" }}
            />
            <h2 id="close-app-title" className="text-base font-semibold">
              Close Antigravity to switch
            </h2>
          </div>
          <button
            type="button"
            onClick={onCancel}
            disabled={busy}
            aria-label="Close dialog"
            className="rounded-lg p-1.5 transition-colors hover:bg-[var(--bg-subtle)]"
            style={{ color: "var(--text-muted)" }}
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div className="space-y-4 p-5">
          <p className="text-sm" style={{ color: "var(--text-secondary)" }}>
            Antigravity has{" "}
            <strong className="tabular-nums font-semibold" style={{ color: "var(--text-primary)" }}>
              {processStatus.total_count}
            </strong>{" "}
            running {processStatus.total_count === 1 ? "process" : "processes"}.
            Close it before switching to{" "}
            <strong className="font-semibold" style={{ color: "var(--text-primary)" }}>
              {targetProfile.name}
            </strong>{" "}
            ({accountSummary}).
          </p>

          <div className="space-y-3">
            <div>
              <label
                htmlFor="close-method-select"
                className="mb-1 block text-xs font-medium uppercase tracking-wide"
                style={{ color: "var(--text-muted)" }}
              >
                Close method
              </label>
              <select
                id="close-method-select"
                value={forceClose ? "force" : "graceful"}
                onChange={(e) => setForceClose(e.target.value === "force")}
                disabled={busy}
                className="w-full rounded-lg border px-3 py-2 text-sm"
                style={{ borderColor: "var(--border-strong)" }}
              >
                <option value="graceful">
                  Gracefully close (recommended)
                </option>
                <option value="force">
                  Force close immediately (SIGKILL)
                </option>
              </select>
            </div>

            <div>
              <label
                htmlFor="reopen-select"
                className="mb-1 block text-xs font-medium uppercase tracking-wide"
                style={{ color: "var(--text-muted)" }}
              >
                After switching
              </label>
              <select
                id="reopen-select"
                value={reopen ? "always" : "never"}
                onChange={(e) => setReopen(e.target.value === "always")}
                disabled={busy}
                className="w-full rounded-lg border px-3 py-2 text-sm"
                style={{ borderColor: "var(--border-strong)" }}
              >
                <option value="always">Reopen Antigravity automatically</option>
                <option value="never">Keep Antigravity closed</option>
              </select>
            </div>

            <label className="flex cursor-pointer items-center gap-2 pt-1 text-sm">
              <input
                type="checkbox"
                checked={rememberChoice}
                onChange={(e) => setRememberChoice(e.target.checked)}
                disabled={busy}
                className="h-4 w-4 accent-[var(--accent)]"
              />
              <span>Remember these choices in Settings</span>
            </label>
          </div>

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
              onClick={onCancel}
              disabled={busy}
              className="rounded-lg border px-3.5 py-2 text-sm font-medium transition-colors hover:bg-[var(--bg-subtle)] disabled:opacity-50"
              style={{
                borderColor: "var(--border-hairline)",
                color: "var(--text-secondary)",
              }}
            >
              Cancel
            </button>
            <button
              type="button"
              disabled={busy}
              onClick={() =>
                onConfirm({ forceClose, reopen, rememberChoice })
              }
              className="rounded-lg px-4 py-2 text-sm font-medium transition-colors hover:bg-[var(--accent-solid-hover)] disabled:opacity-50"
              style={{
                backgroundColor: "var(--accent-solid)",
                color: "var(--accent-on-solid)",
              }}
            >
              {busy
                ? "Switching…"
                : reopen
                  ? "Close, Switch & Reopen"
                  : "Close & Switch"}
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
