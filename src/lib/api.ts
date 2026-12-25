import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { open, save } from "@tauri-apps/plugin-dialog";
import { openPath } from "@tauri-apps/plugin-opener";
import type {
  AppSnapshot,
  CreateProfileMode,
  ProcessStatus,
  Profile,
  Settings,
  SwitchResult,
  SyncOutcome,
} from "../types";

export function isTauriRuntime(): boolean {
  return (
    typeof window !== "undefined" &&
    ("__TAURI_INTERNALS__" in window || "__TAURI__" in window)
  );
}

// Lightweight preview fallback so `pnpm dev` in a normal browser still renders a realistic UI.
let previewState: AppSnapshot = {
  active_profile_id: "demo-work",
  profiles: [
    {
      id: "demo-work",
      name: "Work",
      note: "Primary daily account",
      created_at: new Date(Date.now() - 86400_000 * 12).toISOString(),
      last_used_at: new Date(Date.now() - 180_000).toISOString(),
      last_synced_at: new Date(Date.now() - 180_000).toISOString(),
      has_auth: true,
      email: "alex.chen@company.dev",
      auth_method: "oauth",
      token_expiry: new Date(Date.now() + 3400_000).toISOString(),
      auth_sha256: "a4f9c2e8b1d07732",
    },
    {
      id: "demo-personal",
      name: "Personal",
      note: "Side projects",
      created_at: new Date(Date.now() - 86400_000 * 5).toISOString(),
      last_used_at: new Date(Date.now() - 86400_000).toISOString(),
      last_synced_at: new Date(Date.now() - 86400_000).toISOString(),
      has_auth: true,
      email: "alex@example.org",
      auth_method: "oauth",
      token_expiry: new Date(Date.now() - 600_000).toISOString(),
      auth_sha256: "8d21e4ab90cc1140",
    },
    {
      id: "demo-fresh",
      name: "Sandbox",
      note: "Empty slot for manual sign-in",
      created_at: new Date(Date.now() - 3600_000).toISOString(),
      last_used_at: null,
      last_synced_at: null,
      has_auth: false,
      email: null,
      auth_method: null,
      token_expiry: null,
      auth_sha256: null,
    },
  ],
  settings: {
    auth_file_path: "~/.gemini/jetski-standalone-oauth-token",
    credential_scope_path: "~/.config/antigravity/credential-user-scope",
    app_storage_path: "~/.config/Antigravity/app_storage.json",
    launch_command: "antigravity",
    clean_companion_state: true,
    close_behavior: "ask",
    reopen_behavior: "always",
    theme: "system",
    mask_emails: false,
  },
  live_auth: {
    exists: true,
    path: "/home/user/.gemini/jetski-standalone-oauth-token",
    email: "alex.chen@company.dev",
    auth_method: "oauth",
    token_expiry: new Date(Date.now() + 3400_000).toISOString(),
    sha256: "a4f9c2e8b1d07732",
    modified_at: new Date(Date.now() - 180_000).toISOString(),
    synced_with_active: true,
    email_mismatch: false,
    matches_profile_id: "demo-work",
  },
  process: {
    running: true,
    app_pids: [8750],
    language_server_pids: [8837],
    total_count: 2,
  },
  config_dir: "/home/user/.config/antigravity-switcher",
};

function clonePreview(): AppSnapshot {
  return structuredClone(previewState);
}

export async function getState(): Promise<AppSnapshot> {
  if (!isTauriRuntime()) return clonePreview();
  return invoke<AppSnapshot>("get_state");
}

export async function syncActiveProfile(): Promise<[SyncOutcome, AppSnapshot]> {
  if (!isTauriRuntime()) {
    return [
      {
        changed: false,
        synced_profile_id: previewState.active_profile_id,
        email: previewState.live_auth.email,
        email_mismatch: false,
        message: "Already in sync",
      },
      clonePreview(),
    ];
  }
  return invoke<[SyncOutcome, AppSnapshot]>("sync_active_profile");
}

export async function overwriteActiveProfileFromLive(): Promise<
  [SyncOutcome, AppSnapshot]
> {
  if (!isTauriRuntime()) {
    return [
      {
        changed: true,
        synced_profile_id: previewState.active_profile_id,
        email: previewState.live_auth.email,
        email_mismatch: false,
        message: "Updated active profile from live auth file",
      },
      clonePreview(),
    ];
  }
  return invoke<[SyncOutcome, AppSnapshot]>("overwrite_active_profile_from_live");
}

export async function createProfile(
  name: string,
  note: string,
  mode: CreateProfileMode,
): Promise<[Profile, AppSnapshot]> {
  if (!isTauriRuntime()) {
    const profile: Profile = {
      id: `demo-${Date.now()}`,
      name: name.trim(),
      note: note.trim(),
      created_at: new Date().toISOString(),
      last_used_at: null,
      last_synced_at: mode.mode === "empty" ? null : new Date().toISOString(),
      has_auth: mode.mode !== "empty",
      email: mode.mode === "capture_live" ? previewState.live_auth.email : null,
      auth_method: mode.mode === "empty" ? null : "oauth",
      token_expiry: null,
      auth_sha256: mode.mode === "empty" ? null : "preview-hash",
    };
    previewState.profiles.push(profile);
    return [profile, clonePreview()];
  }
  return invoke<[Profile, AppSnapshot]>("create_profile", { name, note, mode });
}

export async function updateProfile(
  id: string,
  name: string,
  note: string,
): Promise<[Profile, AppSnapshot]> {
  if (!isTauriRuntime()) {
    const p = previewState.profiles.find((x) => x.id === id);
    if (!p) throw new Error("Profile not found");
    p.name = name.trim();
    p.note = note.trim();
    return [structuredClone(p), clonePreview()];
  }
  return invoke<[Profile, AppSnapshot]>("update_profile", { id, name, note });
}

export async function importAuthIntoProfile(
  id: string,
  path: string,
): Promise<[Profile, AppSnapshot]> {
  if (!isTauriRuntime()) {
    const p = previewState.profiles.find((x) => x.id === id);
    if (!p) throw new Error("Profile not found");
    p.has_auth = true;
    p.email = "imported@example.com";
    p.last_synced_at = new Date().toISOString();
    return [structuredClone(p), clonePreview()];
  }
  return invoke<[Profile, AppSnapshot]>("import_auth_into_profile", { id, path });
}

export async function clearProfileAuth(
  id: string,
  clearLiveIfActive: boolean,
): Promise<[Profile, AppSnapshot]> {
  if (!isTauriRuntime()) {
    const p = previewState.profiles.find((x) => x.id === id);
    if (!p) throw new Error("Profile not found");
    p.has_auth = false;
    p.email = null;
    p.auth_method = null;
    p.token_expiry = null;
    p.auth_sha256 = null;
    p.last_synced_at = null;
    if (clearLiveIfActive && previewState.active_profile_id === id) {
      previewState.live_auth.exists = false;
      previewState.live_auth.email = null;
      previewState.live_auth.synced_with_active = true;
    }
    return [structuredClone(p), clonePreview()];
  }
  return invoke<[Profile, AppSnapshot]>("clear_profile_auth", {
    id,
    clearLiveIfActive,
  });
}

export async function deleteProfile(id: string): Promise<AppSnapshot> {
  if (!isTauriRuntime()) {
    previewState.profiles = previewState.profiles.filter((x) => x.id !== id);
    if (previewState.active_profile_id === id) {
      previewState.active_profile_id = null;
    }
    return clonePreview();
  }
  return invoke<AppSnapshot>("delete_profile", { id });
}

export async function switchProfile(params: {
  targetId: string;
  closeRunning: boolean;
  forceClose: boolean;
  reopen: boolean;
}): Promise<SwitchResult> {
  if (!isTauriRuntime()) {
    const target = previewState.profiles.find((x) => x.id === params.targetId);
    if (!target) throw new Error("Profile not found");
    previewState.active_profile_id = target.id;
    target.last_used_at = new Date().toISOString();
    previewState.live_auth.exists = target.has_auth;
    previewState.live_auth.email = target.email;
    previewState.live_auth.synced_with_active = true;
    previewState.live_auth.email_mismatch = false;
    previewState.process.running = params.reopen;
    previewState.process.total_count = params.reopen ? 2 : 0;
    return {
      snapshot: clonePreview(),
      switched_to_empty: !target.has_auth,
      reopened: params.reopen,
      backup_created: null,
    };
  }
  return invoke<SwitchResult>("switch_profile", {
    targetId: params.targetId,
    closeRunning: params.closeRunning,
    forceClose: params.forceClose,
    reopen: params.reopen,
  });
}

export async function checkAntigravityProcesses(): Promise<ProcessStatus> {
  if (!isTauriRuntime()) return structuredClone(previewState.process);
  return invoke<ProcessStatus>("check_antigravity_processes");
}

export async function stopAntigravity(force: boolean): Promise<AppSnapshot> {
  if (!isTauriRuntime()) {
    previewState.process = {
      running: false,
      app_pids: [],
      language_server_pids: [],
      total_count: 0,
    };
    return clonePreview();
  }
  return invoke<AppSnapshot>("stop_antigravity", { force });
}

export async function startAntigravity(): Promise<AppSnapshot> {
  if (!isTauriRuntime()) {
    previewState.process = {
      running: true,
      app_pids: [9910],
      language_server_pids: [9942],
      total_count: 2,
    };
    return clonePreview();
  }
  return invoke<AppSnapshot>("start_antigravity");
}

export async function updateSettings(settings: Settings): Promise<AppSnapshot> {
  if (!isTauriRuntime()) {
    previewState.settings = structuredClone(settings);
    return clonePreview();
  }
  return invoke<AppSnapshot>("update_settings", { settings });
}

export async function exportProfileAuth(
  id: string,
  destination: string,
): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke<void>("export_profile_auth", { id, destination });
}

export async function exportBackup(destination: string): Promise<number> {
  if (!isTauriRuntime()) return previewState.profiles.length;
  return invoke<number>("export_backup", { destination });
}

export async function importBackup(
  source: string,
): Promise<[number, AppSnapshot]> {
  if (!isTauriRuntime()) return [0, clonePreview()];
  return invoke<[number, AppSnapshot]>("import_backup", { source });
}

export async function pickJsonFile(title: string): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  const selected = await open({
    title,
    multiple: false,
    directory: false,
  });
  return typeof selected === "string" ? selected : null;
}

export async function pickSaveFile(
  title: string,
  defaultPath: string,
): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  const selected = await save({
    title,
    defaultPath,
  });
  return typeof selected === "string" ? selected : null;
}

export async function openFolder(path: string): Promise<void> {
  if (!isTauriRuntime()) return;
  await openPath(path);
}

export async function subscribeEvents(handlers: {
  onStateChanged: (snapshot: AppSnapshot) => void;
  onAutoSyncNotice: (message: string) => void;
  onTraySwitchRequested: (profileId: string) => void;
}): Promise<() => void> {
  if (!isTauriRuntime()) return () => {};
  const unlisteners: UnlistenFn[] = [];
  unlisteners.push(
    await listen<AppSnapshot>("state-changed", (event) => {
      handlers.onStateChanged(event.payload);
    }),
  );
  unlisteners.push(
    await listen<string>("auto-sync-notice", (event) => {
      handlers.onAutoSyncNotice(event.payload);
    }),
  );
  unlisteners.push(
    await listen<string>("tray-switch-requested", (event) => {
      handlers.onTraySwitchRequested(event.payload);
    }),
  );
  return () => {
    for (const unlisten of unlisteners) {
      unlisten();
    }
  };
}
