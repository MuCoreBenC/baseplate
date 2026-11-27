//! 版本账本：`preset-versions.json`。
//!
//! # 它只记一件事：某个序号对应哪一份内容
//!
//! ```text
//! { "schema": 1, "channel": "base", "current": 2,
//!   "versions": [ { "serial": 1, "contentDigest": "…", "publishedAt": "…" },
//!                 { "serial": 2, "contentDigest": "…", "publishedAt": "…" } ] }
//! ```
//!
//! **不记适用范围。** 范围住在目录里（[`crate::catalog::Catalog`]），改范围不动账本 ——
//! 这与"一个序号绑一份不可变内容"是同一条规矩：范围是"谁能用它"，不是"它是什么"。
//!
//! # 冲突判据
//!
//! 同一个序号出现两份不同 `contentDigest` ⇒ `VERSION_CONFLICT`。
//! 同序号、同内容、只是范围不同 ⇒ 不是冲突（那是改范围事务的事）。
//! 旧实现按整条结构比较，改一次范围就被判成冲突 —— 那是把"内容"与"规则"绑成了一个版本。

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

pub const LEDGER_FILE: &str = "preset-versions.json";
pub const LEDGER_SCHEMA: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LedgerEntry {
    pub serial: u64,
    /// 这一版预设内容的摘要（[`crate::digest::content_digest`]）
    pub content_digest: String,
    /// 第一次定版时刻；改范围不改它
    pub published_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Ledger {
    #[serde(default = "default_schema")]
    pub schema: u32,
    pub channel: String,
    /// 这条线最新的号（= `versions[].serial` 的最大值）
    pub current: u64,
    #[serde(default)]
    pub versions: Vec<LedgerEntry>,
}

fn default_schema() -> u32 {
    LEDGER_SCHEMA
}

impl Ledger {
    pub fn new(channel: impl Into<String>) -> Self {
        Self {
            schema: LEDGER_SCHEMA,
            channel: channel.into(),
            current: 0,
            versions: Vec::new(),
        }
    }

    pub fn entry(&self, serial: u64) -> Option<&LedgerEntry> {
        self.versions.iter().find(|v| v.serial == serial)
    }

    pub fn latest(&self) -> Option<&LedgerEntry> {
        self.versions.iter().max_by_key(|v| v.serial)
    }

    pub fn next_serial(&self) -> u64 {
        self.current
            .max(self.versions.iter().map(|v| v.serial).max().unwrap_or(0))
            + 1
    }

    /// 追加一条。`true` = 真的新增；`false` = 同号同内容（幂等）。
    ///
    /// 同号不同内容 ⇒ `VERSION_CONFLICT`，并把两边的摘要都带出来 ——
    /// 现场只剩这两个字符串能说明发生了什么。
    pub fn append(&mut self, entry: LedgerEntry) -> Result<bool> {
        if let Some(old) = self.entry(entry.serial) {
            if old.content_digest == entry.content_digest {
                return Ok(false);
            }
            return Err(Error::conflict(format!(
                "第 {} 版已经登记过，这一份内容与它不同 —— 一个序号不能对应两份内容",
                entry.serial
            ))
            .with_detail(format!(
                "已登记 {}；这一次 {}。要改内容请发第 {} 版",
                old.content_digest,
                entry.content_digest,
                entry.serial + 1
            )));
        }
        self.current = self.current.max(entry.serial);
        self.versions.push(entry);
        self.versions.sort_by_key(|v| v.serial);
        Ok(true)
    }

    /// 账本与盘上目录对不对得上。
    ///
    /// 只比内容摘要：`catalogRevision`、发布时间、范围都不在这一格里，
    /// 所以"只改了范围"不会被这里误判成篡改。
    pub fn check_digest(&self, serial: u64, digest: &str) -> Result<()> {
        let Some(entry) = self.entry(serial) else {
            return Ok(());
        };
        if entry.content_digest != digest {
            return Err(Error::tampered(format!(
                "第 {serial} 版的内容已经被改写 —— 这一版不能再同步，请发第 {} 版",
                serial + 1
            ))
            .with_detail(format!(
                "账本登记 {}，盘上实测 {digest}",
                entry.content_digest
            )));
        }
        Ok(())
    }
}

pub fn ledger_path(delivery_dir: &Path) -> PathBuf {
    delivery_dir.join(LEDGER_FILE)
}

pub fn load(delivery_dir: &Path) -> Result<Option<Ledger>> {
    let path = ledger_path(delivery_dir);
    match std::fs::read(&path) {
        Ok(bytes) => {
            let ledger: Ledger = serde_json::from_slice(&bytes).map_err(|e| {
                Error::corrupted("版本账本读不出来").with_detail(format!("{}：{e}", path.display()))
            })?;
            if ledger.schema != LEDGER_SCHEMA {
                return Err(Error::corrupted(format!(
                    "版本账本 schema 是 {}，本程序只认 {LEDGER_SCHEMA}",
                    ledger.schema
                )));
            }
            Ok(Some(ledger))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(Error::io(format!("读不出 {}", path.display())).with_detail(e.to_string())),
    }
}

pub fn save(delivery_dir: &Path, ledger: &Ledger) -> Result<()> {
    let path = ledger_path(delivery_dir);
    let text = serde_json::to_string_pretty(ledger)
        .map_err(|e| Error::corrupted("版本账本序列化失败").with_detail(e.to_string()))?;
    crate::publish::write_atomic(&path, format!("{text}\n").as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(serial: u64, digest: &str, at: &str) -> LedgerEntry {
        LedgerEntry {
            serial,
            content_digest: digest.to_owned(),
            published_at: at.to_owned(),
        }
    }

    #[test]
    fn appending_the_same_version_twice_is_idempotent() {
        let mut l = Ledger::new("base");
        assert!(l.append(entry(1, "aa", "t1")).unwrap());
        assert!(
            !l.append(entry(1, "aa", "t1")).unwrap(),
            "同号同内容 = 幂等"
        );
        assert_eq!(l.current, 1);
        assert_eq!(l.versions.len(), 1);
    }

    #[test]
    fn one_serial_with_two_contents_is_a_conflict() {
        let mut l = Ledger::new("base");
        l.append(entry(1, "aa", "t1")).unwrap();
        let err = l.append(entry(1, "bb", "t2")).unwrap_err();
        assert_eq!(err.code, crate::error::Code::Conflict);
        assert!(err.detail.unwrap_or_default().contains("发第 2 版"));
    }

    #[test]
    fn the_next_serial_never_reuses_a_number() {
        let mut l = Ledger::new("base");
        l.append(entry(2, "aa", "t")).unwrap();
        l.append(entry(5, "bb", "t")).unwrap();
        assert_eq!(l.next_serial(), 6);
    }

    #[test]
    fn digest_mismatch_reads_as_tampering() {
        let mut l = Ledger::new("base");
        l.append(entry(1, "aa", "t")).unwrap();
        assert!(l.check_digest(1, "aa").is_ok());
        let err = l.check_digest(1, "bb").unwrap_err();
        assert_eq!(err.code, crate::error::Code::Tampered);
    }

    #[test]
    fn an_unknown_serial_is_not_a_tamper() {
        let l = Ledger::new("base");
        assert!(
            l.check_digest(7, "whatever").is_ok(),
            "账本没这一号 ⇒ 不判篡改"
        );
    }
}
