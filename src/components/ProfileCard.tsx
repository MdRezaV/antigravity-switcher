import { useState } from "react";
import {
  ArrowRightLeft,
  Check,
  Download,
  Eraser,
  FileUp,
  Pencil,
  Trash2,
} from "lucide-react";
import type { Profile } from "../types";
import { formatRelativeTime, maskEmail } from "../lib/format";

interface ProfileCardProps {
  profile: Profile;
  isActive: boolean;
  isOutOfSync: boolean;
  maskEmails: boolean;
  switching: boolean;
  onSwitch: () => void;
  onEdit: () => void;
  onImportAuth: () => void;
  onExportAuth: () => void;
  onClearAuth: () => Promise<void>;
  onDelete: () => Promise<void>;
}

export function ProfileCard({
  profile,
  isActive,
  isOutOfSync,
  maskEmails,
  switching,
  onSwitch,
  onEdit,
  onImportAuth,
  onExportAuth,
  onClearAuth,
  onDelete,
}: ProfileCardProps) {
  const [confirmAction, setConfirmAction] = useState<"clear" | "delete" | null>(
    null,
  );
  const [busyAction, setBusyAction] = useState(false);

  const displayedEmail = profile.email
    ? maskEmails
      ? maskEmail(profile.email)
      : profile.email
    : null;

  const runConfirmed = async () => {
    if (!confirmAction) return;
    setBusyAction(true);
    try {
      if (confirmAction === "clear") {
        await onClearAuth();
      } else {
        await onDelete();
      }
      setConfirmAction(null);
    } finally {
      setBusyAction(false);
    }
  };

  return (
    <article
      className="rounded-xl border p-4 transition-colors"
      style={{
        backgroundColor: "var(--bg-surface)",
        borderColor: isActive ? "var(--accent-border)" : "var(--border-hairline)",
        boxShadow: "var(--shadow-card)",
      }}
    >
      <div className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
        {/* Identity & metadata */}
        <div className="min-w-0 flex-1 space-y-1">
          <div className="flex flex-wrap items-center gap-2">
            <h3 className="truncate text-sm font-semibold tracking-tight">
              {profile.name}
            </h3>

            {isActive && (
              <span
                className="inline-flex items-center gap-1.5 rounded-md px-2 py-0.5 text-xs font-medium"
                style={{
                  backgroundColor: "var(--accent-soft)",
                  color: "var(--accent-ink)",
                }}
              >
                <span
                  className="h-1.5 w-1.5 rounded-full"
                  style={{ backgroundColor: "var(--accent)" }}
                  aria-hidden="true"
                />
                Active
              </span>
            )}

            {!profile.has_auth && (
              <span
                className="inline-flex items-center rounded-md px-2 py-0.5 text-xs font-medium"
                style={{
                  backgroundColor: "var(--warn-soft)",
                  color: "var(--warn-ink)",
                }}
              >
                {isActive ? "Waiting for sign-in" : "Empty"}
              </span>
            )}

            {profile.note && (
              <span
                className="truncate rounded-md px-2 py-0.5 text-xs"
                style={{
                  backgroundColor: "var(--bg-subtle)",
                  color: "var(--text-secondary)",
                }}
              >
                {profile.note}
              </span>
            )}
          </div>

          <div className="text-sm" style={{ color: "var(--text-secondary)" }}>
            {profile.has_auth ? (
              <span className="font-mono-code text-xs">
                {displayedEmail ?? "Signed-in auth file saved"}
              </span>
            ) : (
              <span className="text-xs" style={{ color: "var(--text-muted)" }}>
                {isActive
                  ? "No account signed in yet. Open Antigravity and sign in manually — it saves here automatically."
                  : "No account saved. Switch to this profile to sign in manually in Antigravity."}
              </span>
            )}
          </div>

          <div
            className="font-mono-code tabular-nums flex flex-wrap items-center gap-x-3 gap-y-0.5 pt-0.5 text-[11px]"
            style={{ color: "var(--text-muted)" }}
          >
            <span>Last used: {formatRelativeTime(profile.last_used_at)}</span>
            {profile.has_auth && (
              <span>Synced: {formatRelativeTime(profile.last_synced_at)}</span>
            )}
            {profile.auth_method && (
              <span className="uppercase">{profile.auth_method}</span>
            )}
          </div>
        </div>

        {/* Actions */}
        <div className="flex shrink-0 flex-wrap items-center gap-1.5">
          {!isActive ? (
            <button
              type="button"
              onClick={onSwitch}
              disabled={switching}
              className="inline-flex items-center gap-1.5 rounded-lg px-3.5 py-1.5 text-xs font-medium transition-colors hover:bg-[var(--accent-solid-hover)] disabled:opacity-50"
              style={{
                backgroundColor: "var(--accent-solid)",
                color: "var(--accent-on-solid)",
              }}
            >
              <ArrowRightLeft className="h-3.5 w-3.5" />
              {switching
                ? "Switching…"
                : profile.has_auth
                  ? "Switch"
                  : "Switch (Empty)"}
            </button>
          ) : isOutOfSync ? (
            <button
              type="button"
              onClick={onSwitch}
              disabled={switching}
              className="inline-flex items-center gap-1.5 rounded-lg border px-3 py-1.5 text-xs font-medium transition-colors hover:bg-[var(--bg-subtle)] disabled:opacity-50"
              style={{
                borderColor: "var(--accent-border)",
                color: "var(--accent-ink)",
              }}
            >
              <ArrowRightLeft className="h-3.5 w-3.5" />
              {switching ? "Applying…" : "Re-apply"}
            </button>
          ) : (
            <span
              className="inline-flex items-center gap-1 rounded-lg px-2.5 py-1.5 text-xs font-medium"
              style={{
                backgroundColor: "var(--bg-subtle)",
                color: "var(--text-secondary)",
              }}
            >
              <Check className="h-3.5 w-3.5" style={{ color: "var(--accent)" }} />
              In use
            </span>
          )}

          <button
            type="button"
            onClick={onEdit}
            title="Edit name & note"
            aria-label={`Edit ${profile.name}`}
            className="rounded-lg border p-1.5 transition-colors hover:bg-[var(--bg-subtle)]"
            style={{
              borderColor: "var(--border-hairline)",
              color: "var(--text-secondary)",
            }}
          >
            <Pencil className="h-3.5 w-3.5" />
          </button>

          <button
            type="button"
            onClick={onImportAuth}
            title="Import auth file into this profile…"
            aria-label={`Import auth file into ${profile.name}`}
            className="rounded-lg border p-1.5 transition-colors hover:bg-[var(--bg-subtle)]"
            style={{
              borderColor: "var(--border-hairline)",
              color: "var(--text-secondary)",
            }}
          >
            <FileUp className="h-3.5 w-3.5" />
          </button>

          {profile.has_auth && (
            <button
              type="button"
              onClick={onExportAuth}
              title="Export this profile’s auth file…"
              aria-label={`Export auth file from ${profile.name}`}
              className="rounded-lg border p-1.5 transition-colors hover:bg-[var(--bg-subtle)]"
              style={{
                borderColor: "var(--border-hairline)",
                color: "var(--text-secondary)",
              }}
            >
              <Download className="h-3.5 w-3.5" />
            </button>
          )}

          {profile.has_auth && (
            <button
              type="button"
              onClick={() =>
                setConfirmAction(confirmAction === "clear" ? null : "clear")
              }
              title="Clear saved auth (reset to empty profile)"
              aria-label={`Clear saved auth for ${profile.name}`}
              className="rounded-lg border p-1.5 transition-colors hover:bg-[var(--bg-subtle)]"
              style={{
                borderColor:
                  confirmAction === "clear"
                    ? "var(--warn-border)"
                    : "var(--border-hairline)",
                color:
                  confirmAction === "clear"
                    ? "var(--warn-ink)"
                    : "var(--text-secondary)",
              }}
            >
              <Eraser className="h-3.5 w-3.5" />
            </button>
          )}

          <button
            type="button"
            onClick={() =>
              setConfirmAction(confirmAction === "delete" ? null : "delete")
            }
            title="Delete profile"
            aria-label={`Delete ${profile.name}`}
            className="rounded-lg border p-1.5 transition-colors hover:bg-[var(--danger-soft)]"
            style={{
              borderColor:
                confirmAction === "delete"
                  ? "var(--danger-border)"
                  : "var(--border-hairline)",
              color: "var(--danger)",
            }}
          >
            <Trash2 className="h-3.5 w-3.5" />
          </button>
        </div>
      </div>

      {confirmAction && (
        <div
          className="mt-3 flex flex-wrap items-center justify-between gap-2 rounded-lg border px-3 py-2 text-xs"
          style={{
            backgroundColor:
              confirmAction === "delete"
                ? "var(--danger-soft)"
                : "var(--warn-soft)",
            borderColor:
              confirmAction === "delete"
                ? "var(--danger-border)"
                : "var(--warn-border)",
            color:
              confirmAction === "delete"
                ? "var(--danger-ink)"
                : "var(--warn-ink)",
          }}
        >
          <span>
            {confirmAction === "delete"
              ? `Remove profile “${profile.name}” and its stored auth snapshot?`
              : `Clear saved auth for “${profile.name}”?${
                  isActive ? " This also clears Antigravity’s live auth file." : ""
                }`}
          </span>
          <div className="flex items-center gap-1.5">
            <button
              type="button"
              onClick={() => setConfirmAction(null)}
              disabled={busyAction}
              className="rounded-md px-2.5 py-1 font-medium transition-colors hover:bg-black/5"
            >
              Cancel
            </button>
            <button
              type="button"
              onClick={() => void runConfirmed()}
              disabled={busyAction}
              className="rounded-md px-2.5 py-1 font-medium text-white transition-colors hover:opacity-90 disabled:opacity-50"
              style={{
                backgroundColor:
                  confirmAction === "delete"
                    ? "var(--danger)"
                    : "var(--warn-ink)",
              }}
            >
              {busyAction
                ? "Working…"
                : confirmAction === "delete"
                  ? "Delete"
                  : "Clear Auth"}
            </button>
          </div>
        </div>
      )}
    </article>
  );
}
