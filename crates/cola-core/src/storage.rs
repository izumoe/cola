//! Pure-Rust local persistence for cached messages, drafts, and ATProto sessions.

use crate::auth::PersistedSession;
use crate::models::{Channel, CustomEmoji, Message, Space};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use thiserror::Error;

const MAX_CACHED_MESSAGES_PER_CHANNEL: usize = 50;

#[derive(Debug, Error)]
pub enum StorageError {
    #[error("i/o error: {0}")]
    Io(#[from] std::io::Error),
    #[error("serialization error: {0}")]
    Serde(#[from] serde_json::Error),
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct WorkspaceCache {
    #[serde(default)]
    pub spaces: Vec<Space>,
    #[serde(default)]
    pub channels_by_space: BTreeMap<String, Vec<Channel>>,
    #[serde(default)]
    pub last_active_space_id: Option<String>,
    #[serde(default)]
    pub last_active_channel_id: Option<String>,
    #[serde(default)]
    pub muted_space_ids: Vec<String>,
    #[serde(default)]
    pub muted_channel_ids: Vec<String>,
    #[serde(default)]
    pub reaction_usage: BTreeMap<String, u32>,
    #[serde(default)]
    pub last_channel_by_space: BTreeMap<String, String>,
    #[serde(default = "default_true")]
    pub animate_gifs: bool,
    #[serde(default)]
    pub cached_emojis: Vec<CustomEmoji>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct StoreData {
    channels: BTreeMap<String, Vec<Message>>,
    drafts: BTreeMap<String, String>,
    #[serde(default)]
    session: Option<PersistedSession>,
    #[serde(default)]
    workspace: WorkspaceCache,
}

/// Abstract persistence boundary used by `cola-state`.
pub trait LocalStore: Send + Sync {
    fn save_messages(&self, channel_id: &str, messages: &[Message]) -> Result<(), StorageError>;
    fn load_messages(&self, channel_id: &str) -> Result<Vec<Message>, StorageError>;
    fn save_draft(&self, channel_id: &str, text: &str) -> Result<(), StorageError>;
    fn load_draft(&self, channel_id: &str) -> Result<Option<String>, StorageError>;
    fn save_session(&self, session: &PersistedSession) -> Result<(), StorageError>;
    fn load_session(&self) -> Result<Option<PersistedSession>, StorageError>;
    fn clear_session(&self) -> Result<(), StorageError>;
    fn save_workspace_cache(&self, _cache: &WorkspaceCache) -> Result<(), StorageError> {
        Ok(())
    }
    fn load_workspace_cache(&self) -> Result<WorkspaceCache, StorageError> {
        Ok(WorkspaceCache::default())
    }
    fn clear_workspace_cache(&self) -> Result<(), StorageError> {
        Ok(())
    }
}

fn cap_messages(messages: &[Message]) -> Vec<Message> {
    let start = messages.len().saturating_sub(MAX_CACHED_MESSAGES_PER_CHANNEL);
    messages[start..].to_vec()
}

/// Thread-safe in-memory store for unit tests and ephemeral preview sessions.
#[derive(Debug, Default)]
pub struct InMemoryStore {
    data: std::sync::Mutex<StoreData>,
}

impl InMemoryStore {
    pub fn new() -> Self {
        Self::default()
    }
}

impl LocalStore for InMemoryStore {
    fn save_messages(&self, channel_id: &str, messages: &[Message]) -> Result<(), StorageError> {
        let mut data = self.data.lock().expect("store mutex poisoned");
        data.channels
            .insert(channel_id.to_string(), cap_messages(messages));
        Ok(())
    }

    fn load_messages(&self, channel_id: &str) -> Result<Vec<Message>, StorageError> {
        let data = self.data.lock().expect("store mutex poisoned");
        Ok(data.channels.get(channel_id).cloned().unwrap_or_default())
    }

    fn save_draft(&self, channel_id: &str, text: &str) -> Result<(), StorageError> {
        let mut data = self.data.lock().expect("store mutex poisoned");
        if text.is_empty() {
            data.drafts.remove(channel_id);
        } else {
            data.drafts.insert(channel_id.to_string(), text.to_string());
        }
        Ok(())
    }

    fn load_draft(&self, channel_id: &str) -> Result<Option<String>, StorageError> {
        let data = self.data.lock().expect("store mutex poisoned");
        Ok(data.drafts.get(channel_id).cloned())
    }

    fn save_session(&self, session: &PersistedSession) -> Result<(), StorageError> {
        let mut data = self.data.lock().expect("store mutex poisoned");
        data.session = Some(session.clone());
        Ok(())
    }

    fn load_session(&self) -> Result<Option<PersistedSession>, StorageError> {
        let data = self.data.lock().expect("store mutex poisoned");
        Ok(data.session.clone())
    }

    fn clear_session(&self) -> Result<(), StorageError> {
        let mut data = self.data.lock().expect("store mutex poisoned");
        data.session = None;
        Ok(())
    }

    fn save_workspace_cache(&self, cache: &WorkspaceCache) -> Result<(), StorageError> {
        let mut data = self.data.lock().expect("store mutex poisoned");
        data.workspace = cache.clone();
        Ok(())
    }

    fn load_workspace_cache(&self) -> Result<WorkspaceCache, StorageError> {
        let data = self.data.lock().expect("store mutex poisoned");
        Ok(data.workspace.clone())
    }

    fn clear_workspace_cache(&self) -> Result<(), StorageError> {
        let mut data = self.data.lock().expect("store mutex poisoned");
        data.workspace = WorkspaceCache::default();
        data.channels.clear();
        Ok(())
    }
}

/// Atomic temp-file + rename JSON store with an in-memory mirror to avoid
/// re-reading and re-parsing the full store on every read/write.
#[derive(Debug)]
pub struct FileStore {
    path: PathBuf,
    cache: std::sync::Mutex<Option<StoreData>>,
}

impl FileStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            cache: std::sync::Mutex::new(None),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn ensure_loaded<'a>(
        &self,
        guard: &'a mut Option<StoreData>,
    ) -> Result<&'a mut StoreData, StorageError> {
        if guard.is_none() {
            let loaded = if self.path.exists() {
                let bytes = fs::read(&self.path)?;
                serde_json::from_slice(&bytes)?
            } else {
                StoreData::default()
            };
            *guard = Some(loaded);
        }
        Ok(guard.as_mut().expect("cache populated"))
    }

    fn write_data(&self, data: &StoreData) -> Result<(), StorageError> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_vec(data)?;
        let tmp_path = self.path.with_extension("json.tmp");
        {
            #[cfg(unix)]
            let mut file = {
                use std::os::unix::fs::OpenOptionsExt;
                fs::OpenOptions::new()
                    .write(true)
                    .create(true)
                    .truncate(true)
                    .mode(0o600)
                    .open(&tmp_path)?
            };
            #[cfg(not(unix))]
            let mut file = fs::File::create(&tmp_path)?;
            file.write_all(&json)?;
            file.sync_all()?;
        }
        fs::rename(&tmp_path, &self.path)?;
        Ok(())
    }
}

impl LocalStore for FileStore {
    fn save_messages(&self, channel_id: &str, messages: &[Message]) -> Result<(), StorageError> {
        let mut guard = self.cache.lock().expect("file store lock poisoned");
        let data = self.ensure_loaded(&mut guard)?;
        data.channels
            .insert(channel_id.to_string(), cap_messages(messages));
        self.write_data(data)
    }

    fn load_messages(&self, channel_id: &str) -> Result<Vec<Message>, StorageError> {
        let mut guard = self.cache.lock().expect("file store lock poisoned");
        let data = self.ensure_loaded(&mut guard)?;
        Ok(data.channels.get(channel_id).cloned().unwrap_or_default())
    }

    fn save_draft(&self, channel_id: &str, text: &str) -> Result<(), StorageError> {
        let mut guard = self.cache.lock().expect("file store lock poisoned");
        let data = self.ensure_loaded(&mut guard)?;
        if text.is_empty() {
            data.drafts.remove(channel_id);
        } else {
            data.drafts.insert(channel_id.to_string(), text.to_string());
        }
        self.write_data(data)
    }

    fn load_draft(&self, channel_id: &str) -> Result<Option<String>, StorageError> {
        let mut guard = self.cache.lock().expect("file store lock poisoned");
        let data = self.ensure_loaded(&mut guard)?;
        Ok(data.drafts.get(channel_id).cloned())
    }

    fn save_session(&self, session: &PersistedSession) -> Result<(), StorageError> {
        let mut guard = self.cache.lock().expect("file store lock poisoned");
        let data = self.ensure_loaded(&mut guard)?;
        data.session = Some(session.clone());
        self.write_data(data)
    }

    fn load_session(&self) -> Result<Option<PersistedSession>, StorageError> {
        let mut guard = self.cache.lock().expect("file store lock poisoned");
        let data = self.ensure_loaded(&mut guard)?;
        Ok(data.session.clone())
    }

    fn clear_session(&self) -> Result<(), StorageError> {
        let mut guard = self.cache.lock().expect("file store lock poisoned");
        let data = self.ensure_loaded(&mut guard)?;
        data.session = None;
        self.write_data(data)
    }

    fn save_workspace_cache(&self, cache: &WorkspaceCache) -> Result<(), StorageError> {
        let mut guard = self.cache.lock().expect("file store lock poisoned");
        let data = self.ensure_loaded(&mut guard)?;
        data.workspace = cache.clone();
        self.write_data(data)
    }

    fn load_workspace_cache(&self) -> Result<WorkspaceCache, StorageError> {
        let mut guard = self.cache.lock().expect("file store lock poisoned");
        let data = self.ensure_loaded(&mut guard)?;
        Ok(data.workspace.clone())
    }

    fn clear_workspace_cache(&self) -> Result<(), StorageError> {
        let mut guard = self.cache.lock().expect("file store lock poisoned");
        let data = self.ensure_loaded(&mut guard)?;
        data.workspace = WorkspaceCache::default();
        data.channels.clear();
        self.write_data(data)
    }
}
