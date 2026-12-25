use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use chrono::Utc;

use crate::auth_file::{
    atomic_write_private, ensure_private_dir, expand_tilde, file_modified_utc, parse_auth_bytes,
    remove_if_exists, update_app_storage_login_hint, AUTH_FILENAME, SCOPE_FILENAME,
    UNIFIED_AUTH_FILENAME, UNIFIED_SESSION_FILENAME,
};
use crate::models::{
    AppSnapshot, BackupBundle, BackupProfileEntry, CreateProfileMode, LiveAuthStatus,
    ProcessStatus, Profile, Settings, StoreData, SyncOutcome,
};

const STORE_FILENAME: &str = "store.json";
const MAX_BACKUPS: usize = 20;

#[derive(Debug, Clone)]
pub struct SwitchInternalOutcome {
    pub switched_to_empty: bool,
    pub backup_created: Option<String>,
}

pub struct ProfileStore {
    config_dir: PathBuf,
    data: StoreData,
}

impl ProfileStore {
    pub fn load_or_init(config_dir: PathBuf, default_settings: Settings) -> Result<Self> {
        ensure_private_dir(&config_dir)?;
        ensure_private_dir(&config_dir.join("profiles"))?;

        let store_path = config_dir.join(STORE_FILENAME);
        let existed = store_path.exists();

        let data = if existed {
            let raw = fs::read_to_string(&store_path)
                .with_context(|| format!("Failed to read {}", store_path.display()))?;
            serde_json::from_str::<StoreData>(&raw)
                .with_context(|| format!("Failed to parse {}", store_path.display()))?
        } else {
            StoreData::new(default_settings)
        };

        let mut store = Self { config_dir, data };

        if !existed {
            // First launch: if the user is already signed in to Antigravity,
            // safely capture their current session as the initial active profile
            // so switching away can never lose it.
            if let Some(live_path) = store.effective_live_auth_path() {
                if let Ok(bytes) = fs::read(&live_path) {
                    if !bytes.is_empty() {
                        let meta = parse_auth_bytes(&bytes);
                        let filename = store.live_auth_filename(&live_path);
                        let initial_name = meta
                            .email
                            .as_deref()
                            .and_then(|e| e.split('@').next())
                            .filter(|s| !s.is_empty())
                            .unwrap_or("Default")
                            .to_string();
                        if let Ok(profile) = store.create_profile_from_bytes(
                            initial_name,
                            "Captured on first launch".to_string(),
                            Some(&bytes),
                            Some(&filename),
                            store.read_live_scope_bytes().as_deref(),
                        ) {
                            store.data.active_profile_id = Some(profile.id);
                        }
                    }
                }
            }
            store.save()?;
        } else {
            store.reconcile_profile_files()?;
        }

        Ok(store)
    }

    pub fn data(&self) -> &StoreData {
        &self.data
    }

    pub fn auth_file_path(&self) -> PathBuf {
        expand_tilde(&self.data.settings.auth_file_path)
    }

    pub fn credential_scope_path(&self) -> PathBuf {
        expand_tilde(&self.data.settings.credential_scope_path)
    }

    pub fn app_storage_path(&self) -> PathBuf {
        expand_tilde(&self.data.settings.app_storage_path)
    }

    fn auth_dir(&self) -> PathBuf {
        self.auth_file_path()
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."))
    }

    fn unified_auth_path(&self) -> PathBuf {
        self.auth_dir().join(UNIFIED_AUTH_FILENAME)
    }

    fn unified_session_path(&self) -> PathBuf {
        self.auth_dir().join(UNIFIED_SESSION_FILENAME)
    }

    fn legacy_auth_path(&self) -> PathBuf {
        self.auth_dir().join(AUTH_FILENAME)
    }

    fn all_live_auth_paths(&self) -> Vec<PathBuf> {
        let mut paths = vec![
            self.unified_auth_path(),
            self.unified_session_path(),
            self.legacy_auth_path(),
        ];
        let configured = self.auth_file_path();
        if !paths.contains(&configured) {
            paths.push(configured);
        }
        paths
    }

    /// Returns the active live auth file, preferring the newer unified format
    /// (`jetski-standalone-oauth-token-unified`) when both exist.
    fn effective_live_auth_path(&self) -> Option<PathBuf> {
        let candidates = [
            self.unified_auth_path(),
            self.auth_file_path(),
            self.legacy_auth_path(),
        ];
        for path in candidates {
            if let Ok(meta) = fs::metadata(&path) {
                if meta.is_file() && meta.len() > 0 {
                    return Some(path);
                }
            }
        }
        None
    }

    fn live_auth_filename(&self, path: &Path) -> String {
        if path.file_name().and_then(|n| n.to_str()) == Some(UNIFIED_AUTH_FILENAME) {
            UNIFIED_AUTH_FILENAME.to_string()
        } else {
            AUTH_FILENAME.to_string()
        }
    }

    fn detect_auth_filename_from_bytes(bytes: &[u8], hint_path: &Path) -> String {
        if hint_path.file_name().and_then(|n| n.to_str()) == Some(UNIFIED_AUTH_FILENAME) {
            return UNIFIED_AUTH_FILENAME.to_string();
        }
        if let Ok(val) = serde_json::from_slice::<serde_json::Value>(bytes) {
            if val.get("unified").is_some() {
                return UNIFIED_AUTH_FILENAME.to_string();
            }
        }
        AUTH_FILENAME.to_string()
    }

    fn profile_dir(&self, id: &str) -> PathBuf {
        self.config_dir.join("profiles").join(id)
    }

    fn profile_unified_auth_path(&self, id: &str) -> PathBuf {
        self.profile_dir(id).join(UNIFIED_AUTH_FILENAME)
    }

    fn profile_legacy_auth_path(&self, id: &str) -> PathBuf {
        self.profile_dir(id).join(AUTH_FILENAME)
    }

    fn profile_auth_path(&self, id: &str) -> PathBuf {
        let unified = self.profile_unified_auth_path(id);
        if unified.exists() {
            unified
        } else {
            self.profile_legacy_auth_path(id)
        }
    }

    fn profile_scope_path(&self, id: &str) -> PathBuf {
        self.profile_dir(id).join(SCOPE_FILENAME)
    }

    fn backups_dir(&self) -> PathBuf {
        self.config_dir.join("backups")
    }

    fn read_live_scope_bytes(&self) -> Option<Vec<u8>> {
        let p = self.credential_scope_path();
        if p.exists() {
            fs::read(p).ok().filter(|b| !b.is_empty())
        } else {
            None
        }
    }

    fn save(&self) -> Result<()> {
        let store_path = self.config_dir.join(STORE_FILENAME);
        let serialized =
            serde_json::to_string_pretty(&self.data).context("Failed to serialize store.json")?;
        atomic_write_private(&store_path, serialized.as_bytes())
    }

    fn reconcile_profile_files(&mut self) -> Result<()> {
        let mut changed = false;
        for profile in &mut self.data.profiles {
            let dir = self.config_dir.join("profiles").join(&profile.id);
            let exists = dir.join(UNIFIED_AUTH_FILENAME).exists() || dir.join(AUTH_FILENAME).exists();
            if profile.has_auth && !exists {
                profile.has_auth = false;
                profile.auth_sha256 = None;
                changed = true;
            }
        }
        if let Some(active_id) = &self.data.active_profile_id {
            if !self.data.profiles.iter().any(|p| &p.id == active_id) {
                self.data.active_profile_id = None;
                changed = true;
            }
        }
        if changed {
            self.save()?;
        }
        Ok(())
    }

    pub fn inspect_live_auth(&self) -> LiveAuthStatus {
        let Some(live_path) = self.effective_live_auth_path() else {
            let default_path = self.auth_file_path();
            let active_is_empty = self
                .active_profile()
                .map(|p| !p.has_auth)
                .unwrap_or(false);
            return LiveAuthStatus {
                exists: false,
                path: default_path.to_string_lossy().into_owned(),
                email: None,
                auth_method: None,
                token_expiry: None,
                sha256: None,
                modified_at: None,
                synced_with_active: active_is_empty,
                email_mismatch: false,
                matches_profile_id: None,
            };
        };
        let path_str = live_path.to_string_lossy().into_owned();

        let Ok(bytes) = fs::read(&live_path) else {
            let active_is_empty = self
                .active_profile()
                .map(|p| !p.has_auth)
                .unwrap_or(false);
            return LiveAuthStatus {
                exists: false,
                path: path_str,
                email: None,
                auth_method: None,
                token_expiry: None,
                sha256: None,
                modified_at: None,
                synced_with_active: active_is_empty,
                email_mismatch: false,
                matches_profile_id: None,
            };
        };

        let meta = parse_auth_bytes(&bytes);
        let modified_at = file_modified_utc(&live_path);

        let matches_profile_id = self
            .data
            .profiles
            .iter()
            .find(|p| p.auth_sha256.as_deref() == Some(meta.sha256.as_str()))
            .map(|p| p.id.clone());

        let (synced_with_active, email_mismatch) = match self.active_profile() {
            Some(active) if active.has_auth => {
                let sha_matches = active.auth_sha256.as_deref() == Some(meta.sha256.as_str());
                let mismatch = match (&active.email, &meta.email) {
                    (Some(expected), Some(actual)) => !expected.eq_ignore_ascii_case(actual),
                    _ => false,
                };
                (sha_matches && !mismatch, mismatch)
            }
            Some(_) => (false, false),
            None => (false, false),
        };

        LiveAuthStatus {
            exists: true,
            path: path_str,
            email: meta.email,
            auth_method: meta.auth_method,
            token_expiry: meta.token_expiry,
            sha256: Some(meta.sha256),
            modified_at,
            synced_with_active,
            email_mismatch,
            matches_profile_id,
        }
    }

    pub fn active_profile(&self) -> Option<&Profile> {
        let id = self.data.active_profile_id.as_deref()?;
        self.data.profiles.iter().find(|p| p.id == id)
    }

    pub fn snapshot(&self, process: ProcessStatus) -> AppSnapshot {
        AppSnapshot {
            active_profile_id: self.data.active_profile_id.clone(),
            profiles: self.data.profiles.clone(),
            settings: self.data.settings.clone(),
            live_auth: self.inspect_live_auth(),
            process,
            config_dir: self.config_dir.to_string_lossy().into_owned(),
        }
    }

    /// Automatically saves the live auth file into the currently active profile
    /// when the user signs in on an empty profile or Antigravity refreshes tokens
    /// for the same account. Never overwrites an active profile with a different
    /// account email unless explicitly requested.
    pub fn sync_active_from_live(&mut self) -> Result<SyncOutcome> {
        let Some(active_id) = self.data.active_profile_id.clone() else {
            return Ok(SyncOutcome {
                changed: false,
                synced_profile_id: None,
                email: None,
                email_mismatch: false,
                message: None,
            });
        };

        let Some(live_path) = self.effective_live_auth_path() else {
            return Ok(SyncOutcome {
                changed: false,
                synced_profile_id: Some(active_id),
                email: None,
                email_mismatch: false,
                message: None,
            });
        };

        let bytes = fs::read(&live_path)
            .with_context(|| format!("Failed to read live auth file: {}", live_path.display()))?;
        if bytes.is_empty() {
            return Ok(SyncOutcome {
                changed: false,
                synced_profile_id: Some(active_id),
                email: None,
                email_mismatch: false,
                message: None,
            });
        }

        let auth_filename = self.live_auth_filename(&live_path);
        let meta = parse_auth_bytes(&bytes);
        let scope_bytes = self.read_live_scope_bytes();

        let Some(idx) = self.data.profiles.iter().position(|p| p.id == active_id) else {
            return Ok(SyncOutcome {
                changed: false,
                synced_profile_id: None,
                email: None,
                email_mismatch: false,
                message: None,
            });
        };

        let profile_auth_exists = self.profile_auth_path(&active_id).exists();
        let was_empty = !self.data.profiles[idx].has_auth;

        if !was_empty {
            if let (Some(expected), Some(actual)) = (&self.data.profiles[idx].email, &meta.email) {
                if !expected.eq_ignore_ascii_case(actual) {
                    let message = format!(
                        "Live auth belongs to {} instead of {}",
                        actual, expected
                    );
                    return Ok(SyncOutcome {
                        changed: false,
                        synced_profile_id: Some(active_id),
                        email: meta.email.clone(),
                        email_mismatch: true,
                        message: Some(message),
                    });
                }
            }

            if profile_auth_exists
                && self.data.profiles[idx].auth_sha256.as_deref() == Some(meta.sha256.as_str())
            {
                // Keep scope file up to date quietly if it appeared later.
                if let Some(scope) = scope_bytes {
                    let scope_dest = self.profile_scope_path(&active_id);
                    let existing = fs::read(&scope_dest).ok();
                    if existing.as_deref() != Some(scope.as_slice()) {
                        ensure_private_dir(&self.profile_dir(&active_id))?;
                        let _ = atomic_write_private(&scope_dest, &scope);
                    }
                }
                return Ok(SyncOutcome {
                    changed: false,
                    synced_profile_id: Some(active_id),
                    email: meta.email,
                    email_mismatch: false,
                    message: None,
                });
            }
        }

        self.write_profile_files(&active_id, &auth_filename, &bytes, scope_bytes.as_deref())?;
        let now = Utc::now();
        let profile = &mut self.data.profiles[idx];
        profile.has_auth = true;
        profile.email = meta.email.clone();
        profile.auth_method = meta.auth_method;
        profile.token_expiry = meta.token_expiry;
        profile.auth_sha256 = Some(meta.sha256);
        profile.last_synced_at = Some(now);
        let profile_name = profile.name.clone();
        self.save()?;

        let msg = if was_empty {
            match &meta.email {
                Some(e) => format!("Saved sign-in ({e}) to \"{profile_name}\""),
                None => format!("Saved auth file to \"{profile_name}\""),
            }
        } else {
            format!("Synced updated token to \"{profile_name}\"")
        };

        Ok(SyncOutcome {
            changed: true,
            synced_profile_id: Some(active_id),
            email: meta.email,
            email_mismatch: false,
            message: Some(msg),
        })
    }

    /// Explicitly overwrites the active profile with whatever auth file is currently live.
    pub fn overwrite_active_from_live(&mut self) -> Result<SyncOutcome> {
        let Some(active_id) = self.data.active_profile_id.clone() else {
            bail!("No active profile selected.");
        };
        let Some(live_path) = self.effective_live_auth_path() else {
            bail!(
                "No live auth file found in {}. Sign in to Antigravity first.",
                self.auth_dir().display()
            );
        };

        let bytes = fs::read(&live_path)
            .with_context(|| format!("Failed to read {}", live_path.display()))?;
        if bytes.is_empty() {
            bail!("Live auth file is empty.");
        }

        let auth_filename = self.live_auth_filename(&live_path);
        let meta = parse_auth_bytes(&bytes);
        let scope_bytes = self.read_live_scope_bytes();
        self.write_profile_files(&active_id, &auth_filename, &bytes, scope_bytes.as_deref())?;

        let Some(profile) = self.data.profiles.iter_mut().find(|p| p.id == active_id) else {
            bail!("Active profile not found.");
        };

        profile.has_auth = true;
        profile.email = meta.email.clone();
        profile.auth_method = meta.auth_method;
        profile.token_expiry = meta.token_expiry;
        profile.auth_sha256 = Some(meta.sha256);
        profile.last_synced_at = Some(Utc::now());
        let name = profile.name.clone();
        self.save()?;

        Ok(SyncOutcome {
            changed: true,
            synced_profile_id: Some(active_id),
            email: meta.email,
            email_mismatch: false,
            message: Some(format!("Updated \"{name}\" from live auth file")),
        })
    }

    fn write_profile_files(
        &self,
        profile_id: &str,
        auth_filename: &str,
        auth_bytes: &[u8],
        scope_bytes: Option<&[u8]>,
    ) -> Result<()> {
        let dir = self.profile_dir(profile_id);
        ensure_private_dir(&dir)?;
        // Keep only one auth variant per profile so unified/legacy can never collide.
        if auth_filename == UNIFIED_AUTH_FILENAME {
            let _ = remove_if_exists(&dir.join(AUTH_FILENAME));
        } else {
            let _ = remove_if_exists(&dir.join(UNIFIED_AUTH_FILENAME));
        }
        atomic_write_private(&dir.join(auth_filename), auth_bytes)?;
        if let Some(scope) = scope_bytes {
            atomic_write_private(&dir.join(SCOPE_FILENAME), scope)?;
        }
        Ok(())
    }

    fn create_profile_from_bytes(
        &mut self,
        name: String,
        note: String,
        auth_bytes: Option<&[u8]>,
        auth_filename: Option<&str>,
        scope_bytes: Option<&[u8]>,
    ) -> Result<Profile> {
        let trimmed_name = name.trim().to_string();
        if trimmed_name.is_empty() {
            bail!("Profile name cannot be empty.");
        }
        if self
            .data
            .profiles
            .iter()
            .any(|p| p.name.eq_ignore_ascii_case(&trimmed_name))
        {
            bail!("A profile named \"{trimmed_name}\" already exists.");
        }

        let id = uuid::Uuid::new_v4().to_string();
        let now = Utc::now();

        let profile = if let Some(bytes) = auth_bytes {
            let meta = parse_auth_bytes(bytes);
            let filename = auth_filename.unwrap_or(AUTH_FILENAME);
            self.write_profile_files(&id, filename, bytes, scope_bytes)?;
            Profile {
                id,
                name: trimmed_name,
                note: note.trim().to_string(),
                created_at: now,
                last_used_at: None,
                last_synced_at: Some(now),
                has_auth: true,
                email: meta.email,
                auth_method: meta.auth_method,
                token_expiry: meta.token_expiry,
                auth_sha256: Some(meta.sha256),
            }
        } else {
            ensure_private_dir(&self.profile_dir(&id))?;
            Profile {
                id,
                name: trimmed_name,
                note: note.trim().to_string(),
                created_at: now,
                last_used_at: None,
                last_synced_at: None,
                has_auth: false,
                email: None,
                auth_method: None,
                token_expiry: None,
                auth_sha256: None,
            }
        };

        self.data.profiles.push(profile.clone());
        self.save()?;
        Ok(profile)
    }

    pub fn create_profile(
        &mut self,
        name: String,
        note: String,
        mode: CreateProfileMode,
    ) -> Result<Profile> {
        match mode {
            CreateProfileMode::Empty => self.create_profile_from_bytes(name, note, None, None, None),
            CreateProfileMode::CaptureLive => {
                let Some(live_path) = self.effective_live_auth_path() else {
                    bail!(
                        "No live auth file found in {}. Sign in to Antigravity first or create an empty profile.",
                        self.auth_dir().display()
                    );
                };
                let bytes = fs::read(&live_path)
                    .with_context(|| format!("Failed to read {}", live_path.display()))?;
                if bytes.is_empty() {
                    bail!("Live auth file is empty.");
                }
                let filename = self.live_auth_filename(&live_path);
                let scope = self.read_live_scope_bytes();
                self.create_profile_from_bytes(name, note, Some(&bytes), Some(&filename), scope.as_deref())
            }
            CreateProfileMode::ImportFile { path } => {
                let src = expand_tilde(&path);
                let bytes = fs::read(&src)
                    .with_context(|| format!("Failed to read auth file: {}", src.display()))?;
                if bytes.is_empty() {
                    bail!("Selected auth file is empty.");
                }
                // Validate JSON so users don't accidentally import unrelated files.
                serde_json::from_slice::<serde_json::Value>(&bytes).with_context(|| {
                    format!(
                        "{} is not a valid JSON auth file.",
                        src.display()
                    )
                })?;
                let filename = Self::detect_auth_filename_from_bytes(&bytes, &src);
                self.create_profile_from_bytes(name, note, Some(&bytes), Some(&filename), None)
            }
        }
    }

    pub fn update_profile(&mut self, id: &str, name: String, note: String) -> Result<Profile> {
        let trimmed_name = name.trim().to_string();
        if trimmed_name.is_empty() {
            bail!("Profile name cannot be empty.");
        }
        if self
            .data
            .profiles
            .iter()
            .any(|p| p.id != id && p.name.eq_ignore_ascii_case(&trimmed_name))
        {
            bail!("Another profile named \"{trimmed_name}\" already exists.");
        }

        let Some(profile) = self.data.profiles.iter_mut().find(|p| p.id == id) else {
            bail!("Profile not found.");
        };

        profile.name = trimmed_name;
        profile.note = note.trim().to_string();
        let updated = profile.clone();
        self.save()?;
        Ok(updated)
    }

    pub fn import_auth_into_profile(&mut self, id: &str, path: &str) -> Result<Profile> {
        let src = expand_tilde(path);
        let bytes = fs::read(&src)
            .with_context(|| format!("Failed to read auth file: {}", src.display()))?;
        serde_json::from_slice::<serde_json::Value>(&bytes)
            .with_context(|| format!("{} is not a valid JSON auth file.", src.display()))?;

        let filename = Self::detect_auth_filename_from_bytes(&bytes, &src);
        let meta = parse_auth_bytes(&bytes);
        self.write_profile_files(id, &filename, &bytes, None)?;

        let Some(profile) = self.data.profiles.iter_mut().find(|p| p.id == id) else {
            bail!("Profile not found.");
        };

        profile.has_auth = true;
        profile.email = meta.email;
        profile.auth_method = meta.auth_method;
        profile.token_expiry = meta.token_expiry;
        profile.auth_sha256 = Some(meta.sha256);
        profile.last_synced_at = Some(Utc::now());
        let updated = profile.clone();
        self.save()?;
        Ok(updated)
    }

    pub fn clear_profile_auth(
        &mut self,
        id: &str,
        clear_live_if_active: bool,
    ) -> Result<Profile> {
        let Some(idx) = self.data.profiles.iter().position(|p| p.id == id) else {
            bail!("Profile not found.");
        };

        let _ = remove_if_exists(&self.profile_unified_auth_path(id));
        let _ = remove_if_exists(&self.profile_legacy_auth_path(id));
        let _ = remove_if_exists(&self.profile_scope_path(id));

        let profile = &mut self.data.profiles[idx];
        profile.has_auth = false;
        profile.email = None;
        profile.auth_method = None;
        profile.token_expiry = None;
        profile.auth_sha256 = None;
        profile.last_synced_at = None;
        let updated = profile.clone();

        if clear_live_if_active && self.data.active_profile_id.as_deref() == Some(id) {
            self.clear_live_auth_files()?;
        }

        self.save()?;
        Ok(updated)
    }

    pub fn delete_profile(&mut self, id: &str) -> Result<()> {
        let Some(idx) = self.data.profiles.iter().position(|p| p.id == id) else {
            bail!("Profile not found.");
        };

        self.data.profiles.remove(idx);
        if self.data.active_profile_id.as_deref() == Some(id) {
            self.data.active_profile_id = None;
        }

        let dir = self.profile_dir(id);
        if dir.exists() {
            let _ = fs::remove_dir_all(&dir);
        }

        self.save()?;
        Ok(())
    }

    fn backup_live_auth(&self) -> Result<Option<String>> {
        let Some(live_path) = self.effective_live_auth_path() else {
            return Ok(None);
        };
        let bytes = fs::read(&live_path)?;
        if bytes.is_empty() {
            return Ok(None);
        }

        let backups_dir = self.backups_dir();
        ensure_private_dir(&backups_dir)?;

        let stamp = Utc::now().format("%Y%m%dT%H%M%SZ");
        let backup_name = format!("auth-{stamp}-{}.json", &uuid::Uuid::new_v4().to_string()[..8]);
        let backup_path = backups_dir.join(&backup_name);
        atomic_write_private(&backup_path, &bytes)?;

        // Keep only the newest MAX_BACKUPS files.
        if let Ok(entries) = fs::read_dir(&backups_dir) {
            let mut files: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_file())
                .collect();
            files.sort();
            if files.len() > MAX_BACKUPS {
                let to_remove = files.len() - MAX_BACKUPS;
                for old in files.into_iter().take(to_remove) {
                    let _ = fs::remove_file(old);
                }
            }
        }

        Ok(Some(backup_path.to_string_lossy().into_owned()))
    }

    fn clear_all_live_auth_tokens(&self) -> Result<()> {
        for path in self.all_live_auth_paths() {
            remove_if_exists(&path)?;
        }
        Ok(())
    }

    fn clear_live_auth_files(&self) -> Result<()> {
        self.clear_all_live_auth_tokens()?;
        if self.data.settings.clean_companion_state {
            remove_if_exists(&self.credential_scope_path())?;
            let _ = update_app_storage_login_hint(&self.app_storage_path(), None);
        }
        Ok(())
    }

    /// Switches Antigravity's live auth file to the target profile.
    /// - Syncs the previous active profile first (or creates a safety backup if unlinked/mismatched).
    /// - Removes ALL live auth variants (legacy, unified, unified-session) so one can never shadow another.
    /// - If target has saved auth: atomically installs it.
    /// - If target is empty (new profile): removes companion login hints too so
    ///   Antigravity starts with NO account signed in.
    pub fn switch_profile(&mut self, target_id: &str) -> Result<SwitchInternalOutcome> {
        if !self.data.profiles.iter().any(|p| p.id == target_id) {
            bail!("Target profile not found.");
        }

        let mut backup_created = None;

        // 1. Preserve current live auth before switching.
        let maybe_live = self.effective_live_auth_path();
        if self.data.active_profile_id.is_some() {
            let sync = self.sync_active_from_live()?;
            if sync.email_mismatch && self.effective_live_auth_path().is_some() {
                backup_created = self.backup_live_auth()?;
            }
        } else if let Some(live_path) = maybe_live {
            // Live file isn't tracked by any profile yet; back it up so nothing can be lost.
            let live_bytes = fs::read(&live_path).ok();
            let already_saved = live_bytes.as_deref().map(parse_auth_bytes).map(|meta| {
                self.data
                    .profiles
                    .iter()
                    .any(|p| p.auth_sha256.as_deref() == Some(meta.sha256.as_str()))
            });
            if already_saved != Some(true) {
                backup_created = self.backup_live_auth()?;
            }
        }

        // 2. Apply target profile.
        let target = self
            .data
            .profiles
            .iter()
            .find(|p| p.id == target_id)
            .cloned()
            .context("Target profile vanished")?;

        let target_auth_file = self.profile_auth_path(target_id);
        let switched_to_empty = if target.has_auth && target_auth_file.exists() {
            let auth_bytes = fs::read(&target_auth_file).with_context(|| {
                format!(
                    "Failed to read stored auth file for \"{}\"",
                    target.name
                )
            })?;
            let dest_path = if target_auth_file.file_name().and_then(|n| n.to_str())
                == Some(UNIFIED_AUTH_FILENAME)
            {
                self.unified_auth_path()
            } else {
                self.legacy_auth_path()
            };

            // Remove all live auth variants first so a leftover unified token
            // can never shadow a legacy token (or vice versa).
            self.clear_all_live_auth_tokens()?;
            atomic_write_private(&dest_path, &auth_bytes)?;

            if self.data.settings.clean_companion_state {
                let stored_scope = self.profile_scope_path(target_id);
                if stored_scope.exists() {
                    if let Ok(scope_bytes) = fs::read(&stored_scope) {
                        let _ = atomic_write_private(&self.credential_scope_path(), &scope_bytes);
                    }
                } else {
                    let _ = remove_if_exists(&self.credential_scope_path());
                }
                let _ = update_app_storage_login_hint(
                    &self.app_storage_path(),
                    target.email.as_deref(),
                );
            }
            false
        } else {
            // New / empty profile: leave NO account behind so user signs in manually.
            self.clear_live_auth_files()?;
            true
        };

        // 3. Record active profile & timestamp.
        self.data.active_profile_id = Some(target_id.to_string());
        if let Some(p) = self.data.profiles.iter_mut().find(|p| p.id == target_id) {
            p.last_used_at = Some(Utc::now());
        }
        self.save()?;

        Ok(SwitchInternalOutcome {
            switched_to_empty,
            backup_created,
        })
    }

    pub fn update_settings(&mut self, settings: Settings) -> Result<Settings> {
        if settings.auth_file_path.trim().is_empty() {
            bail!("Auth file path cannot be empty.");
        }
        self.data.settings = settings.clone();
        self.save()?;
        Ok(settings)
    }

    pub fn export_profile_auth(&self, id: &str, destination: &Path) -> Result<()> {
        let auth_path = self.profile_auth_path(id);
        if !auth_path.exists() {
            bail!("This profile does not have a saved auth file yet.");
        }
        let bytes = fs::read(&auth_path)?;
        atomic_write_private(destination, &bytes)
    }

    pub fn export_backup_bundle(&self, destination: &Path) -> Result<usize> {
        let mut entries = Vec::with_capacity(self.data.profiles.len());
        for profile in &self.data.profiles {
            let auth_json_raw = fs::read_to_string(self.profile_auth_path(&profile.id)).ok();
            let credential_scope_raw =
                fs::read_to_string(self.profile_scope_path(&profile.id)).ok();
            entries.push(BackupProfileEntry {
                profile: profile.clone(),
                auth_json_raw,
                credential_scope_raw,
            });
        }
        let count = entries.len();
        let bundle = BackupBundle {
            version: 1,
            exported_at: Utc::now(),
            profiles: entries,
        };
        let serialized = serde_json::to_string_pretty(&bundle)?;
        atomic_write_private(destination, serialized.as_bytes())?;
        Ok(count)
    }

    pub fn import_backup_bundle(&mut self, source: &Path) -> Result<usize> {
        let raw = fs::read_to_string(source)
            .with_context(|| format!("Failed to read backup: {}", source.display()))?;
        let bundle: BackupBundle = serde_json::from_str(&raw)
            .with_context(|| format!("Invalid backup file: {}", source.display()))?;

        let mut imported = 0usize;
        for entry in bundle.profiles {
            // Skip duplicate names by appending a suffix instead of clobbering.
            let mut candidate = entry.profile.name.trim().to_string();
            if candidate.is_empty() {
                candidate = "Imported Profile".to_string();
            }
            if self
                .data
                .profiles
                .iter()
                .any(|p| p.name.eq_ignore_ascii_case(&candidate))
            {
                let mut n = 2;
                loop {
                    let next = format!("{candidate} ({n})");
                    if !self
                        .data
                        .profiles
                        .iter()
                        .any(|p| p.name.eq_ignore_ascii_case(&next))
                    {
                        candidate = next;
                        break;
                    }
                    n += 1;
                }
            }

            let auth_bytes = entry.auth_json_raw.as_deref().map(str::as_bytes);
            let detected_filename = auth_bytes.map(|b| {
                Self::detect_auth_filename_from_bytes(b, Path::new(AUTH_FILENAME))
            });
            let scope_bytes = entry.credential_scope_raw.as_deref().map(str::as_bytes);
            self.create_profile_from_bytes(
                candidate,
                entry.profile.note,
                auth_bytes,
                detected_filename.as_deref(),
                scope_bytes,
            )?;
            imported += 1;
        }
        Ok(imported)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{CloseBehavior, ReopenBehavior, ThemeMode};
    use tempfile::TempDir;

    fn make_settings(root: &Path) -> Settings {
        Settings {
            auth_file_path: root
                .join("gemini/jetski-standalone-oauth-token")
                .to_string_lossy()
                .into_owned(),
            credential_scope_path: root
                .join("config/antigravity/credential-user-scope")
                .to_string_lossy()
                .into_owned(),
            app_storage_path: root
                .join("config/Antigravity/app_storage.json")
                .to_string_lossy()
                .into_owned(),
            launch_command: "true".to_string(),
            clean_companion_state: true,
            close_behavior: CloseBehavior::Graceful,
            reopen_behavior: ReopenBehavior::Never,
            theme: ThemeMode::System,
            mask_emails: false,
        }
    }

    fn sample_token(email: &str, access: &str) -> String {
        serde_json::json!({
            "token": {
                "access_token": access,
                "token_type": "Bearer",
                "refresh_token": format!("refresh-{access}"),
                "expiry": "2026-12-26T05:00:00Z",
                "expires_in": 3599
            },
            "auth_method": "oauth",
            "id_token_email": email,
            "writer_id": "writer-123"
        })
        .to_string()
    }

    #[test]
    fn full_manual_login_and_switching_workflow() {
        let tmp = TempDir::new().unwrap();
        let settings = make_settings(tmp.path());
        let live_auth = PathBuf::from(&settings.auth_file_path);
        let live_scope = PathBuf::from(&settings.credential_scope_path);
        let app_storage = PathBuf::from(&settings.app_storage_path);

        // Pre-seed an existing signed-in Antigravity session before first launch.
        atomic_write_private(&live_auth, sample_token("alice@example.com", "tok-a1").as_bytes())
            .unwrap();
        atomic_write_private(&live_scope, b"u1111111111111111").unwrap();
        atomic_write_private(
            &app_storage,
            br#"{"sidebarWidth":280,"agy.onboarding.lastLoginUsername":"alice@example.com","agy.onboarding.lastLoginIsGcpTos":"false"}"#,
        )
        .unwrap();

        // 1. First launch auto-captures Alice as the active profile.
        let mut store =
            ProfileStore::load_or_init(tmp.path().join("switcher"), settings.clone()).unwrap();
        assert_eq!(store.data().profiles.len(), 1);
        let alice_id = store.data().profiles[0].id.clone();
        assert_eq!(store.data().profiles[0].name, "alice");
        assert_eq!(
            store.data().profiles[0].email.as_deref(),
            Some("alice@example.com")
        );
        assert_eq!(store.data().active_profile_id.as_deref(), Some(alice_id.as_str()));

        // 2. User manually creates a brand-new empty profile "Work".
        let work = store
            .create_profile("Work".into(), "Company account".into(), CreateProfileMode::Empty)
            .unwrap();
        assert!(!work.has_auth);
        assert_eq!(work.email, None);

        // 3. Switch to the new empty profile "Work".
        //    Expect: live auth removed, scope removed, app_storage login hint removed
        //    while sidebarWidth stays intact!
        let sw = store.switch_profile(&work.id).unwrap();
        assert!(sw.switched_to_empty);
        assert!(!live_auth.exists(), "Live auth must be removed for empty profile");
        assert!(!live_scope.exists(), "Credential scope must be cleared for empty profile");

        let storage_after_empty: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&app_storage).unwrap()).unwrap();
        assert_eq!(storage_after_empty["sidebarWidth"], 280);
        assert!(storage_after_empty.get("agy.onboarding.lastLoginUsername").is_none());
        assert!(storage_after_empty.get("agy.onboarding.lastLoginIsGcpTos").is_none());

        // 4. User opens Antigravity (no account shows up!) and manually signs in as bob@work.com.
        atomic_write_private(&live_auth, sample_token("bob@work.com", "tok-b1").as_bytes())
            .unwrap();
        atomic_write_private(&live_scope, b"u2222222222222222").unwrap();

        // 5. Auto-sync detects the new live auth file and saves it to the active "Work" profile.
        let sync = store.sync_active_from_live().unwrap();
        assert!(sync.changed);
        assert_eq!(sync.synced_profile_id.as_deref(), Some(work.id.as_str()));
        assert_eq!(sync.email.as_deref(), Some("bob@work.com"));
        let work_now = store.active_profile().unwrap();
        assert!(work_now.has_auth);
        assert_eq!(work_now.email.as_deref(), Some("bob@work.com"));

        // 6. Suppose Antigravity refreshes Bob's access token before switching back.
        atomic_write_private(&live_auth, sample_token("bob@work.com", "tok-b2-refreshed").as_bytes())
            .unwrap();

        // 7. Switch back to Alice -> Bob's refreshed token is preserved, Alice's token restored!
        let sw_back = store.switch_profile(&alice_id).unwrap();
        assert!(!sw_back.switched_to_empty);
        let live_now = fs::read_to_string(&live_auth).unwrap();
        assert!(live_now.contains("tok-a1"));
        assert_eq!(fs::read_to_string(&live_scope).unwrap(), "u1111111111111111");

        let storage_alice: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&app_storage).unwrap()).unwrap();
        assert_eq!(
            storage_alice["agy.onboarding.lastLoginUsername"],
            "alice@example.com"
        );
        assert_eq!(storage_alice["sidebarWidth"], 280);

        // 8. Switch back to Work -> Bob's REFRESHED token (tok-b2-refreshed) is restored!
        store.switch_profile(&work.id).unwrap();
        let live_bob = fs::read_to_string(&live_auth).unwrap();
        assert!(live_bob.contains("tok-b2-refreshed"));
        assert_eq!(fs::read_to_string(&live_scope).unwrap(), "u2222222222222222");
    }

    #[test]
    fn protects_against_accidental_different_email_overwrite_and_backs_up() {
        let tmp = TempDir::new().unwrap();
        let settings = make_settings(tmp.path());
        let live_auth = PathBuf::from(&settings.auth_file_path);

        atomic_write_private(&live_auth, sample_token("alice@example.com", "tok-a").as_bytes())
            .unwrap();
        let mut store =
            ProfileStore::load_or_init(tmp.path().join("switcher"), settings).unwrap();
        let empty = store
            .create_profile("Fresh".into(), "".into(), CreateProfileMode::Empty)
            .unwrap();

        // Suppose someone manually signed into charlie@example.com without switching profiles first.
        atomic_write_private(&live_auth, sample_token("charlie@example.com", "tok-c").as_bytes())
            .unwrap();

        // Auto-sync refuses to silently overwrite Alice with Charlie.
        let sync = store.sync_active_from_live().unwrap();
        assert!(!sync.changed);
        assert!(sync.email_mismatch);
        assert_eq!(
            store.active_profile().unwrap().email.as_deref(),
            Some("alice@example.com")
        );

        // Switching to Fresh creates a safety backup of Charlie's live file instead of losing it!
        let sw = store.switch_profile(&empty.id).unwrap();
        assert!(sw.switched_to_empty);
        let backup_path = sw.backup_created.expect("expected safety backup");
        let backup_content = fs::read_to_string(backup_path).unwrap();
        assert!(backup_content.contains("charlie@example.com"));
    }

    #[test]
    fn clear_profile_auth_and_backup_roundtrip() {
        let tmp = TempDir::new().unwrap();
        let settings = make_settings(tmp.path());
        let live_auth = PathBuf::from(&settings.auth_file_path);

        atomic_write_private(&live_auth, sample_token("alice@example.com", "tok-a").as_bytes())
            .unwrap();
        let mut store =
            ProfileStore::load_or_init(tmp.path().join("switcher"), settings.clone()).unwrap();
        let alice_id = store.data().profiles[0].id.clone();

        // Export backup bundle.
        let bundle_path = tmp.path().join("backup.json");
        let exported = store.export_backup_bundle(&bundle_path).unwrap();
        assert_eq!(exported, 1);

        // Clear auth on active profile -> removes live auth too.
        let cleared = store.clear_profile_auth(&alice_id, true).unwrap();
        assert!(!cleared.has_auth);
        assert!(!live_auth.exists());

        // Re-import backup into store -> creates a non-conflicting copy with auth intact.
        let imported = store.import_backup_bundle(&bundle_path).unwrap();
        assert_eq!(imported, 1);
        assert_eq!(store.data().profiles.len(), 2);
        assert!(store.data().profiles[1].has_auth);
        assert_eq!(
            store.data().profiles[1].email.as_deref(),
            Some("alice@example.com")
        );
    }

    #[cfg(unix)]
    #[test]
    fn stores_and_applies_auth_files_with_0600_permissions() {
        use std::os::unix::fs::PermissionsExt;

        let tmp = TempDir::new().unwrap();
        let settings = make_settings(tmp.path());
        let live_auth = PathBuf::from(&settings.auth_file_path);

        atomic_write_private(&live_auth, sample_token("sec@example.com", "tok-sec").as_bytes())
            .unwrap();
        let mut store =
            ProfileStore::load_or_init(tmp.path().join("switcher"), settings).unwrap();
        let p_id = store.data().profiles[0].id.clone();

        let stored_mode = fs::metadata(store.profile_auth_path(&p_id))
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(stored_mode, 0o600);

        let empty = store
            .create_profile("Empty".into(), "".into(), CreateProfileMode::Empty)
            .unwrap();
        store.switch_profile(&empty.id).unwrap();
        assert!(!live_auth.exists());

        store.switch_profile(&p_id).unwrap();
        let live_mode = fs::metadata(&live_auth).unwrap().permissions().mode() & 0o777;
        assert_eq!(live_mode, 0o600);
    }

    #[test]
    fn switches_between_legacy_and_unified_auth_files_without_shadowing() {
        let tmp = TempDir::new().unwrap();
        let settings = make_settings(tmp.path());
        let gemini_dir = PathBuf::from(&settings.auth_file_path)
            .parent()
            .unwrap()
            .to_path_buf();
        let legacy_path = gemini_dir.join(AUTH_FILENAME);
        let unified_path = gemini_dir.join(UNIFIED_AUTH_FILENAME);
        let session_path = gemini_dir.join(UNIFIED_SESSION_FILENAME);

        // Start with legacy token (account A).
        atomic_write_private(&legacy_path, sample_token("legacy@example.com", "tok-leg").as_bytes())
            .unwrap();
        let mut store =
            ProfileStore::load_or_init(tmp.path().join("switcher"), settings).unwrap();
        let legacy_id = store.data().profiles[0].id.clone();

        // Create empty profile B and switch to it.
        let unified_profile = store
            .create_profile("Unified".into(), "".into(), CreateProfileMode::Empty)
            .unwrap();
        store.switch_profile(&unified_profile.id).unwrap();
        assert!(!legacy_path.exists());
        assert!(!unified_path.exists());

        // Antigravity signs into account B using the NEW unified token + session marker.
        let unified_json = serde_json::json!({
            "token": {
                "access_token": "tok-uni",
                "token_type": "Bearer",
                "refresh_token": "refresh-uni",
                "expiry": "2026-12-26T05:00:00Z"
            },
            "auth_method": "consumer",
            "unified": {},
            "id_token_email": "unified@example.com",
            "writer_id": "writer-uni"
        })
        .to_string();
        atomic_write_private(&unified_path, unified_json.as_bytes()).unwrap();
        atomic_write_private(&session_path, b"").unwrap();

        // Auto-sync detects and saves the unified token to profile B.
        let sync = store.sync_active_from_live().unwrap();
        assert!(sync.changed);
        assert_eq!(sync.email.as_deref(), Some("unified@example.com"));
        assert!(store.profile_unified_auth_path(&unified_profile.id).exists());

        // Switch back to legacy profile A -> unified token & session marker MUST be cleared!
        store.switch_profile(&legacy_id).unwrap();
        assert!(!unified_path.exists(), "unified token must not shadow legacy profile");
        assert!(!session_path.exists(), "unified session marker must be cleared");
        assert!(fs::read_to_string(&legacy_path).unwrap().contains("legacy@example.com"));

        // Switch forward to unified profile B -> legacy token MUST be cleared, unified restored!
        store.switch_profile(&unified_profile.id).unwrap();
        assert!(!legacy_path.exists(), "legacy token must not coexist with unified profile");
        assert!(fs::read_to_string(&unified_path).unwrap().contains("unified@example.com"));
    }
}
