use crate::*;
use codex_auth::{AuthPayload, CredentialStore};
use fs2::FileExt;
use profile_vault::{atomic_write, load, private_dir, save, Protector};
use std::{
    collections::HashMap,
    fs::{File, OpenOptions},
    path::{Path, PathBuf},
    sync::Arc,
};

#[derive(Clone)]
pub struct Manager {
    pub root: PathBuf,
    pub home: PathBuf,
    pub hub: PathBuf,
    protector: Arc<dyn Protector>,
}
struct Lock(File);
impl Drop for Lock {
    fn drop(&mut self) {
        let _ = FileExt::unlock(&self.0);
    }
}
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Journal {
    target: String,
    previous: Option<String>,
    had_auth: bool,
}
#[derive(Clone, Copy, Default, PartialEq)]
pub enum Fault {
    #[default]
    None,
    BeforeReplace,
    AfterReplace,
    Verification,
}
fn auth_read(path: &Path) -> Result<AuthPayload> {
    AuthPayload::parse(fs::read(path)?).map_err(Into::into)
}
fn valid_id(id: &str) -> bool {
    uuid::Uuid::parse_str(id).is_ok()
}
impl Manager {
    pub fn new(
        root: PathBuf,
        home: PathBuf,
        hub: PathBuf,
        protector: Arc<dyn Protector>,
    ) -> Result<Self> {
        private_dir(&root)?;
        private_dir(&root.join("vault"))?;
        private_dir(&hub)?;
        Ok(Self {
            root,
            home,
            hub,
            protector,
        })
    }
    fn lock(&self) -> Result<Lock> {
        let f = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(self.root.join("switch.lock"))?;
        f.try_lock_exclusive().map_err(|_| Error::Busy)?;
        Ok(Lock(f))
    }
    fn vault(&self, id: &str) -> Result<PathBuf> {
        if !valid_id(id) {
            return Err(Error::Profile);
        }
        Ok(self.root.join("vault").join(format!("{id}.bin")))
    }
    pub fn state(&self) -> Result<State> {
        json_read(&self.root.join("state.json"))
    }
    pub fn settings(&self) -> Result<Settings> {
        let mut settings: Settings = json_read(&self.root.join("settings.json"))?;
        settings.sms_configured = self.sms_key_path().exists();
        Ok(settings)
    }
    pub fn save_settings(&self, settings: Settings) -> Result<()> {
        self.save_settings_with_sms(settings, None, false)
    }
    pub fn save_settings_with_sms(
        &self,
        mut settings: Settings,
        api_key: Option<&str>,
        clear_key: bool,
    ) -> Result<()> {
        let _lock = self.lock()?;
        let previous = self.settings()?;
        for (requested, saved) in [
            (&settings.vscode_path, &previous.vscode_path),
            (&settings.codex_path, &previous.codex_path),
        ] {
            if requested != saved {
                if let Some(path) = requested {
                    system::validate_exe(Path::new(path))?;
                }
            }
        }
        let key = api_key.map(str::trim).filter(|key| !key.is_empty());
        if clear_key && key.is_some() {
            return Err(Error::SmsNotConfigured);
        }
        settings.sms_configured = !clear_key && (key.is_some() || self.sms_key_path().exists());
        crate::sms::validate_settings(&settings, key)?;
        let previous_key = fs::read(self.sms_key_path()).ok();
        if let Some(key) = key {
            if key.len() > 512 || key.chars().any(char::is_control) {
                return Err(Error::SmsNotConfigured);
            }
            save(
                &self.sms_key_path(),
                key.as_bytes(),
                self.protector.as_ref(),
            )?;
        } else if clear_key && self.sms_key_path().exists() {
            fs::remove_file(self.sms_key_path())?;
        }
        if let Err(error) = json_write(&self.root.join("settings.json"), &settings) {
            if let Some(previous) = previous_key {
                atomic_write(&self.sms_key_path(), &previous)?;
            } else if self.sms_key_path().exists() {
                fs::remove_file(self.sms_key_path())?;
            }
            return Err(error);
        }
        Ok(())
    }
    fn sms_key_path(&self) -> PathBuf {
        self.root.join("sms-key.bin")
    }
    fn sms_key(&self) -> Result<zeroize::Zeroizing<String>> {
        let key = load(&self.sms_key_path(), self.protector.as_ref())?;
        String::from_utf8(key.to_vec())
            .map(zeroize::Zeroizing::new)
            .map_err(|_| Error::SmsNotConfigured)
    }
    pub fn send_sms(&self, message: &str) -> Result<()> {
        let settings = self.settings()?;
        if !settings.sms_enabled {
            return Err(Error::SmsNotConfigured);
        }
        let key = self.sms_key()?;
        crate::sms::send(&settings, &key, message)
    }
    pub fn move_profile(&self, id: &str, up: bool) -> Result<()> {
        let _lock = self.lock()?;
        self.require_no_journal()?;
        let mut state = self.state()?;
        let index = state
            .profiles
            .iter()
            .position(|profile| profile.id == id)
            .ok_or(Error::Profile)?;
        let target = if up {
            index.checked_sub(1)
        } else if index + 1 < state.profiles.len() {
            Some(index + 1)
        } else {
            None
        };
        if let Some(target) = target {
            state.profiles.swap(index, target);
            self.write_state(&state)?;
        }
        Ok(())
    }
    pub fn set_profile_disabled(&self, id: &str, disabled: bool) -> Result<()> {
        let _lock = self.lock()?;
        self.require_no_journal()?;
        let mut state = self.state()?;
        let profile = state
            .profiles
            .iter_mut()
            .find(|profile| profile.id == id)
            .ok_or(Error::Profile)?;
        if profile.disabled == disabled {
            return Ok(());
        }
        profile.disabled = disabled;
        self.write_state(&state)
    }
    fn write_state(&self, state: &State) -> Result<()> {
        json_write(&self.root.join("state.json"), state)
    }
    fn require_no_journal(&self) -> Result<()> {
        if self.root.join("transaction.json").exists() {
            Err(Error::Recovery)
        } else {
            Ok(())
        }
    }
    pub(crate) fn payload(&self, id: &str, state: &State) -> Result<AuthPayload> {
        let p = state
            .profiles
            .iter()
            .find(|p| p.id == id)
            .ok_or(Error::Profile)?;
        let auth = AuthPayload::parse(load(&self.vault(id)?, self.protector.as_ref())?.to_vec())?;
        if auth.identity.fingerprint != p.identity.fingerprint {
            return Err(Error::Profile);
        }
        Ok(auth)
    }
    fn store_payload(&self, auth: &AuthPayload, profile: &mut Profile) -> Result<()> {
        save(
            &self.vault(&profile.id)?,
            auth.bytes(),
            self.protector.as_ref(),
        )?;
        profile.last_synced_at = now();
        profile.identity = auth.identity.clone();
        Ok(())
    }
    fn sync_payload(&self, auth: &AuthPayload, state: &mut State) -> Result<(String, bool)> {
        let p = state
            .profiles
            .iter()
            .position(|p| p.identity.fingerprint == auth.identity.fingerprint)
            .ok_or(Error::UnknownActive)?;
        let id = state.profiles[p].id.clone();
        // Codex can rotate a refresh token while either home is open.
        if self.payload(&id, state).is_ok_and(|saved| {
            saved.bytes() == auth.bytes()
                || saved.has_newer_refresh_than(auth)
                || saved.has_equal_refresh_to(auth)
        }) {
            return Ok((id, false));
        }
        self.store_payload(auth, &mut state.profiles[p])?;
        Ok((id, true))
    }
    pub fn import_current(&self, name: &str) -> Result<Profile> {
        let _lock = self.lock()?;
        self.require_no_journal()?;
        let auth = auth_read(&self.home.join("auth.json"))?;
        let mut state = self.state()?;
        let profile = self.import_payload(name, auth, &mut state)?;
        state.active_profile_id = Some(profile.id.clone());
        self.write_state(&state)?;
        audit(&self.root, "import", true);
        Ok(profile)
    }
    fn import_payload(&self, name: &str, auth: AuthPayload, state: &mut State) -> Result<Profile> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 80 || name.chars().any(char::is_control) {
            return Err(Error::Name);
        }
        if let Some(existing) = state
            .profiles
            .iter_mut()
            .find(|p| p.identity.fingerprint == auth.identity.fingerprint)
        {
            self.store_payload(&auth, existing)?;
            return Ok(existing.clone());
        }
        let profile = Profile {
            id: uuid::Uuid::new_v4().to_string(),
            name: name.into(),
            identity: auth.identity.clone(),
            created_at: now(),
            last_used_at: None,
            last_synced_at: now(),
            disabled: false,
        };
        save(
            &self.vault(&profile.id)?,
            auth.bytes(),
            self.protector.as_ref(),
        )?;
        state.profiles.push(profile.clone());
        Ok(profile)
    }
    pub fn configure_file_storage(&self) -> Result<()> {
        let _lock = self.lock()?;
        fs::create_dir_all(&self.home)?;
        let path = self.home.join("config.toml");
        let config = match fs::read_to_string(&path) {
            Ok(s) => s,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(_) => return Err(Error::Io),
        };
        let output = codex_auth::file_storage_config(&config)?;
        if path.exists() {
            atomic_write(
                &self
                    .home
                    .join(format!("config.cam-backup-{}.toml", uuid::Uuid::new_v4())),
                config.as_bytes(),
            )?;
        }
        atomic_write(&path, output.as_bytes())?;
        Ok(())
    }
    pub fn storage(&self) -> Result<CredentialStore> {
        let config = match fs::read_to_string(self.home.join("config.toml")) {
            Ok(s) => s,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(_) => return Err(Error::Io),
        };
        Ok(codex_auth::storage_mode(&config)?)
    }
    pub fn switch(&self, id: &str) -> Result<Profile> {
        self.switch_with_fault(id, Fault::None)
    }
    pub fn switch_if_current(&self, expected: &str, target: &str) -> Result<Profile> {
        self.switch_transaction(target, Fault::None, Some(expected))
    }
    // Failure points are exposed for transaction tests, never through a desktop command.
    pub fn switch_with_fault(&self, id: &str, fault: Fault) -> Result<Profile> {
        self.switch_transaction(id, fault, None)
    }
    fn switch_transaction(
        &self,
        id: &str,
        fault: Fault,
        expected: Option<&str>,
    ) -> Result<Profile> {
        let _lock = self.lock()?;
        self.require_no_journal()?;
        if self.storage()? != CredentialStore::File {
            return Err(Error::StorageMode);
        }
        let mut state = self.state()?;
        if let Some(expected) = expected {
            if !self.settings()?.auto_switch_enabled
                || state.active_profile_id.as_deref() != Some(expected)
                || state.enabled_profile(expected).is_err()
            {
                return Err(Error::ConcurrentWrite);
            }
        }
        state.enabled_profile(id)?;
        let mut target = self.payload(id, &state)?;
        // An isolated editor may finish a refresh before the watcher sees it.
        if let Ok(isolated) = auth_read(&self.profile_home(id)?.join("auth.json")) {
            if isolated.identity.fingerprint == target.identity.fingerprint
                && isolated.has_newer_refresh_than(&target)
            {
                self.sync_payload(&isolated, &mut state)?;
                target = isolated;
            }
        }
        let path = self.home.join("auth.json");
        let previous = match fs::read(&path) {
            Ok(b) => Some(AuthPayload::parse(b)?),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(_) => return Err(Error::Io),
        };
        if let Some(expected) = expected {
            let still_active = state.profiles.iter().any(|profile| {
                profile.id == expected
                    && previous.as_ref().is_some_and(|auth| {
                        auth.identity.fingerprint == profile.identity.fingerprint
                    })
            });
            if !still_active {
                return Err(Error::ConcurrentWrite);
            }
        }
        // Deny concurrent writes to the old inode on Windows, permit atomic replacement.
        let _auth_guard = system::guard_auth(&path)?;
        let previous_id = if let Some(ref old) = previous {
            let current = auth_read(&path)?;
            if current.digest() != old.digest() {
                return Err(Error::ConcurrentWrite);
            }
            Some(self.sync_payload(old, &mut state)?.0)
        } else {
            None
        };
        self.write_state(&state)?;
        if previous_id.as_deref() == Some(id) {
            if let Some(old) = &previous {
                if target.has_newer_refresh_than(old) {
                    if auth_read(&path)?.digest() != old.digest() {
                        return Err(Error::ConcurrentWrite);
                    }
                    atomic_write(&path, target.bytes())?;
                }
            }
            state.active_profile_id = Some(id.into());
            self.write_state(&state)?;
            return state
                .profiles
                .iter()
                .find(|p| p.id == id)
                .cloned()
                .ok_or(Error::Profile);
        }
        if let Some(ref old) = previous {
            save(
                &self.root.join("rollback.bin"),
                old.bytes(),
                self.protector.as_ref(),
            )?;
        }
        let journal = Journal {
            target: id.into(),
            previous: previous_id.clone(),
            had_auth: previous.is_some(),
        };
        json_write(&self.root.join("transaction.json"), &journal)?;
        if fault == Fault::BeforeReplace {
            return Err(Error::Recovery);
        }
        // Compare immediately before commit as well; external writers don't use our lock.
        if let Some(ref old) = previous {
            if auth_read(&path)?.digest() != old.digest() {
                self.finish_journal()?;
                return Err(Error::ConcurrentWrite);
            }
        }
        if let Err(e) = atomic_write(&path, target.bytes()) {
            self.rollback(&journal)?;
            return Err(e.into());
        }
        if fault == Fault::AfterReplace {
            return Err(Error::Recovery);
        }
        let verified = auth_read(&path).is_ok_and(|p| {
            p.identity.fingerprint == target.identity.fingerprint && p.digest() == target.digest()
        });
        if !verified || fault == Fault::Verification {
            self.rollback(&journal)?;
            return Err(Error::Verification);
        }
        state.previous_profile_id = previous_id;
        state.active_profile_id = Some(id.into());
        let p = state
            .profiles
            .iter_mut()
            .find(|p| p.id == id)
            .ok_or(Error::Profile)?;
        p.last_used_at = Some(now());
        let selected = p.clone();
        self.write_state(&state)?;
        self.finish_journal()?;
        Ok(selected)
    }
    fn finish_journal(&self) -> Result<()> {
        let path = self.root.join("transaction.json");
        if path.exists() {
            fs::remove_file(path)?;
        }
        // Keep one DPAPI-encrypted rollback for explicit repair/recovery.
        Ok(())
    }
    fn rollback(&self, journal: &Journal) -> Result<()> {
        if journal.had_auth {
            let bytes = load(&self.root.join("rollback.bin"), self.protector.as_ref())?;
            let old = AuthPayload::parse(bytes.to_vec())?;
            atomic_write(&self.home.join("auth.json"), old.bytes())?;
            if auth_read(&self.home.join("auth.json"))?.digest() != old.digest() {
                return Err(Error::Recovery);
            }
        }
        let mut state = self.state()?;
        state.active_profile_id = journal.previous.clone();
        self.write_state(&state)?;
        self.finish_journal()?;
        Ok(())
    }
    pub fn recover_startup(&self) -> Result<()> {
        let _lock = self.lock()?;
        let path = self.root.join("transaction.json");
        if !path.exists() {
            return Ok(());
        }
        let journal: Journal =
            serde_json::from_slice(&fs::read(path)?).map_err(|_| Error::Recovery)?;
        let mut state = self.state()?;
        let selected = self.payload(&journal.target, &state)?;
        if auth_read(&self.home.join("auth.json"))
            .is_ok_and(|a| a.identity.fingerprint == selected.identity.fingerprint)
        {
            state.active_profile_id = Some(journal.target);
            state.previous_profile_id = journal.previous;
            self.write_state(&state)?;
            self.finish_journal()?;
        } else {
            self.rollback(&journal)?;
        }
        audit(&self.root, "recovery", true);
        Ok(())
    }
    pub fn repair_active(&self) -> Result<()> {
        let _lock = self.lock()?;
        self.require_no_journal()?;
        let state = self.state()?;
        let id = state.active_profile_id.as_ref().ok_or(Error::Profile)?;
        // Never overwrite an unknown valid login during repair.
        let path = self.home.join("auth.json");
        if let Ok(current) = auth_read(&path) {
            if current.identity.fingerprint != self.payload(id, &state)?.identity.fingerprint {
                return Err(Error::UnknownActive);
            }
            return Ok(());
        }
        let payload = self.payload(id, &state)?;
        atomic_write(&path, payload.bytes())?;
        Ok(())
    }
    pub fn profile_home(&self, id: &str) -> Result<PathBuf> {
        if !valid_id(id) {
            return Err(Error::Profile);
        }
        Ok(self.hub.join("homes").join(id))
    }
    pub fn prepare_isolated(&self, id: &str) -> Result<PathBuf> {
        let _lock = self.lock()?;
        self.require_no_journal()?;
        let mut state = self.state()?;
        state.enabled_profile(id)?;
        let home = self.profile_home(id)?;
        private_dir(&home)?;
        let path = home.join("auth.json");
        let mut saved = self.payload(id, &state)?;
        if let Ok(global) = auth_read(&self.home.join("auth.json")) {
            if global.identity.fingerprint == saved.identity.fingerprint
                && global.has_newer_refresh_than(&saved)
            {
                self.sync_payload(&global, &mut state)?;
                self.write_state(&state)?;
                saved = global;
            }
        }
        if path.exists() {
            let _guard = system::guard_auth(&path)?;
            let isolated = auth_read(&path)?;
            if isolated.identity.fingerprint != saved.identity.fingerprint {
                return Err(Error::UnknownActive);
            }
            if saved.has_newer_refresh_than(&isolated) {
                if auth_read(&path)?.bytes() != isolated.bytes() {
                    return Err(Error::ConcurrentWrite);
                }
                atomic_write(&path, saved.bytes())?;
            } else if self.sync_payload(&isolated, &mut state)?.1 {
                self.write_state(&state)?;
            }
        } else {
            atomic_write(&path, saved.bytes())?;
        }
        let config_path = home.join("config.toml");
        let config = if config_path.exists() {
            fs::read_to_string(&config_path)?
        } else {
            String::new()
        };
        if codex_auth::storage_mode(&config)? != CredentialStore::File {
            atomic_write(
                &config_path,
                codex_auth::file_storage_config(&config)?.as_bytes(),
            )?;
        }
        Ok(home)
    }
    pub fn prepare_login(&self) -> Result<(String, PathBuf)> {
        let _lock = self.lock()?;
        self.require_no_journal()?;
        // Sync current credential without requiring a registered account for first run.
        if let Ok(auth) = auth_read(&self.home.join("auth.json")) {
            let mut state = self.state()?;
            if self
                .sync_payload(&auth, &mut state)
                .is_ok_and(|(_, changed)| changed)
            {
                self.write_state(&state)?;
            }
        }
        self.create_login_home()
    }
    fn create_login_home(&self) -> Result<(String, PathBuf)> {
        let id = uuid::Uuid::new_v4().to_string();
        let home = self.root.join("logins").join(&id);
        private_dir(&home)?;
        atomic_write(
            &home.join("config.toml"),
            b"cli_auth_credentials_store = \"file\"\n",
        )?;
        Ok((id, home))
    }
    pub fn prepare_profile_login(&self, profile_id: &str) -> Result<(String, PathBuf)> {
        let _lock = self.lock()?;
        self.require_no_journal()?;
        let state = self.state()?;
        state.enabled_profile(profile_id)?;
        self.payload(profile_id, &state)?;
        self.create_login_home()
    }
    pub fn cancel_profile_login(&self, login_id: &str) -> Result<()> {
        if !valid_id(login_id) {
            return Err(Error::Profile);
        }
        let home = self.root.join("logins").join(login_id);
        match fs::remove_dir_all(home) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error.into()),
        }
    }
    pub fn finish_profile_login(&self, login_id: &str, profile_id: &str) -> Result<Profile> {
        let _lock = self.lock()?;
        self.require_no_journal()?;
        if !valid_id(login_id) {
            return Err(Error::Profile);
        }
        let login_home = self.root.join("logins").join(login_id);
        let auth = auth_read(&login_home.join("auth.json")).map_err(|_| Error::LoginPending)?;
        let mut state = self.state()?;
        state.enabled_profile(profile_id)?;
        let profile_index = state
            .profiles
            .iter()
            .position(|profile| profile.id == profile_id)
            .ok_or(Error::Profile)?;
        if auth.identity.fingerprint != state.profiles[profile_index].identity.fingerprint {
            return Err(Error::LoginMismatch);
        }

        let previous_vault = self.payload(profile_id, &state)?;
        let vault_path = self.vault(profile_id)?;
        let mut destinations = Vec::new();
        if state.active_profile_id.as_deref() == Some(profile_id) {
            destinations.push(self.home.join("auth.json"));
        }
        let isolated_auth = self.profile_home(profile_id)?.join("auth.json");
        if isolated_auth.exists() && !destinations.contains(&isolated_auth) {
            destinations.push(isolated_auth);
        }

        let mut previous_files = Vec::with_capacity(destinations.len());
        let mut guards = Vec::with_capacity(destinations.len());
        for path in &destinations {
            let previous = if path.exists() {
                let payload = auth_read(path)?;
                if payload.identity.fingerprint != auth.identity.fingerprint {
                    return Err(Error::ConcurrentWrite);
                }
                Some(payload)
            } else {
                None
            };
            let guard = system::guard_auth(path)?;
            let unchanged = match (&previous, path.exists()) {
                (Some(old), true) => auth_read(path)?.digest() == old.digest(),
                (None, false) => true,
                _ => false,
            };
            if !unchanged {
                return Err(Error::ConcurrentWrite);
            }
            previous_files.push((path.clone(), previous));
            guards.push(guard);
        }

        for (index, path) in destinations.iter().enumerate() {
            if let Err(error) = atomic_write(path, auth.bytes()) {
                if !Self::restore_auth_files(&previous_files[..index]) {
                    return Err(Error::Recovery);
                }
                return Err(error.into());
            }
        }
        if let Err(error) = save(&vault_path, auth.bytes(), self.protector.as_ref()) {
            if !Self::restore_auth_files(&previous_files) {
                return Err(Error::Recovery);
            }
            return Err(error.into());
        }
        state.profiles[profile_index].last_synced_at = now();
        state.profiles[profile_index].identity = auth.identity.clone();
        let updated = state.profiles[profile_index].clone();
        if let Err(error) = self.write_state(&state) {
            let vault_restored =
                save(&vault_path, previous_vault.bytes(), self.protector.as_ref()).is_ok();
            let files_restored = Self::restore_auth_files(&previous_files);
            if !vault_restored || !files_restored {
                return Err(Error::Recovery);
            }
            return Err(error);
        }
        fs::remove_dir_all(login_home)?;
        drop(guards);
        Ok(updated)
    }
    fn restore_auth_files(previous: &[(PathBuf, Option<AuthPayload>)]) -> bool {
        let mut restored = true;
        for (path, payload) in previous.iter().rev() {
            let succeeded = match payload {
                Some(payload) => atomic_write(path, payload.bytes()).is_ok(),
                None => match fs::remove_file(path) {
                    Ok(()) => true,
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => true,
                    Err(_) => false,
                },
            };
            if !succeeded {
                restored = false;
            }
        }
        restored
    }
    pub fn finish_login(&self, id: &str, name: &str) -> Result<Profile> {
        let _lock = self.lock()?;
        self.require_no_journal()?;
        if !valid_id(id) {
            return Err(Error::Profile);
        }
        let home = self.root.join("logins").join(id);
        let auth = auth_read(&home.join("auth.json")).map_err(|_| Error::LoginPending)?;
        let mut state = self.state()?;
        let p = self.import_payload(name, auth, &mut state)?;
        self.write_state(&state)?;
        // Delete only after encrypted profile and metadata are durable.
        fs::remove_dir_all(home)?;
        audit(&self.root, "login", true);
        Ok(p)
    }
    pub fn reset_state(&self) -> Result<()> {
        let _lock = self.lock()?;
        self.require_no_journal()?;
        let source = self.root.join("state.json");
        if source.exists() {
            fs::copy(
                &source,
                self.root
                    .join(format!("state.backup-{}.json", uuid::Uuid::new_v4())),
            )?;
        }
        let mut state = self.state()?;
        state.active_profile_id = None;
        state.previous_profile_id = None;
        self.write_state(&state)
    }
    /// Stable-file polling watcher (two identical reads, not platform-specific event semantics).
    /// `observed` advances only after successful sync, so errors are retried.
    pub fn sync_files(&self, observed: &mut HashMap<PathBuf, String>) -> Result<bool> {
        let _lock = self.lock()?;
        self.require_no_journal()?;
        let mut state = self.state()?;
        let mut changed = false;
        let mut sources = vec![(self.home.join("auth.json"), None)];
        sources.extend(
            state
                .profiles
                .iter()
                .map(|p| {
                    Ok((
                        self.profile_home(&p.id)?.join("auth.json"),
                        Some(p.id.clone()),
                    ))
                })
                .collect::<Result<Vec<_>>>()?,
        );
        for (path, expected) in sources {
            let elapsed = std::time::Instant::now();
            if !path.exists() {
                continue;
            }
            let Ok(auth) = auth_read(&path) else {
                continue;
            };
            let digest = auth.digest();
            if observed.get(&path) == Some(&digest) {
                continue;
            }
            // Require a stable snapshot without exposing bytes to a background log.
            std::thread::sleep(std::time::Duration::from_millis(80));
            if !auth_read(&path).is_ok_and(|current| current.digest() == digest) {
                continue;
            }
            let profile = state
                .profiles
                .iter()
                .find(|p| p.identity.fingerprint == auth.identity.fingerprint);
            if profile.is_some_and(|p| expected.as_deref().is_none_or(|id| id == p.id)) {
                let (id, updated) = self.sync_payload(&auth, &mut state)?;
                if updated {
                    self.write_state(&state)?;
                    audit_result(
                        &self.root,
                        "session_sync",
                        Some(&id),
                        elapsed.elapsed(),
                        &Ok(()),
                    );
                    changed = true;
                }
            }
            observed.insert(path, digest);
        }
        Ok(changed)
    }
}
