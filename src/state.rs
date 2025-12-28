//! State management for workspace-cwd bindings.
//!
//! State is stored as JSON in XDG_RUNTIME_DIR (session-only, cleared on logout).

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct State {
    pub bindings: HashMap<u64, PathBuf>,
}

impl State {
    fn state_path() -> PathBuf {
        let runtime_dir =
            std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".to_string());
        PathBuf::from(runtime_dir).join("niri-workspace-cwd.json")
    }

    pub fn load() -> Result<Self> {
        let path = Self::state_path();
        if !path.exists() {
            return Ok(Self::default());
        }
        let contents =
            std::fs::read_to_string(&path).context("Failed to read state file")?;
        serde_json::from_str(&contents).context("Failed to parse state file")
    }

    pub fn save(&self) -> Result<()> {
        let path = Self::state_path();
        let contents =
            serde_json::to_string_pretty(self).context("Failed to serialize state")?;
        std::fs::write(&path, contents).context("Failed to write state file")
    }
}
