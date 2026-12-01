use crate::core::config::VaultConfig;
use crate::core::db::{get_connection, init_schema};
use crate::core::sync::{compute_sync_plan, execute_sync};
use anyhow::{anyhow, Result};
use rusqlite::Connection;
use std::fs;
use std::path::{Path, PathBuf};

pub const VAULT_DIR: &str = ".hyperresearch";
pub const CONFIG_FILE: &str = "config.toml";
pub const DB_FILE: &str = "vault.db";

pub struct Vault {
    pub root: PathBuf,
    pub config: VaultConfig,
    pub db: Connection,
}

impl Vault {
    pub fn init(root: &Path, name: &str, research_dir: &str) -> Result<Self> {
        let root = if root.is_absolute() {
            root.to_path_buf()
        } else {
            std::env::current_dir()?.join(root)
        };
        let meta_dir = root.join(VAULT_DIR);
        if meta_dir.join(CONFIG_FILE).exists() {
            return Err(anyhow!("Vault already exists at {}", root.display()));
        }
        fs::create_dir_all(&meta_dir)?;
        fs::create_dir_all(root.join(research_dir))?;

        let mut config = VaultConfig::default();
        config.name = name.to_string();
        config.research_dir = research_dir.to_string();
        config.save(&meta_dir.join(CONFIG_FILE))?;

        let db = get_connection(&meta_dir.join(DB_FILE))?;
        init_schema(&db)?;

        Ok(Self { root, config, db })
    }

    pub fn open(root: &Path) -> Result<Self> {
        let meta_dir = root.join(VAULT_DIR);
        if !meta_dir.exists() {
            return Err(anyhow!("No hyperresearch vault found at {}", root.display()));
        }
        let config = VaultConfig::load(&meta_dir.join(CONFIG_FILE))?;
        let db = get_connection(&meta_dir.join(DB_FILE))?;
        init_schema(&db)?;
        Ok(Self {
            root: root.to_path_buf(),
            config,
            db,
        })
    }

    pub fn discover() -> Result<Self> {
        if let Ok(env_root) = std::env::var("HYPERRESEARCH_VAULT") {
            let p = PathBuf::from(env_root);
            if p.join(VAULT_DIR).exists() {
                return Self::open(&p);
            }
        }
        let mut cur = std::env::current_dir()?;
        loop {
            if cur.join(VAULT_DIR).exists() {
                return Self::open(&cur);
            }
            if !cur.pop() {
                break;
            }
        }
        Err(anyhow!(
            "No hyperresearch vault found in current directory or any parent. Run `hyperresearch init` first."
        ))
    }

    pub fn config_path(&self) -> PathBuf {
        self.root.join(VAULT_DIR).join(CONFIG_FILE)
    }

    pub fn db_path(&self) -> PathBuf {
        self.root.join(VAULT_DIR).join(DB_FILE)
    }

    pub fn research_path(&self) -> PathBuf {
        self.root.join(&self.config.research_dir)
    }

    pub fn runs_dir(&self) -> PathBuf {
        self.root.join("_runs")
    }

    pub fn assets_dir(&self) -> PathBuf {
        self.root.join("assets")
    }

    pub fn auto_sync(&self) -> Result<()> {
        if self.config.auto_sync {
            let plan = compute_sync_plan(self, false)?;
            if !plan.to_add.is_empty() || !plan.to_update.is_empty() || !plan.to_delete.is_empty() {
                let _ = execute_sync(self, &plan)?;
            }
        }
        Ok(())
    }
}
