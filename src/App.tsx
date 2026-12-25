import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  AlertCircle,
  CheckCircle2,
  Eye,
  EyeOff,
  Moon,
  Play,
  Plus,
  RefreshCw,
  Search,
  Settings as SettingsIcon,
  Square,
  Sun,
  Monitor,
  UserPlus,
} from "lucide-react";
import type {
  AppSnapshot,
  CreateProfileMode,
  Profile,
  Settings,
  ThemeMode,
} from "./types";
import {
  clearProfileAuth,
  createProfile,
  deleteProfile,
  exportProfileAuth,
  getState,
  importAuthIntoProfile,
  overwriteActiveProfileFromLive,
  pickJsonFile,
  pickSaveFile,
  startAntigravity,
  stopAntigravity,
  subscribeEvents,
  switchProfile,
  syncActiveProfile,
  updateProfile,
  updateSettings,
} from "./lib/api";
import { formatError, maskEmail, shortenHomePath } from "./lib/format";
import { ProfileCard } from "./components/ProfileCard";
import { ProfileModal } from "./components/ProfileModal";
import { CloseAppModal } from "./components/CloseAppModal";
import { SettingsModal } from "./components/SettingsModal";

function applyThemeMode(mode: ThemeMode) {
  const root = document.documentElement;
  const prefersDark = window.matchMedia("(prefers-color-scheme: dark)").matches;
  const isDark = mode === "dark" || (mode === "system" && prefersDark);
  root.classList.toggle("dark", isDark);
  const meta = document.querySelector('meta[name="theme-color"]');
  if (meta) {
    meta.setAttribute("content", isDark ? "#0e1116" : "#f5f6f8");
  }
}

export default function App() {
  const [snapshot, setSnapshot] = useState<AppSnapshot | null>(null);
  const [loading, setLoading] = useState(true);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [search, setSearch] = useState("");
  const [syncing, setSyncing] = useState(false);
  const [switchingId, setSwitchingId] = useState<string | null>(null);
  const [processBusy, setProcessBusy] = useState(false);

  // Modals
  const [profileModalOpen, setProfileModalOpen] = useState(false);
  const [editingProfile, setEditingProfile] = useState<Profile | null>(null);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [pendingSwitchTarget, setPendingSwitchTarget] =
    useState<Profile | null>(null);
  const [closeModalError, setCloseModalError] = useState<string | null>(null);

  // Toast feedback
  const [toast, setToast] = useState<{
    kind: "ok" | "error";
    text: string;
  } | null>(null);
  const toastTimer = useRef<number | null>(null);

  const showToast = useCallback((text: string, kind: "ok" | "error" = "ok") => {
    setToast({ kind, text });
    if (toastTimer.current !== null) window.clearTimeout(toastTimer.current);
    toastTimer.current = window.setTimeout(() => setToast(null), 4500);
  }, []);

  const refreshState = useCallback(async () => {
    try {
      const next = await getState();
      setSnapshot(next);
      setLoadError(null);
    } catch (err) {
      setLoadError(formatError(err));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void refreshState();
  }, [refreshState]);

  // Apply theme whenever settings.theme or system preference changes.
  useEffect(() => {
    const mode = snapshot?.settings.theme ?? "system";
    applyThemeMode(mode);
    if (mode !== "system") return;
    const mq = window.matchMedia("(prefers-color-scheme: dark)");
    const listener = () => applyThemeMode("system");
    mq.addEventListener("change", listener);
    return () => mq.removeEventListener("change", listener);
  }, [snapshot?.settings.theme]);

  // Execute the actual switch command.
  const executeSwitch = useCallback(
    async (
      target: Profile,
      opts: { closeRunning: boolean; forceClose: boolean; reopen: boolean },
    ) => {
      setSwitchingId(target.id);
      setCloseModalError(null);
      try {
        const result = await switchProfile({
          targetId: target.id,
          closeRunning: opts.closeRunning,
          forceClose: opts.forceClose,
          reopen: opts.reopen,
        });
        setSnapshot(result.snapshot);
        setPendingSwitchTarget(null);

        if (result.switched_to_empty) {
          showToast(
            result.reopened
              ? `Switched to “${target.name}” (empty) and launched Antigravity — sign in manually to save.`
              : `Switched to “${target.name}” (empty). Launch Antigravity and sign in manually — it will save here automatically.`,
          );
        } else {
          showToast(
            result.reopened
              ? `Switched to “${target.name}” and reopened Antigravity.`
              : `Switched to “${target.name}”.`,
          );
        }
      } catch (err) {
        const msg = formatError(err);
        if (msg.startsWith("ANTIGRAVITY_RUNNING:")) {
          setPendingSwitchTarget(target);
        } else if (pendingSwitchTarget) {
          setCloseModalError(msg);
        } else {
          showToast(msg, "error");
        }
      } finally {
        setSwitchingId(null);
      }
    },
    [pendingSwitchTarget, showToast],
  );

  const requestSwitch = useCallback(
    async (target: Profile, currentSnapshot?: AppSnapshot | null) => {
      const snap = currentSnapshot ?? snapshot;
      if (!snap) return;

      const { close_behavior, reopen_behavior } = snap.settings;
      const isRunning = snap.process.running;

      if (isRunning && close_behavior === "ask") {
        setCloseModalError(null);
        setPendingSwitchTarget(target);
        return;
      }

      if (isRunning && reopen_behavior === "ask") {
        setCloseModalError(null);
        setPendingSwitchTarget(target);
        return;
      }

      await executeSwitch(target, {
        closeRunning: isRunning,
        forceClose: close_behavior === "force",
        reopen: reopen_behavior === "always",
      });
    },
    [snapshot, executeSwitch],
  );

  // Subscribe to backend watcher & tray events.
  const latestSnapshotRef = useRef<AppSnapshot | null>(null);
  latestSnapshotRef.current = snapshot;

  useEffect(() => {
    let cleanup: (() => void) | undefined;
    void subscribeEvents({
      onStateChanged: (next) => setSnapshot(next),
      onAutoSyncNotice: (msg) => showToast(msg, "ok"),
      onTraySwitchRequested: (profileId) => {
        const snap = latestSnapshotRef.current;
        const target = snap?.profiles.find((p) => p.id === profileId);
        if (target) {
          setCloseModalError(null);
          setPendingSwitchTarget(target);
        }
      },
    }).then((unlisten) => {
      cleanup = unlisten;
    });
    return () => cleanup?.();
  }, [showToast]);

  const activeProfile = useMemo(() => {
    if (!snapshot?.active_profile_id) return null;
    return (
      snapshot.profiles.find((p) => p.id === snapshot.active_profile_id) ?? null
    );
  }, [snapshot]);

  const sortedProfiles = useMemo(() => {
    if (!snapshot) return [];
    const q = search.trim().toLowerCase();
    const filtered = q
      ? snapshot.profiles.filter(
          (p) =>
            p.name.toLowerCase().includes(q) ||
            p.note.toLowerCase().includes(q) ||
            (p.email?.toLowerCase().includes(q) ?? false),
        )
      : snapshot.profiles;

    return [...filtered].sort((a, b) => {
      if (a.id === snapshot.active_profile_id) return -1;
      if (b.id === snapshot.active_profile_id) return 1;
      const aTime = a.last_used_at ? Date.parse(a.last_used_at) : 0;
      const bTime = b.last_used_at ? Date.parse(b.last_used_at) : 0;
      if (aTime !== bTime) return bTime - aTime;
      return Date.parse(b.created_at) - Date.parse(a.created_at);
    });
  }, [snapshot, search]);

  const handleManualSync = async () => {
    setSyncing(true);
    try {
      const [outcome, next] = await syncActiveProfile();
      setSnapshot(next);
      if (outcome.changed && outcome.message) {
        showToast(outcome.message);
      } else if (outcome.email_mismatch && outcome.message) {
        showToast(outcome.message, "error");
      } else {
        showToast("Checked live auth file — everything is up to date.");
      }
    } catch (err) {
      showToast(formatError(err), "error");
    } finally {
      setSyncing(false);
    }
  };

  const handleCreateProfile = async (params: {
    name: string;
    note: string;
    mode: CreateProfileMode;
    switchImmediately: boolean;
  }) => {
    const [created, next] = await createProfile(
      params.name,
      params.note,
      params.mode,
    );
    setSnapshot(next);
    if (params.switchImmediately) {
      await requestSwitch(created, next);
    } else {
      showToast(
        created.has_auth
          ? `Created profile “${created.name}”.`
          : `Created empty profile “${created.name}”. Switch to it to sign in manually.`,
      );
    }
  };

  const handleUpdateProfile = async (
    id: string,
    name: string,
    note: string,
  ) => {
    const [updated, next] = await updateProfile(id, name, note);
    setSnapshot(next);
    showToast(`Updated profile “${updated.name}”.`);
  };

  const handleImportAuthIntoProfile = async (profile: Profile) => {
    const picked = await pickJsonFile(
      `Import auth file into “${profile.name}”`,
    );
    if (!picked) return;
    try {
      const [updated, next] = await importAuthIntoProfile(profile.id, picked);
      setSnapshot(next);
      showToast(`Imported auth file into “${updated.name}”.`);
    } catch (err) {
      showToast(formatError(err), "error");
    }
  };

  const handleExportProfileAuth = async (profile: Profile) => {
    const safeName = profile.name
      .toLowerCase()
      .replace(/[^a-z0-9-_]+/g, "-")
      .replace(/^-|-$/g, "");
    const dest = await pickSaveFile(
      `Export auth file for “${profile.name}”`,
      `${safeName || "profile"}-jetski-oauth-token.json`,
    );
    if (!dest) return;
    try {
      await exportProfileAuth(profile.id, dest);
      showToast(`Exported auth file for “${profile.name}”.`);
    } catch (err) {
      showToast(formatError(err), "error");
    }
  };

  const handleClearAuth = async (profile: Profile) => {
    const isActive = snapshot?.active_profile_id === profile.id;
    try {
      if (isActive && snapshot?.process.running) {
        showToast(
          "Close Antigravity first before clearing the active profile’s live auth.",
          "error",
        );
        return;
      }
      const [, next] = await clearProfileAuth(profile.id, isActive);
      setSnapshot(next);
      showToast(
        isActive
          ? `Cleared auth for “${profile.name}” and removed live auth file.`
          : `Cleared saved auth for “${profile.name}”.`,
      );
    } catch (err) {
      showToast(formatError(err), "error");
    }
  };

  const handleDeleteProfile = async (profile: Profile) => {
    try {
      const next = await deleteProfile(profile.id);
      setSnapshot(next);
      showToast(`Deleted profile “${profile.name}”.`);
    } catch (err) {
      showToast(formatError(err), "error");
    }
  };

  const handleToggleMask = async () => {
    if (!snapshot) return;
    try {
      const next = await updateSettings({
        ...snapshot.settings,
        mask_emails: !snapshot.settings.mask_emails,
      });
      setSnapshot(next);
    } catch (err) {
      showToast(formatError(err), "error");
    }
  };

  const handleCycleTheme = async () => {
    if (!snapshot) return;
    const order: ThemeMode[] = ["system", "light", "dark"];
    const nextTheme =
      order[(order.indexOf(snapshot.settings.theme) + 1) % order.length];
    try {
      const next = await updateSettings({
        ...snapshot.settings,
        theme: nextTheme,
      });
      setSnapshot(next);
    } catch (err) {
      showToast(formatError(err), "error");
    }
  };

  const handleLaunch = async () => {
    setProcessBusy(true);
    try {
      const next = await startAntigravity();
      setSnapshot(next);
      showToast("Launched Antigravity.");
    } catch (err) {
      showToast(formatError(err), "error");
    } finally {
      setProcessBusy(false);
    }
  };

  const handleStop = async () => {
    setProcessBusy(true);
    try {
      const next = await stopAntigravity(false);
      setSnapshot(next);
      showToast("Closed Antigravity.");
    } catch (err) {
      showToast(formatError(err), "error");
    } finally {
      setProcessBusy(false);
    }
  };

  const handleConfirmCloseAndSwitch = async (opts: {
    forceClose: boolean;
    reopen: boolean;
    rememberChoice: boolean;
  }) => {
    if (!pendingSwitchTarget || !snapshot) return;
    if (opts.rememberChoice) {
      try {
        const updated = await updateSettings({
          ...snapshot.settings,
          close_behavior: opts.forceClose ? "force" : "graceful",
          reopen_behavior: opts.reopen ? "always" : "never",
        });
        setSnapshot(updated);
      } catch {
        // Non-fatal: still proceed with the switch.
      }
    }
    await executeSwitch(pendingSwitchTarget, {
      closeRunning: true,
      forceClose: opts.forceClose,
      reopen: opts.reopen,
    });
  };

  const handleSaveLiveAsNewProfile = async () => {
    if (!snapshot) return;
    const emailPrefix =
      snapshot.live_auth.email?.split("@")[0]?.trim() || "Account";
    let candidate = emailPrefix;
    let suffix = 2;
    while (
      snapshot.profiles.some(
        (p) => p.name.toLowerCase() === candidate.toLowerCase(),
      )
    ) {
      candidate = `${emailPrefix} ${suffix++}`;
    }
    try {
      const [created, next] = await createProfile(candidate, "", {
        mode: "capture_live",
      });
      setSnapshot(next);
      showToast(`Saved current live session as “${created.name}”.`);
    } catch (err) {
      showToast(formatError(err), "error");
    }
  };

  const handleOverwriteActiveFromLive = async () => {
    try {
      const [outcome, next] = await overwriteActiveProfileFromLive();
      setSnapshot(next);
      if (outcome.message) showToast(outcome.message);
    } catch (err) {
      showToast(formatError(err), "error");
    }
  };

  const themeIcon =
    snapshot?.settings.theme === "dark" ? (
      <Moon className="h-4 w-4" />
    ) : snapshot?.settings.theme === "light" ? (
      <Sun className="h-4 w-4" />
    ) : (
      <Monitor className="h-4 w-4" />
    );

  const maskEmails = snapshot?.settings.mask_emails ?? false;

  return (
    <div className="flex min-h-full flex-col">
      {/* Header bar */}
      <header
        className="sticky top-0 z-30 border-b"
        style={{
          backgroundColor: "var(--bg-surface)",
          borderColor: "var(--border-hairline)",
        }}
      >
        <div className="mx-auto flex h-14 max-w-4xl items-center justify-between gap-3 px-4 sm:px-6">
          <div className="flex min-w-0 items-center gap-2.5">
            <img
              src="/logo.svg"
              alt=""
              aria-hidden="true"
              className="h-7 w-7 shrink-0 rounded-lg"
            />
            <div className="min-w-0">
              <h1 className="truncate text-sm font-semibold tracking-tight">
                Antigravity Switcher
              </h1>
            </div>
          </div>

          <div className="flex items-center gap-2">
            {/* Process status pill + Launch/Stop */}
            {snapshot && (
              <div
                className="flex items-center gap-1.5 rounded-lg border px-2.5 py-1 text-xs"
                style={{
                  borderColor: "var(--border-hairline)",
                  backgroundColor: "var(--bg-canvas)",
                }}
              >
                <span
                  className="h-2 w-2 rounded-full"
                  style={{
                    backgroundColor: snapshot.process.running
                      ? "var(--accent)"
                      : "var(--text-muted)",
                  }}
                  aria-hidden="true"
                />
                <span className="hidden font-medium sm:inline">
                  {snapshot.process.running ? "Running" : "Stopped"}
                </span>
                {snapshot.process.running ? (
                  <button
                    type="button"
                    onClick={handleStop}
                    disabled={processBusy}
                    title="Gracefully close Antigravity"
                    className="ml-1 inline-flex items-center gap-1 rounded px-1.5 py-0.5 text-[11px] font-medium transition-colors hover:bg-[var(--bg-hover)] disabled:opacity-50"
                    style={{ color: "var(--text-secondary)" }}
                  >
                    <Square className="h-2.5 w-2.5 fill-current" />
                    Close
                  </button>
                ) : (
                  <button
                    type="button"
                    onClick={handleLaunch}
                    disabled={processBusy}
                    title="Launch Antigravity"
                    className="ml-1 inline-flex items-center gap-1 rounded px-1.5 py-0.5 text-[11px] font-medium transition-colors hover:bg-[var(--bg-hover)] disabled:opacity-50"
                    style={{ color: "var(--accent-ink)" }}
                  >
                    <Play className="h-2.5 w-2.5 fill-current" />
                    Launch
                  </button>
                )}
              </div>
            )}

            <button
              type="button"
              onClick={handleToggleMask}
              title={maskEmails ? "Show emails" : "Mask emails"}
              aria-label={maskEmails ? "Show emails" : "Mask emails"}
              className="rounded-lg border p-2 transition-colors hover:bg-[var(--bg-subtle)]"
              style={{
                borderColor: "var(--border-hairline)",
                color: "var(--text-secondary)",
              }}
            >
              {maskEmails ? (
                <EyeOff className="h-4 w-4" />
              ) : (
                <Eye className="h-4 w-4" />
              )}
            </button>

            <button
              type="button"
              onClick={handleCycleTheme}
              title={`Theme: ${snapshot?.settings.theme ?? "system"}`}
              aria-label="Cycle theme"
              className="rounded-lg border p-2 transition-colors hover:bg-[var(--bg-subtle)]"
              style={{
                borderColor: "var(--border-hairline)",
                color: "var(--text-secondary)",
              }}
            >
              {themeIcon}
            </button>

            <button
              type="button"
              onClick={() => setSettingsOpen(true)}
              title="Settings"
              aria-label="Open settings"
              className="rounded-lg border p-2 transition-colors hover:bg-[var(--bg-subtle)]"
              style={{
                borderColor: "var(--border-hairline)",
                color: "var(--text-secondary)",
              }}
            >
              <SettingsIcon className="h-4 w-4" />
            </button>

            <button
              type="button"
              onClick={() => {
                setEditingProfile(null);
                setProfileModalOpen(true);
              }}
              className="inline-flex items-center gap-1.5 rounded-lg px-3.5 py-2 text-xs font-medium transition-colors hover:bg-[var(--accent-solid-hover)]"
              style={{
                backgroundColor: "var(--accent-solid)",
                color: "var(--accent-on-solid)",
              }}
            >
              <Plus className="h-3.5 w-3.5" />
              New Profile
            </button>
          </div>
        </div>
      </header>

      {/* Main content */}
      <main className="mx-auto w-full max-w-4xl flex-1 space-y-6 px-4 py-6 sm:px-6">
        {loading && !snapshot ? (
          <div
            className="rounded-xl border p-8 text-center text-sm"
            style={{
              backgroundColor: "var(--bg-surface)",
              borderColor: "var(--border-hairline)",
              color: "var(--text-muted)",
            }}
          >
            Loading profiles…
          </div>
        ) : loadError && !snapshot ? (
          <div
            role="alert"
            className="rounded-xl border p-5 text-sm"
            style={{
              backgroundColor: "var(--danger-soft)",
              borderColor: "var(--danger-border)",
              color: "var(--danger-ink)",
            }}
          >
            <p className="font-medium">Could not load Antigravity Switcher</p>
            <p className="mt-1 opacity-90">{loadError}</p>
            <button
              type="button"
              onClick={() => void refreshState()}
              className="mt-3 rounded-lg bg-white/80 px-3 py-1.5 text-xs font-medium text-black"
            >
              Retry
            </button>
          </div>
        ) : (
          snapshot && (
            <>
              {/* Live auth status strip */}
              <section
                aria-label="Active auth status"
                className="rounded-xl border p-4"
                style={{
                  backgroundColor: "var(--bg-surface)",
                  borderColor: snapshot.live_auth.email_mismatch
                    ? "var(--warn-border)"
                    : "var(--border-hairline)",
                  boxShadow: "var(--shadow-card)",
                }}
              >
                <div className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
                  <div className="min-w-0 space-y-1">
                    <div className="flex flex-wrap items-center gap-2">
                      <span
                        className="text-xs font-semibold uppercase tracking-wider"
                        style={{ color: "var(--text-muted)" }}
                      >
                        Active slot
                      </span>
                      {activeProfile ? (
                        <span className="text-sm font-semibold">
                          {activeProfile.name}
                        </span>
                      ) : (
                        <span
                          className="text-sm font-medium"
                          style={{ color: "var(--text-secondary)" }}
                        >
                          None selected
                        </span>
                      )}

                      {activeProfile && !activeProfile.has_auth && (
                        <span
                          className="rounded-md px-2 py-0.5 text-xs font-medium"
                          style={{
                            backgroundColor: "var(--warn-soft)",
                            color: "var(--warn-ink)",
                          }}
                        >
                          Awaiting manual sign-in
                        </span>
                      )}

                      {activeProfile &&
                        activeProfile.has_auth &&
                        snapshot.live_auth.synced_with_active && (
                          <span
                            className="inline-flex items-center gap-1 rounded-md px-2 py-0.5 text-xs font-medium"
                            style={{
                              backgroundColor: "var(--accent-soft)",
                              color: "var(--accent-ink)",
                            }}
                          >
                            <CheckCircle2 className="h-3 w-3" />
                            Synced
                          </span>
                        )}
                    </div>

                    <p
                      className="font-mono-code truncate text-xs"
                      style={{ color: "var(--text-muted)" }}
                      title={snapshot.live_auth.path}
                    >
                      {shortenHomePath(snapshot.live_auth.path)}
                      {" · "}
                      {snapshot.live_auth.exists
                        ? snapshot.live_auth.email
                          ? maskEmails
                            ? maskEmail(snapshot.live_auth.email)
                            : snapshot.live_auth.email
                          : "Auth file present"
                        : "No auth file (logged out)"}
                    </p>
                  </div>

                  <div className="flex shrink-0 flex-wrap items-center gap-2">
                    {activeProfile &&
                      !activeProfile.has_auth &&
                      !snapshot.process.running && (
                        <button
                          type="button"
                          onClick={handleLaunch}
                          disabled={processBusy}
                          className="inline-flex items-center gap-1.5 rounded-lg px-3 py-1.5 text-xs font-medium transition-colors hover:bg-[var(--accent-solid-hover)] disabled:opacity-50"
                          style={{
                            backgroundColor: "var(--accent-solid)",
                            color: "var(--accent-on-solid)",
                          }}
                        >
                          <Play className="h-3 w-3 fill-current" />
                          Launch to Sign In
                        </button>
                      )}

                    <button
                      type="button"
                      onClick={handleManualSync}
                      disabled={syncing}
                      className="inline-flex items-center gap-1.5 rounded-lg border px-3 py-1.5 text-xs font-medium transition-colors hover:bg-[var(--bg-subtle)] disabled:opacity-50"
                      style={{
                        borderColor: "var(--border-hairline)",
                        color: "var(--text-secondary)",
                      }}
                    >
                      <RefreshCw
                        className={`h-3.5 w-3.5 ${syncing ? "animate-spin" : ""}`}
                      />
                      {syncing ? "Syncing…" : "Sync Now"}
                    </button>
                  </div>
                </div>

                {/* Email mismatch protection notice */}
                {snapshot.live_auth.email_mismatch && activeProfile && (
                  <div
                    className="mt-3 flex flex-col gap-2.5 rounded-lg border px-3.5 py-2.5 text-xs sm:flex-row sm:items-center sm:justify-between"
                    style={{
                      backgroundColor: "var(--warn-soft)",
                      borderColor: "var(--warn-border)",
                      color: "var(--warn-ink)",
                    }}
                  >
                    <div className="flex items-start gap-2">
                      <AlertCircle className="mt-0.5 h-4 w-4 shrink-0" />
                      <span>
                        Live auth file now belongs to{" "}
                        <strong className="font-mono-code font-semibold">
                          {snapshot.live_auth.email
                            ? maskEmails
                              ? maskEmail(snapshot.live_auth.email)
                              : snapshot.live_auth.email
                            : "another account"}
                        </strong>
                        , while active profile “{activeProfile.name}” holds{" "}
                        <strong className="font-mono-code font-semibold">
                          {activeProfile.email
                            ? maskEmails
                              ? maskEmail(activeProfile.email)
                              : activeProfile.email
                            : "a different account"}
                        </strong>
                        . Auto-sync paused so your saved profile isn’t
                        overwritten.
                      </span>
                    </div>
                    <div className="flex shrink-0 items-center gap-1.5">
                      <button
                        type="button"
                        onClick={handleSaveLiveAsNewProfile}
                        className="rounded-md bg-white/80 px-2.5 py-1 font-medium text-neutral-900 transition-colors hover:bg-white"
                      >
                        Save as New
                      </button>
                      <button
                        type="button"
                        onClick={handleOverwriteActiveFromLive}
                        className="rounded-md px-2.5 py-1 font-medium text-white transition-colors hover:opacity-90"
                        style={{ backgroundColor: "var(--warn-ink)" }}
                      >
                        Overwrite “{activeProfile.name}”
                      </button>
                    </div>
                  </div>
                )}

                {/* Unlinked live session notice */}
                {!activeProfile && snapshot.live_auth.exists && (
                  <div
                    className="mt-3 flex flex-wrap items-center justify-between gap-2 rounded-lg border px-3.5 py-2.5 text-xs"
                    style={{
                      backgroundColor: "var(--bg-subtle)",
                      borderColor: "var(--border-hairline)",
                      color: "var(--text-secondary)",
                    }}
                  >
                    <span>
                      A live Antigravity auth file is present but not linked to
                      any active profile.
                    </span>
                    <button
                      type="button"
                      onClick={handleSaveLiveAsNewProfile}
                      className="inline-flex items-center gap-1 rounded-md px-2.5 py-1 font-medium transition-colors hover:bg-[var(--accent-solid-hover)]"
                      style={{
                        backgroundColor: "var(--accent-solid)",
                        color: "var(--accent-on-solid)",
                      }}
                    >
                      <UserPlus className="h-3.5 w-3.5" />
                      Save as Profile
                    </button>
                  </div>
                )}
              </section>

              {/* Profiles list */}
              <section aria-label="Profiles" className="space-y-3">
                <div className="flex flex-wrap items-center justify-between gap-3">
                  <div className="flex items-baseline gap-2">
                    <h2 className="text-sm font-semibold">Profiles</h2>
                    <span
                      className="font-mono-code tabular-nums text-xs"
                      style={{ color: "var(--text-muted)" }}
                    >
                      {snapshot.profiles.length}
                    </span>
                  </div>

                  {snapshot.profiles.length >= 4 && (
                    <div className="relative w-full sm:w-64">
                      <Search
                        className="pointer-events-none absolute top-1/2 left-2.5 h-3.5 w-3.5 -translate-y-1/2"
                        style={{ color: "var(--text-muted)" }}
                      />
                      <input
                        type="search"
                        value={search}
                        onChange={(e) => setSearch(e.target.value)}
                        placeholder="Filter profiles…"
                        aria-label="Filter profiles"
                        className="w-full rounded-lg border py-1.5 pr-3 pl-8 text-xs"
                        style={{
                          backgroundColor: "var(--bg-surface)",
                          borderColor: "var(--border-hairline)",
                          color: "var(--text-primary)",
                        }}
                      />
                    </div>
                  )}
                </div>

                {snapshot.profiles.length === 0 ? (
                  <div
                    className="rounded-xl border border-dashed p-10 text-center"
                    style={{
                      backgroundColor: "var(--bg-surface)",
                      borderColor: "var(--border-strong)",
                    }}
                  >
                    <h3 className="text-sm font-semibold">No profiles yet</h3>
                    <p
                      className="mx-auto mt-1.5 max-w-md text-xs leading-relaxed"
                      style={{ color: "var(--text-secondary)" }}
                    >
                      Create an empty profile, switch into it so Antigravity
                      starts logged out, and sign in manually — your auth file
                      is saved to that profile automatically.
                    </p>
                    <div className="mt-5 flex flex-wrap items-center justify-center gap-2">
                      <button
                        type="button"
                        onClick={() => {
                          setEditingProfile(null);
                          setProfileModalOpen(true);
                        }}
                        className="inline-flex items-center gap-1.5 rounded-lg px-4 py-2 text-xs font-medium transition-colors hover:bg-[var(--accent-solid-hover)]"
                        style={{
                          backgroundColor: "var(--accent-solid)",
                          color: "var(--accent-on-solid)",
                        }}
                      >
                        <Plus className="h-3.5 w-3.5" />
                        Create Profile
                      </button>
                      {snapshot.live_auth.exists && (
                        <button
                          type="button"
                          onClick={handleSaveLiveAsNewProfile}
                          className="inline-flex items-center gap-1.5 rounded-lg border px-4 py-2 text-xs font-medium transition-colors hover:bg-[var(--bg-subtle)]"
                          style={{ borderColor: "var(--border-strong)" }}
                        >
                          <UserPlus className="h-3.5 w-3.5" />
                          Capture Current Session
                        </button>
                      )}
                    </div>
                  </div>
                ) : sortedProfiles.length === 0 ? (
                  <div
                    className="rounded-xl border p-8 text-center text-xs"
                    style={{
                      backgroundColor: "var(--bg-surface)",
                      borderColor: "var(--border-hairline)",
                      color: "var(--text-muted)",
                    }}
                  >
                    No profiles match “{search}”.
                  </div>
                ) : (
                  <div className="space-y-2.5">
                    {sortedProfiles.map((profile) => {
                      const isActive = snapshot.active_profile_id === profile.id;
                      const isOutOfSync =
                        isActive &&
                        profile.has_auth &&
                        !snapshot.live_auth.synced_with_active;
                      return (
                        <ProfileCard
                          key={profile.id}
                          profile={profile}
                          isActive={isActive}
                          isOutOfSync={isOutOfSync}
                          maskEmails={maskEmails}
                          switching={switchingId === profile.id}
                          onSwitch={() => void requestSwitch(profile)}
                          onEdit={() => {
                            setEditingProfile(profile);
                            setProfileModalOpen(true);
                          }}
                          onImportAuth={() =>
                            void handleImportAuthIntoProfile(profile)
                          }
                          onExportAuth={() =>
                            void handleExportProfileAuth(profile)
                          }
                          onClearAuth={() => handleClearAuth(profile)}
                          onDelete={() => handleDeleteProfile(profile)}
                        />
                      );
                    })}
                  </div>
                )}
              </section>
            </>
          )
        )}
      </main>

      {/* Subtle toast notification */}
      <div
        aria-live="polite"
        className="pointer-events-none fixed right-4 bottom-4 left-4 z-50 flex justify-center sm:left-auto"
      >
        {toast && (
          <div
            className="pointer-events-auto max-w-md rounded-lg border px-4 py-2.5 text-xs font-medium shadow-lg"
            style={{
              backgroundColor:
                toast.kind === "error"
                  ? "var(--danger-soft)"
                  : "var(--bg-surface)",
              borderColor:
                toast.kind === "error"
                  ? "var(--danger-border)"
                  : "var(--border-strong)",
              color:
                toast.kind === "error"
                  ? "var(--danger-ink)"
                  : "var(--text-primary)",
            }}
          >
            {toast.text}
          </div>
        )}
      </div>

      {/* Modals */}
      {snapshot && (
        <>
          <ProfileModal
            isOpen={profileModalOpen}
            editingProfile={editingProfile}
            liveAuth={snapshot.live_auth}
            maskEmails={maskEmails}
            onClose={() => {
              setProfileModalOpen(false);
              setEditingProfile(null);
            }}
            onCreate={handleCreateProfile}
            onUpdate={handleUpdateProfile}
          />

          <CloseAppModal
            targetProfile={pendingSwitchTarget}
            processStatus={snapshot.process}
            defaultClose={snapshot.settings.close_behavior}
            defaultReopen={snapshot.settings.reopen_behavior}
            maskEmails={maskEmails}
            busy={switchingId !== null}
            error={closeModalError}
            onCancel={() => {
              setPendingSwitchTarget(null);
              setCloseModalError(null);
            }}
            onConfirm={(opts) => void handleConfirmCloseAndSwitch(opts)}
          />

          <SettingsModal
            isOpen={settingsOpen}
            settings={snapshot.settings}
            configDir={snapshot.config_dir}
            onClose={() => setSettingsOpen(false)}
            onSave={async (nextSettings: Settings) => {
              const updated = await updateSettings(nextSettings);
              setSnapshot(updated);
              showToast("Saved settings.");
            }}
            onBackupImported={async () => {
              await refreshState();
            }}
            onNotify={(msg) => showToast(msg)}
          />
        </>
      )}
    </div>
  );
}
