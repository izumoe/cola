//! Pure-Rust local persistence for cached messages, drafts, and ATProto sessions.

use crate::auth::PersistedSession;
use crate::models::Message;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum StorageError {
    #[error("i/o error: {0}")]
    Io(#[from] std::io::Error),
    #[error("serialization error: {0}")]
    Serde(#[from] serde_json::Error),
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct StoreData {
    channels: BTreeMap<String, Vec<Message>>,
    drafts: BTreeMap<String, String>,
    #[serde(default)]
    session: Option<PersistedSession>,
}

/// Abstract persistence boundary used by `colibri-state`.
pub trait LocalStore: Send + Sync {
    fn save_messages(&self, channel_id: &str, messages: &[Message]) -> Result<(), StorageError>;
    fn load_messages(&self, channel_id: &str) -> Result<Vec<Message>, StorageError>;
    fn save_draft(&self, channel_id: &str, text: &str) -> Result<(), StorageError>;
    fn load_draft(&self, channel_id: &str) -> Result<Option<String>, StorageError>;
    fn save_session(&self, session: &PersistedSession) -> Result<(), StorageError>;
    fn load_session(&self) -> Result<Option<PersistedSession>, StorageError>;
    fn clear_session(&self) -> Result<(), StorageError>;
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
            .insert(channel_id.to_string(), messages.to_vec());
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
}

/// Atomic temp-file + rename JSON store.
#[derive(Debug)]
pub struct FileStore {
    path: PathBuf,
    write_lock: std::sync::Mutex<()>,
}

impl FileStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            write_lock: std::sync::Mutex::new(()),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn read_data(&self) -> Result<StoreData, StorageError> {
        if !self.path.exists() {
            return Ok(StoreData::default());
        }
        let bytes = fs::read(&self.path)?;
        Ok(serde_json::from_slice(&bytes)?)
    }

    fn write_data(&self, data: &StoreData) -> Result<(), StorageError> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_vec_pretty(data)?;
        let tmp_path = self.path.with_extension("json.tmp");
        {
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
        let _guard = self.write_lock.lock().expect("file store lock poisoned");
        let mut data = self.read_data()?;
        data.channels
            .insert(channel_id.to_string(), messages.to_vec());
        self.write_data(&data)
    }

    fn load_messages(&self, channel_id: &str) -> Result<Vec<Message>, StorageError> {
        let _guard = self.write_lock.lock().expect("file store lock poisoned");
        let data = self.read_data()?;
        Ok(data.channels.get(channel_id).cloned().unwrap_or_default())
    }

    fn save_draft(&self, channel_id: &str, text: &str) -> Result<(), StorageError> {
        let _guard = self.write_lock.lock().expect("file store lock poisoned");
        let mut data = self.read_data()?;
        if text.is_empty() {
            data.drafts.remove(channel_id);
        } else {
            data.drafts.insert(channel_id.to_string(), text.to_string());
        }
        self.write_data(&data)
    }

    fn load_draft(&self, channel_id: &str) -> Result<Option<String>, StorageError> {
        let _guard = self.write_lock.lock().expect("file store lock poisoned");
        let data = self.read_data()?;
        Ok(data.drafts.get(channel_id).cloned())
    }

    fn save_session(&self, session: &PersistedSession) -> Result<(), StorageError> {
        let _guard = self.write_lock.lock().expect("file store lock poisoned");
        let mut data = self.read_data()?;
        data.session = Some(session.clone());
        self.write_data(&data)
    }

    fn load_session(&self) -> Result<Option<PersistedSession>, StorageError> {
        let _guard = self.write_lock.lock().expect("file store lock poisoned");
        let data = self.read_data()?;
        Ok(data.session)
    }

    fn clear_session(&self) -> Result<(), StorageError> {
        let _guard = self.write_lock.lock().expect("file store lock poisoned");
        let mut data = self.read_data()?;
        data.session = None;
        self.write_data(&data)
    }
}
