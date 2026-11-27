//! 消费端：检查、下载、采用、落盘。
//!
//! # 一条路径，五个入口
//!
//! 客户端每一件事（检查更新 / 下载 / 应用 / 恢复 / 逐项更新）都从这里出数，
//! "能不能用"只问 [`ensure_consumable`] 一处。这不是洁癖：
//! 兼容判断散成五份，改范围那天必然漏掉其中一份，而漏掉的那一份会让
//! 范围外的客户端装上一份它读不懂的数据。
//!
//! # 落盘形状
//!
//! ```text
//! run/client/
//!   store/<sha256>        按内容寻址（同一份内容只存一次）
//!   adopted.json          已经下载并接受的那一版
//!   active/<path>         真正"装好"的那一份
//!   active.json           装的是哪一版
//! ```
//!
//! 下载失败不会改动 `adopted.json`：**下载 ≠ 接受**。

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::catalog::Catalog;
use crate::digest::sha256_hex;
use crate::error::{Error, Result};
use crate::events;
use crate::range::VersionRange;
use crate::snapshot::{VersionIndex, VersionRef};
use crate::source::{self, Source};

pub const ADOPTED_FILE: &str = "adopted.json";
pub const ACTIVE_FILE: &str = "active.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdoptedFile {
    pub path: String,
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Adopted {
    pub serial: u64,
    pub catalog_revision: String,
    pub revision: String,
    pub adopted_at: String,
    pub files: Vec<AdoptedFile>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckReport {
    pub up_to_date: bool,
    /// 本机已经接受的是第几版
    pub local_serial: Option<u64>,
    /// 云端最新一版（不管本机能不能用）
    pub remote_serial: Option<u64>,
    /// 本机**能消费**的最新一版
    pub chosen_serial: Option<u64>,
    pub client_version_range: Option<String>,
    pub catalog_revision: Option<String>,
    /// 本机版本是否落在范围内
    pub readable: bool,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadReport {
    pub serial: u64,
    pub files: usize,
    pub bytes: u64,
    pub adopted: bool,
}

/// **唯一**兼容判定：当前软件能不能消费这一版。
pub fn ensure_consumable(range_text: &str, app_version: &str) -> Result<()> {
    let range = VersionRange::parse(range_text)?;
    if range.contains(app_version) {
        return Ok(());
    }
    Err(
        Error::out_of_range(format!("这一版预设不适用于当前版本 {app_version}"))
            .with_detail(format!("适用范围：{range_text}")),
    )
}

pub fn client_dir(root: &Path) -> PathBuf {
    crate::events::run_dir(root).join("client")
}

pub fn store_dir(root: &Path) -> PathBuf {
    client_dir(root).join("store")
}

pub fn active_dir(root: &Path) -> PathBuf {
    client_dir(root).join("active")
}

fn adopted_path(root: &Path) -> PathBuf {
    client_dir(root).join(ADOPTED_FILE)
}

pub fn load_adopted(root: &Path) -> Result<Option<Adopted>> {
    match std::fs::read(adopted_path(root)) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|e| Error::corrupted("本机已接受记录读不出来").with_detail(e.to_string())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(Error::io(e.to_string())),
    }
}

fn save_adopted(root: &Path, adopted: &Adopted) -> Result<()> {
    let text = serde_json::to_string_pretty(adopted)
        .map_err(|e| Error::io("已接受记录序列化失败").with_detail(e.to_string()))?;
    crate::publish::write_atomic(&adopted_path(root), format!("{text}\n").as_bytes())
}

fn open_source(root: &Path) -> Result<Source> {
    Source::new(source::load_config(root)?)
}

fn fetch_index(root: &Path) -> Result<VersionIndex> {
    let source = open_source(root)?;
    let bytes = source.read_rel("delivery/versions/index.json")?;
    serde_json::from_slice(&bytes)
        .map_err(|e| Error::corrupted("云端选版表读不出来").with_detail(e.to_string()))
}

/// 检查更新：**不改任何状态**。
pub fn check(root: &Path, app_version: &str, actor: &str) -> Result<CheckReport> {
    let adopted = load_adopted(root)?;
    let index = match fetch_index(root) {
        Ok(index) => index,
        Err(e) if e.code == crate::error::Code::NotFound => {
            return Ok(CheckReport {
                up_to_date: true,
                local_serial: adopted.as_ref().map(|a| a.serial),
                remote_serial: None,
                chosen_serial: None,
                client_version_range: None,
                catalog_revision: None,
                readable: false,
                message: "云端还没有发布过任何版本".to_owned(),
            });
        }
        Err(e) => return Err(e),
    };

    let remote = index.latest().cloned();
    let chosen = index.pick_for(app_version).cloned();
    let up_to_date = match (&adopted, &chosen) {
        (Some(a), Some(c)) => a.serial == c.serial && a.catalog_revision == c.catalog_revision,
        (Some(_), None) => true,
        (None, None) => true,
        (None, Some(_)) => false,
    };
    let message = match (&chosen, &adopted) {
        (Some(c), Some(a)) if a.serial == c.serial && a.catalog_revision == c.catalog_revision => {
            format!("已是最新（第 {} 版）", c.serial)
        }
        (Some(c), Some(a)) if a.serial == c.serial => {
            format!("第 {} 版目录有更新（适用范围变了）", c.serial)
        }
        (Some(c), Some(a)) if c.serial < a.serial => {
            format!("当前版本用不了第 {} 版，回落到第 {} 版", a.serial, c.serial)
        }
        (Some(c), Some(a)) => format!("有新版：第 {} 版（本机第 {} 版）", c.serial, a.serial),
        (Some(c), None) => format!("可下载：第 {} 版", c.serial),
        (None, _) => format!(
            "没有适用于 {app_version} 的版本（云端最新是第 {} 版）",
            remote.as_ref().map(|r| r.serial).unwrap_or(0)
        ),
    };

    let report = CheckReport {
        up_to_date,
        local_serial: adopted.as_ref().map(|a| a.serial),
        remote_serial: remote.as_ref().map(|r| r.serial),
        chosen_serial: chosen.as_ref().map(|c| c.serial),
        client_version_range: chosen.as_ref().map(|c| c.client_version_range.clone()),
        catalog_revision: chosen.as_ref().map(|c| c.catalog_revision.clone()),
        readable: chosen.is_some(),
        message,
    };
    events::append(
        root,
        actor,
        "check",
        serde_json::json!({
            "upToDate": report.up_to_date,
            "localSerial": report.local_serial,
            "chosenSerial": report.chosen_serial,
            "readable": report.readable,
        }),
    )?;
    Ok(report)
}

fn fetch_catalog(root: &Path, entry: &VersionRef) -> Result<Catalog> {
    let source = open_source(root)?;
    let rel = format!("delivery/{}/catalog.json", entry.path);
    let bytes = source.read_rel(&rel)?;
    let catalog = Catalog::parse(&bytes)?;
    if catalog.serial != entry.serial {
        return Err(Error::corrupted(format!(
            "取到的是第 {} 版的目录，选版表说的是第 {} 版",
            catalog.serial, entry.serial
        )));
    }
    Ok(catalog)
}

/// 下载并接受某一版。`explicit = None` ⇒ 取"本机能消费的最新一版"。
pub fn download(
    root: &Path,
    app_version: &str,
    actor: &str,
    explicit: Option<u64>,
) -> Result<DownloadReport> {
    let index = fetch_index(root)?;
    let entry = match explicit {
        Some(serial) => {
            let entry = index
                .get(serial)
                .cloned()
                .ok_or_else(|| Error::not_found(format!("云端没有第 {serial} 版")))?;
            /* 显式指定也要过范围：范围外的版本永远不许装 */
            ensure_consumable(&entry.client_version_range, app_version)?;
            entry
        }
        None => index.pick_for(app_version).cloned().ok_or_else(|| {
            Error::out_of_range(format!(
                "没有适用于 {app_version} 的版本（云端最新第 {} 版）",
                index.latest().map(|v| v.serial).unwrap_or(0)
            ))
        })?,
    };

    let catalog = fetch_catalog(root, &entry)?;
    ensure_consumable(&catalog.client_version_range, app_version)?;

    let total = catalog.files.len();
    let total_bytes: u64 = catalog.files.iter().map(|f| f.size).sum();
    events::append(
        root,
        actor,
        "download-start",
        serde_json::json!({ "serial": entry.serial, "files": total, "bytes": total_bytes }),
    )?;

    let source = open_source(root)?;
    let store = store_dir(root);
    std::fs::create_dir_all(&store)?;
    let mut done = 0usize;
    let mut written = 0u64;
    for file in &catalog.files {
        let bytes = source.read_rel(&file.path)?;
        let got = sha256_hex(&bytes);
        if got != file.sha256 {
            events::append(
                root,
                actor,
                "fail",
                serde_json::json!({ "stage": "download", "path": file.path, "code": "VERSION_TAMPERED" }),
            )?;
            return Err(
                Error::tampered(format!("取到的 {} 与目录登记的不一致", file.path))
                    .with_detail(format!("登记 {}，实得 {got}", file.sha256)),
            );
        }
        let target = store.join(&file.sha256);
        let same = std::fs::read(&target)
            .map(|old| old == bytes)
            .unwrap_or(false);
        if !same {
            crate::publish::write_atomic(&target, &bytes)?;
        }
        written += bytes.len() as u64;
        done += 1;
        events::append(
            root,
            actor,
            "download-progress",
            serde_json::json!({
                "serial": entry.serial,
                "done": done,
                "total": total,
                "bytes": written,
            }),
        )?;
    }

    let adopted = Adopted {
        serial: entry.serial,
        catalog_revision: catalog.catalog_revision.clone(),
        revision: catalog.revision.clone(),
        adopted_at: crate::time::now_iso8601(),
        files: catalog
            .files
            .iter()
            .map(|f| AdoptedFile {
                path: f.path.clone(),
                sha256: f.sha256.clone(),
            })
            .collect(),
    };
    save_adopted(root, &adopted)?;
    events::append(
        root,
        actor,
        "download-done",
        serde_json::json!({ "serial": entry.serial, "files": total, "bytes": written }),
    )?;

    Ok(DownloadReport {
        serial: entry.serial,
        files: done,
        bytes: written,
        adopted: true,
    })
}

/// 把已接受的那一版"装好"（写进 `active/`）。范围外的版本装不了。
pub fn apply(root: &Path, app_version: &str, actor: &str) -> Result<usize> {
    let adopted =
        load_adopted(root)?.ok_or_else(|| Error::not_found("本机还没有下载过任何版本"))?;
    /* 装之前再判一次：下载之后范围可能已经被修正
    （客户端刚检查过更新、刚采用新目录，就是这条路径） */
    let index = fetch_index(root).ok();
    if let Some(entry) = index.as_ref().and_then(|i| i.get(adopted.serial)) {
        ensure_consumable(&entry.client_version_range, app_version)?;
    }

    let store = store_dir(root);
    let active = active_dir(root);
    std::fs::create_dir_all(&active)?;
    let mut n = 0;
    for file in &adopted.files {
        let src = store.join(&file.sha256);
        let bytes = std::fs::read(&src).map_err(|e| {
            Error::not_found(format!("仓库里缺 {}", src.display())).with_detail(e.to_string())
        })?;
        let target = active.join(&file.path);
        let same = std::fs::read(&target)
            .map(|old| old == bytes)
            .unwrap_or(false);
        if !same {
            crate::publish::write_atomic(&target, &bytes)?;
        }
        n += 1;
    }
    let record = serde_json::json!({
        "serial": adopted.serial,
        "catalogRevision": adopted.catalog_revision,
        "appliedAt": crate::time::now_iso8601(),
        "files": n,
    });
    crate::publish::write_atomic(
        &client_dir(root).join(ACTIVE_FILE),
        format!(
            "{}\n",
            serde_json::to_string_pretty(&record).unwrap_or_default()
        )
        .as_bytes(),
    )?;
    events::append(
        root,
        actor,
        "apply",
        serde_json::json!({ "serial": adopted.serial, "files": n }),
    )?;
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn range_guard_is_the_only_entry() {
        assert!(ensure_consumable(">=0.1.0 <0.2.0", "0.1.5").is_ok());
        let err = ensure_consumable(">=0.1.0 <0.2.0", "0.2.0").unwrap_err();
        assert_eq!(err.code, crate::error::Code::OutOfRange);
        assert!(err.detail.unwrap_or_default().contains(">=0.1.0"));
    }

    #[test]
    fn a_broken_range_is_an_error_not_a_silent_no() {
        let err = ensure_consumable("0.1.0", "0.1.0").unwrap_err();
        assert_eq!(err.code, crate::error::Code::Invalid);
    }
}
