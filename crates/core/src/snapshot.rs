//! 多版本快照：`delivery/versions/<serial>/` 与选版表 `versions/index.json`。
//!
//! # 为什么保留多版
//!
//! 范围会被修正，而且可能**缩小**。若云端只留最新一版，落在新范围外的客户端
//! 就既拿不到新版、也回不到旧版 —— 等于被锁死。保留快照后，客户端永远能取到
//! "自己能消费的最新一版"。
//!
//! # 选版表只放判断所需的最小信息
//!
//! 客户端不必把每一版的目录都拉下来：先读 `index.json`，按范围过滤，再只取命中的
//! 那一份目录与文件。表里每一条都要有 `clientVersionRange`（唯一兼容真值）与
//! `catalogRevision`（"目录变了"的判据）。

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::range::VersionRange;

pub const VERSIONS_DIR: &str = "versions";
pub const INDEX_FILE: &str = "index.json";
pub const INDEX_SCHEMA: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionRef {
    pub serial: u64,
    pub client_version_range: String,
    pub catalog_revision: String,
    pub revision: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub generated_at: Option<String>,
    pub published_at: String,
    #[serde(default)]
    pub recommended: bool,
    /// 相对**交付根**的目录：`versions/<serial>`
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionIndex {
    #[serde(default = "default_schema")]
    pub schema: u32,
    pub channel: String,
    #[serde(default)]
    pub versions: Vec<VersionRef>,
}

fn default_schema() -> u32 {
    INDEX_SCHEMA
}

impl VersionIndex {
    pub fn new(channel: impl Into<String>) -> Self {
        Self {
            schema: INDEX_SCHEMA,
            channel: channel.into(),
            versions: Vec::new(),
        }
    }

    pub fn latest(&self) -> Option<&VersionRef> {
        self.versions.iter().max_by_key(|v| v.serial)
    }

    pub fn get(&self, serial: u64) -> Option<&VersionRef> {
        self.versions.iter().find(|v| v.serial == serial)
    }

    /// 插入或替换同一序号（改范围事务就靠"替换"这一个动作）。
    pub fn upsert(&mut self, entry: VersionRef) {
        match self.versions.iter_mut().find(|v| v.serial == entry.serial) {
            Some(slot) => *slot = entry,
            None => self.versions.push(entry),
        }
        self.versions.sort_by_key(|v| v.serial);
    }

    /// **唯一选版入口**：能消费这一版的、序号最大的那一条。
    ///
    /// 没有命中 ⇒ `None`（调用方如实说"没有适用于当前版本的预设"，
    /// 不回落到范围外的版本 —— 那等于绕过了唯一真值）。
    pub fn pick_for(&self, app_version: &str) -> Option<&VersionRef> {
        let app = crate::version::Version::parse(app_version).ok()?;
        self.versions
            .iter()
            .filter(|v| {
                VersionRange::parse(&v.client_version_range)
                    .map(|r| r.contains_version(app))
                    .unwrap_or(false)
            })
            .max_by_key(|v| v.serial)
    }
}

pub fn versions_dir(delivery_dir: &Path) -> PathBuf {
    delivery_dir.join(VERSIONS_DIR)
}

pub fn index_path(delivery_dir: &Path) -> PathBuf {
    versions_dir(delivery_dir).join(INDEX_FILE)
}

pub fn load_index(delivery_dir: &Path) -> Result<Option<VersionIndex>> {
    let path = index_path(delivery_dir);
    match std::fs::read(&path) {
        Ok(bytes) => {
            let index: VersionIndex = serde_json::from_slice(&bytes).map_err(|e| {
                Error::corrupted("选版表读不出来").with_detail(format!("{}：{e}", path.display()))
            })?;
            if index.schema != INDEX_SCHEMA {
                return Err(Error::corrupted(format!(
                    "选版表 schema 是 {}，本程序只认 {INDEX_SCHEMA}",
                    index.schema
                )));
            }
            Ok(Some(index))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(Error::io(format!("读不出 {}", path.display())).with_detail(e.to_string())),
    }
}

pub fn save_index(delivery_dir: &Path, index: &VersionIndex) -> Result<()> {
    let path = index_path(delivery_dir);
    let text = serde_json::to_string_pretty(index)
        .map_err(|e| Error::corrupted("选版表序列化失败").with_detail(e.to_string()))?;
    crate::publish::write_atomic(&path, format!("{text}\n").as_bytes())
}

/// 某一版的快照目录（相对交付根）。
pub fn snapshot_rel(serial: u64) -> String {
    format!("{VERSIONS_DIR}/{serial}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(serial: u64, range: &str) -> VersionRef {
        VersionRef {
            serial,
            client_version_range: range.to_owned(),
            catalog_revision: format!("cat-{serial}"),
            revision: format!("rev-{serial}"),
            generated_at: Some("2026-11-27T00:00:00Z".into()),
            published_at: "2026-11-27T00:10:00Z".into(),
            recommended: serial == 2,
            path: format!("versions/{serial}"),
        }
    }

    #[test]
    fn picks_the_newest_version_the_client_can_consume() {
        let mut index = VersionIndex::new("base");
        index.upsert(entry(1, ">=0.1.0 <0.2.0"));
        index.upsert(entry(2, ">=0.2.0 <0.3.0"));
        index.upsert(entry(3, ">=0.2.5 <0.3.0"));

        assert_eq!(index.pick_for("0.2.6").unwrap().serial, 3, "范围内取最大号");
        assert_eq!(
            index.pick_for("0.2.1").unwrap().serial,
            2,
            "跳过还够不着的那一版"
        );
        assert_eq!(index.pick_for("0.1.5").unwrap().serial, 1, "回落到旧版");
        assert!(index.pick_for("0.3.0").is_none(), "全都不在范围内 ⇒ 不回退");
    }

    #[test]
    fn a_broken_range_entry_is_ignored_not_guessed() {
        let mut index = VersionIndex::new("base");
        index.upsert(entry(1, "0.0.19"));
        assert!(index.pick_for("0.0.19").is_none());
    }

    #[test]
    fn upsert_replaces_the_same_serial() {
        let mut index = VersionIndex::new("base");
        index.upsert(entry(1, ">=0.1.0 <0.2.0"));
        let mut changed = entry(1, ">=0.1.0 <0.5.0");
        changed.catalog_revision = "cat-after".into();
        index.upsert(changed);
        assert_eq!(index.versions.len(), 1);
        assert_eq!(index.get(1).unwrap().catalog_revision, "cat-after");
    }
}
