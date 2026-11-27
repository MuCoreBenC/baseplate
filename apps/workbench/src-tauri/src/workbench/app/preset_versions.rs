//! **版本账本** —— `<交付根>/preset-versions.json`：这条发布线发过哪几版、每版是什么内容。
//!
//! ```text
//! { "schema": 1, "catalogId": "support-ease", "current": 23,
//!   "versions": [ { "serial": 23, "catalogHash": "…", "contentDigest": "…",
//!                   "clientVersionRange": ">=0.0.19 <0.1.0",
//!                   "publishedAt": "2026-11-27T10:30:00Z", "status": "published" } ] }
//! ```
//!
//! # 它取代了什么
//!
//! `publish-serial.json`（[`super::publish_book`]）只记住**最新那一号**，于是
//! "22 号对应的是哪一份内容"无处可查；换机器、隔一周再问就只剩一个数字。
//! 这本账把每一版的内容身份一起登记下来，且**只追加、不改写**。
//!
//! 旧账本保留为 legacy：仍可读（[`super::publish_book::load`]），新代码不再向它追加。
//!
//! # 三个数各答一件事
//!
//! | 数 | 答 | 不答 |
//! |---|---|---|
//! | `serial` | 这条线第几版 | 内容变没变 |
//! | `catalogHash` | 这一版的 `catalog.json` 是不是盘上这份 | 整个交付根变没变 |
//! | `contentDigest` | 整个交付根（除本账）有没有被改写 | 谁新 |
//!
//! 三者都不要求 Git commit：版本身份只看 `(catalogId, serial)` + 本账这一条。
//!
//! # 写入点只有一处
//!
//! 正式发布事务（[`super::delivery::publish_into`]）落盘时追加。生成 / 预演 / 重算目录
//! **不碰它**：内容改了还没发 = 常规中间态，账本仍是上一个已发布的号。

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::AppError;
use crate::fsx::atomic::atomic_write;

/// 账本文件名（在**交付根**里）。
pub const VERSIONS_FILE: &str = "preset-versions.json";

/// 账本格式代次。加字段不升号、改语义才升。
pub const VERSIONS_SCHEMA: u32 = 1;

/// 条目的状态。今天只有"已发布"一种；留着这一格是为了将来能记废弃而不用改结构。
pub const STATUS_PUBLISHED: &str = "published";

fn default_schema() -> u32 {
    VERSIONS_SCHEMA
}

fn default_status() -> String {
    STATUS_PUBLISHED.to_owned()
}

/// 一个已发布的版本。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionEntry {
    /// 这条线上第几版（单调、只增不减、永不复用）
    pub serial: u64,
    /// 这一版 `catalog.json` 全文的 sha256
    pub catalog_hash: String,
    /// 这一版**整个交付根**的内容摘要（除本账自身，见 [`content_digest`]）
    pub content_digest: String,
    /// 这一版面向哪些客户端（v1 单区间文本，与 `catalog.clientVersionRange` 逐字相同）
    pub client_version_range: String,
    /// 这一版的发布时刻（RFC3339 / UTC 秒级）；发布后永久不变
    pub published_at: String,
    #[serde(default = "default_status")]
    pub status: String,
}

/// 版本账本本体。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionLedger {
    #[serde(default = "default_schema")]
    pub schema: u32,
    pub catalog_id: String,
    /// 这条线最新的已发布版本号（= `versions[].serial` 的最大值）
    pub current: u64,
    #[serde(default)]
    pub versions: Vec<VersionEntry>,
}

impl VersionLedger {
    pub fn new_line(catalog_id: impl Into<String>) -> Self {
        Self {
            schema: VERSIONS_SCHEMA,
            catalog_id: catalog_id.into(),
            current: 0,
            versions: Vec::new(),
        }
    }

    /// 某一版登记过没有。
    pub fn entry(&self, serial: u64) -> Option<&VersionEntry> {
        self.versions.iter().find(|v| v.serial == serial)
    }

    /// 这条线发过的最大号（账本自己说的）。
    pub fn max_serial(&self) -> u64 {
        self.versions
            .iter()
            .map(|v| v.serial)
            .max()
            .unwrap_or(0)
            .max(self.current)
    }

    /// **下一版用几号**：`max(账本里的号, 盘上 catalog 的号) + 1`。
    ///
    /// 与旧账本同一条恢复规则：上次可能写到 catalog 就断了，那一号已经露出去了，
    /// 复用就是重号。所以只认"谁更大"。
    pub fn next_after(&self, on_disk: Option<u64>) -> u64 {
        self.max_serial().max(on_disk.unwrap_or(0)) + 1
    }

    /// 追加一条。**同一号同一内容 = 幂等（不写）；同一号不同内容 = 冲突**。
    ///
    /// 返回 `true` = 真的新增了一条。
    pub fn append(&mut self, entry: VersionEntry) -> Result<bool, AppError> {
        if let Some(old) = self.entry(entry.serial) {
            if old == &entry {
                return Ok(false);
            }
            return Err(AppError::version_conflict(format!(
                "第 {} 版已经登记过，这一份内容与它不同 —— 一号不能对应两份内容",
                entry.serial
            ))
            .with_detail(format!(
                "已登记：catalogHash {} / contentDigest {}；这一份：catalogHash {} / contentDigest {}。\
                 停止使用第 {} 版，改发第 {} 版",
                old.catalog_hash,
                old.content_digest,
                entry.catalog_hash,
                entry.content_digest,
                entry.serial,
                entry.serial + 1
            )));
        }
        self.current = self.current.max(entry.serial);
        self.versions.push(entry);
        self.versions.sort_by_key(|v| v.serial);
        Ok(true)
    }
}

/// 账本落点。
pub fn ledger_path(delivery_root: &Path) -> PathBuf {
    delivery_root.join(VERSIONS_FILE)
}

/// 读账本。缺文件 = `Ok(None)`（这条线还没用新账本发布过）；坏档 = `CORRUPTED`。
pub fn load(delivery_root: &Path) -> Result<Option<VersionLedger>, AppError> {
    let path = ledger_path(delivery_root);
    let bytes = match std::fs::read(&path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => {
            return Err(
                AppError::io("读不出版本账本").with_detail(format!("{}：{e}", path.display()))
            )
        }
    };
    let ledger: VersionLedger = serde_json::from_slice(&bytes).map_err(|e| {
        AppError::corrupted("版本账本读不出来 —— 它记着每一版是什么内容，坏掉就无从对账")
            .with_detail(format!("{}：{e}", path.display()))
    })?;
    if ledger.schema != VERSIONS_SCHEMA {
        return Err(AppError::corrupted(format!(
            "版本账本格式代次认不了：文件是 {}，程序认 {VERSIONS_SCHEMA}",
            ledger.schema
        )));
    }
    if ledger.catalog_id.trim().is_empty() {
        /* 没有身份的账本比没有账本更糟：它会让"哪条线"看起来已经定了 */
        return Err(AppError::corrupted(
            "版本账本没有发布线身份（catalogId 是空的）",
        ));
    }
    /* 同一号两条不同内容 = 账本自相矛盾：读进来就要拦住，不许挑一条 */
    for (i, a) in ledger.versions.iter().enumerate() {
        if let Some(b) = ledger.versions[i + 1..]
            .iter()
            .find(|b| b.serial == a.serial)
        {
            if a.catalog_hash != b.catalog_hash || a.content_digest != b.content_digest {
                return Err(AppError::version_conflict(format!(
                    "第 {} 版在账本里登记了两份不同内容",
                    a.serial
                ))
                .with_detail(format!(
                    "{} / {} 与 {} / {}。停止使用第 {} 版，改发第 {} 版",
                    a.catalog_hash,
                    a.content_digest,
                    b.catalog_hash,
                    b.content_digest,
                    a.serial,
                    a.serial + 1
                )));
            }
        }
    }
    Ok(Some(ledger))
}

/// 写账本（原子写，内容相同不重写）。**调用方负责顺序**：它必须在 catalog 之后、
/// `git stage` 之前落地，这样与目录进同一笔提交。
pub fn save(delivery_root: &Path, ledger: &VersionLedger) -> Result<(), AppError> {
    let mut text = serde_json::to_string_pretty(ledger)
        .map_err(|e| AppError::internal("版本账本序列化失败").with_detail(e.to_string()))?;
    text.push('\n');
    atomic_write(&ledger_path(delivery_root), text.as_bytes())
}

/// 交付根的**目录摘要**。
///
/// ```text
/// 除账本与软件发布清单外全部普通文件，按相对路径排序，
/// 逐条 sha256(rel + "\0" + sha256(bytes) + "\n")，再取整体 SHA-256
/// ```
///
/// ★ 不覆盖账本自身（避免自指）；覆盖 catalog / manifest / source / 预设 / content。
///
/// 三个例外都得说清，否则"已发布内容不可改"会变成一条永远红的规矩：
///
/// | 跳过 | 为什么 |
/// |---|---|
/// | `preset-versions.json` | 账本自己，写进去就是自指 |
/// | `release.json` / `release-preview.json` | **软件版本**的发布清单，与这批预设数据无关；发一次安装包不该让上一版预设变成"被改写" |
/// | 点开头的文件（`.DS_Store` 之类） | 系统垃圾不是交付内容 |
pub fn content_digest(delivery_root: &Path) -> Result<String, AppError> {
    let mut files: Vec<(String, PathBuf)> = Vec::new();
    walk(delivery_root, delivery_root, &mut files)?;
    files.sort_by(|a, b| a.0.cmp(&b.0));
    let mut hasher = Sha256::new();
    for (rel, path) in files {
        let bytes = std::fs::read(&path).map_err(|e| {
            AppError::io("算内容摘要时读不出交付文件").with_detail(format!("{rel}：{e}"))
        })?;
        let mut inner = Sha256::new();
        inner.update(&bytes);
        hasher.update(rel.as_bytes());
        hasher.update([0u8]);
        hasher.update(hex(&inner.finalize()).as_bytes());
        hasher.update(b"\n");
    }
    Ok(hex(&hasher.finalize()))
}

/// 递归收集普通文件（相对路径用 `/`），跳过账本自身、软件发布清单与点开头的文件。
fn walk(root: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) -> Result<(), AppError> {
    let entries = std::fs::read_dir(dir).map_err(|e| {
        AppError::io("读不出交付目录").with_detail(format!("{}：{e}", dir.display()))
    })?;
    for entry in entries {
        let entry =
            entry.map_err(|e| AppError::io("读不出交付目录里的条目").with_detail(e.to_string()))?;
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        let path = entry.path();
        let meta = entry.metadata().map_err(|e| {
            AppError::io("读不出交付文件的状态").with_detail(format!("{}：{e}", path.display()))
        })?;
        if meta.is_dir() {
            walk(root, &path, out)?;
            continue;
        }
        if !meta.is_file() {
            continue; // 符号链接 / 设备文件不进摘要
        }
        let Ok(rel) = path.strip_prefix(root) else {
            continue;
        };
        let rel = rel.to_string_lossy().replace('\\', "/");
        if rel == VERSIONS_FILE
            || rel == crate::runtime::source::RELEASE_FILE
            || rel == crate::runtime::source::RELEASE_PREVIEW_FILE
        {
            continue;
        }
        out.push((rel, path));
    }
    Ok(())
}

/// 一份交付根与账本里某一版**对不对得上**。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mismatch {
    pub serial: u64,
    pub problems: Vec<String>,
}

impl Mismatch {
    pub fn is_empty(&self) -> bool {
        self.problems.is_empty()
    }
}

/// 核对「盘上这一代」与账本登记的那一版。
///
/// - 账本里没有这个号 ⇒ 空（不是篡改：可能是 legacy 22 那种旧账本发的号）
/// - `catalogHash` / `contentDigest` / `publishedAt` / `clientVersionRange` 任一不符
///   ⇒ 那是**已发布内容被改写**，调用方按 `E_VERSION_TAMPERED` 处理。
pub fn check_against_disk(
    delivery_root: &Path,
    ledger: &VersionLedger,
    catalog_serial: Option<u64>,
) -> Result<Mismatch, AppError> {
    let Some(serial) = catalog_serial else {
        return Ok(Mismatch {
            serial: 0,
            problems: vec!["目录没有发布序号 —— 盘上这份不是发布产物".to_owned()],
        });
    };
    let Some(entry) = ledger.entry(serial) else {
        return Ok(Mismatch {
            serial,
            problems: Vec::new(),
        });
    };
    let mut problems = Vec::new();
    let catalog_path = delivery_root.join(super::delivery::NEW_CATALOG_FILE);
    let bytes = std::fs::read(&catalog_path).map_err(|e| {
        AppError::not_found("读不出 catalog.json")
            .with_detail(format!("{}：{e}", catalog_path.display()))
    })?;
    let got_hash = sha256_hex(&bytes);
    if got_hash != entry.catalog_hash {
        problems.push(format!(
            "catalog.json 的字节与第 {serial} 版登记的不同（登记 {}，现在 {got_hash}）",
            entry.catalog_hash
        ));
    }
    let got_digest = content_digest(delivery_root)?;
    if got_digest != entry.content_digest {
        problems.push(format!(
            "交付内容与第 {serial} 版登记的不同（登记 {}，现在 {got_digest}）",
            entry.content_digest
        ));
    }
    if let Ok(catalog) = crate::runtime::catalog::Catalog::parse(&bytes) {
        if catalog.published_at.as_deref() != Some(entry.published_at.as_str()) {
            problems.push(format!(
                "目录的发布时间与第 {serial} 版登记的不同（登记 {}，现在 {}）",
                entry.published_at,
                catalog.published_at.as_deref().unwrap_or("缺失")
            ));
        }
        if catalog.client_version_range.as_deref() != Some(entry.client_version_range.as_str()) {
            problems.push(format!(
                "目录的适用范围与第 {serial} 版登记的不同（登记 {}，现在 {}）",
                entry.client_version_range,
                catalog.client_version_range.as_deref().unwrap_or("缺失")
            ));
        }
    }
    Ok(Mismatch { serial, problems })
}

/// catalog.json 全文的 sha256（小写 hex）。与旧账本 `publish_book::sha256_hex` 同一口径。
pub fn sha256_hex(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// **下一版该用几号**的只读推导 —— 发布闸与发布事务共用这一处。
///
/// 旧账本（`publish-serial.json`）只在**没有**版本账本时兜底：
/// 从 23 起新代码只写版本账本，旧账本停在 22，再拿它算就会得出"下一号 23"这种
/// 已经被用掉的答案。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NextVersion {
    /// 这条发布线（版本账本 / 旧账本 / 都没有时的默认线）
    pub catalog_id: String,
    /// 下一版该用的号 = `max(账本, 盘上 catalog) + 1`
    pub serial: u64,
    /// 版本账本存在吗（`false` = 第一次用新账本发布，会新建一本）
    pub ledger_exists: bool,
    /// 盘上这份目录已经登记过的最大号（`None` = 还没发过 / 读不出号）
    pub published_serial: Option<u64>,
    /// 盘上目录的号（`None` = 这份目录没有身份）
    pub disk_serial: Option<u64>,
    /// 盘上这一代**就是**已发布那一代（同号 + 同 `catalogHash`）⇒ 发与不发没有区别
    pub already_published: bool,
}

/// 推导下一版。**只读**（不写盘、不分配）。
///
/// 坏账本 / 一号两内容会如实返回错误 —— 那种情况下不给出任何号，
/// 免得"读不出来就当成 1"把已经发出去的号又用一遍。
pub fn plan_next(delivery_root: &Path) -> Result<NextVersion, AppError> {
    let catalog_bytes = std::fs::read(delivery_root.join(super::delivery::NEW_CATALOG_FILE)).ok();
    let catalog = catalog_bytes
        .as_deref()
        .and_then(|b| crate::runtime::catalog::Catalog::parse(b).ok());
    let disk_serial = catalog.as_ref().and_then(|c| c.publish_serial);

    if let Some(ledger) = load(delivery_root)? {
        let published_serial = ledger.versions.iter().map(|v| v.serial).max();
        let already_published = match (
            &catalog_bytes,
            disk_serial,
            disk_serial.and_then(|s| ledger.entry(s)),
        ) {
            (Some(bytes), Some(_), Some(entry)) => entry.catalog_hash == sha256_hex(bytes),
            _ => false,
        };
        return Ok(NextVersion {
            catalog_id: ledger.catalog_id.clone(),
            serial: ledger.next_after(disk_serial),
            ledger_exists: true,
            published_serial: published_serial.map(|s| s.max(ledger.current)),
            disk_serial,
            already_published,
        });
    }

    /* 还没有版本账本：退回旧账本（22 号那一代就是它记的） */
    match super::publish_book::load(delivery_root)? {
        Some(book) => Ok(NextVersion {
            catalog_id: book.catalog_id.clone(),
            serial: book.next_after(disk_serial),
            ledger_exists: false,
            published_serial: Some(book.serial),
            disk_serial,
            already_published: catalog_bytes
                .as_deref()
                .is_some_and(|b| book.matches_catalog(b)),
        }),
        None => Ok(NextVersion {
            catalog_id: super::publish_book::DEFAULT_LINE.to_owned(),
            serial: 1,
            ledger_exists: false,
            published_serial: None,
            disk_serial,
            already_published: false,
        }),
    }
}

/// 一条新条目（发布事务在落盘之后按盘上真字节算）。
pub fn entry_from_disk(
    delivery_root: &Path,
    serial: u64,
    client_version_range: &str,
    published_at: &str,
) -> Result<VersionEntry, AppError> {
    let catalog_path = delivery_root.join(super::delivery::NEW_CATALOG_FILE);
    let bytes = std::fs::read(&catalog_path).map_err(|e| {
        AppError::not_found("版本账本要登记 catalog，但读不出它")
            .with_detail(format!("{}：{e}", catalog_path.display()))
    })?;
    Ok(VersionEntry {
        serial,
        catalog_hash: sha256_hex(&bytes),
        content_digest: content_digest(delivery_root)?,
        client_version_range: client_version_range.to_owned(),
        published_at: published_at.to_owned(),
        status: STATUS_PUBLISHED.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp() -> tempfile::TempDir {
        tempfile::tempdir().expect("临时目录")
    }

    fn entry(serial: u64, hash: &str, digest: &str) -> VersionEntry {
        VersionEntry {
            serial,
            catalog_hash: hash.to_owned(),
            content_digest: digest.to_owned(),
            client_version_range: crate::runtime::version_range::V1_RANGE.to_owned(),
            published_at: "2026-11-27T10:30:00Z".to_owned(),
            status: STATUS_PUBLISHED.to_owned(),
        }
    }

    /// 下一号取「账本」与「盘上目录」的最大值 +1：写到 catalog 就断了的那一号也不复用。
    #[test]
    fn the_next_serial_never_reuses_a_number_that_reached_the_catalog() {
        let mut ledger = VersionLedger::new_line("support-ease");
        ledger.append(entry(22, "a", "x")).unwrap();
        assert_eq!(ledger.next_after(None), 23);
        assert_eq!(ledger.next_after(Some(22)), 23);
        assert_eq!(ledger.next_after(Some(23)), 24, "盘上已经 23 ⇒ 24");
        assert_eq!(ledger.next_after(Some(10)), 23, "盘上更旧 ⇒ 以账本为准");
    }

    /// 同一号同一内容是幂等（重复同步 / 重跑发布不新增条目）。
    #[test]
    fn appending_the_same_version_twice_changes_nothing() {
        let mut ledger = VersionLedger::new_line("support-ease");
        let e = entry(23, "a", "x");
        assert!(ledger.append(e.clone()).unwrap());
        assert!(!ledger.append(e).unwrap(), "同一份内容不该第二次入库");
        assert_eq!(ledger.versions.len(), 1);
        assert_eq!(ledger.current, 23);
    }

    /// 同一号两份不同内容 = `E_VERSION_CONFLICT`：一号不能对应两份内容。
    #[test]
    fn one_serial_with_two_contents_is_a_conflict() {
        let mut ledger = VersionLedger::new_line("support-ease");
        ledger.append(entry(23, "a", "x")).unwrap();
        let err = ledger.append(entry(23, "b", "y")).unwrap_err();
        assert_eq!(err.code, crate::error::ErrorCode::VersionConflict);
        assert_eq!(err.message_code.as_deref(), Some("E_VERSION_CONFLICT"));
    }

    /// 坏档 / 没身份 / 一号两内容 —— 读的时候就要拦，不许静默挑一条。
    #[test]
    fn a_broken_or_contradictory_ledger_is_never_silently_accepted() {
        let dir = tmp();
        assert!(load(dir.path()).unwrap().is_none(), "没发过就是没账本");

        atomic_write(&ledger_path(dir.path()), b"{ not json").unwrap();
        assert_eq!(
            load(dir.path()).unwrap_err().code,
            crate::error::ErrorCode::Corrupted
        );

        atomic_write(
            &ledger_path(dir.path()),
            br#"{ "schema": 1, "catalogId": " ", "current": 1, "versions": [] }"#,
        )
        .unwrap();
        assert_eq!(
            load(dir.path()).unwrap_err().code,
            crate::error::ErrorCode::Corrupted
        );

        let mut dup = VersionLedger::new_line("support-ease");
        dup.versions.push(entry(23, "a", "x"));
        dup.versions.push(entry(23, "b", "y"));
        dup.current = 23;
        save(dir.path(), &dup).unwrap();
        assert_eq!(
            load(dir.path()).unwrap_err().code,
            crate::error::ErrorCode::VersionConflict
        );
    }

    /// **内容摘要只覆盖交付内容**：同一份内容算两次一样；改一个字节就变；
    /// 账本自身不在摘要里（否则每发一版摘要都会自指变化）。
    #[test]
    fn the_content_digest_covers_everything_but_the_ledger_itself() {
        let dir = tmp();
        std::fs::create_dir_all(dir.path().join("content")).unwrap();
        atomic_write(&dir.path().join("catalog.json"), b"{}\n").unwrap();
        atomic_write(&dir.path().join("content/a.json"), b"[]\n").unwrap();

        let a = content_digest(dir.path()).unwrap();
        assert_eq!(a, content_digest(dir.path()).unwrap(), "同样内容算两次一样");

        atomic_write(&ledger_path(dir.path()), b"{}\n").unwrap();
        assert_eq!(
            a,
            content_digest(dir.path()).unwrap(),
            "账本自身不进摘要（避免自指）"
        );

        atomic_write(&dir.path().join("content/a.json"), b"[ ]\n").unwrap();
        assert_ne!(a, content_digest(dir.path()).unwrap(), "改一个字节就变");
    }

    /// **盘上这一代与账本那一版对不上 = 已发布内容被改写**（调用方按 tampered 处理）。
    #[test]
    fn rewriting_a_published_delivery_is_reported_as_a_mismatch() {
        let dir = tmp();
        let catalog = br#"{ "catalogSchema": 1, "revision": "abc", "publishedAt": "2026-11-27T10:30:00Z", "clientVersionRange": ">=0.0.19 <0.1.0", "files": [] }"#;
        atomic_write(&dir.path().join("catalog.json"), catalog).unwrap();

        let digest = content_digest(dir.path()).unwrap();
        let mut ledger = VersionLedger::new_line("support-ease");
        ledger
            .append(entry(23, &sha256_hex(catalog), &digest))
            .unwrap();
        assert!(check_against_disk(dir.path(), &ledger, Some(23))
            .unwrap()
            .is_empty());

        atomic_write(&dir.path().join("catalog.json"), br#"{ "catalogSchema": 1, "revision": "xyz", "publishedAt": "2026-11-27T10:30:00Z", "files": [] }"#).unwrap();
        let mismatch = check_against_disk(dir.path(), &ledger, Some(23)).unwrap();
        assert!(!mismatch.is_empty(), "字节变了就得报出来");
        assert!(
            mismatch.problems.iter().any(|p| p.contains("catalog.json")),
            "要点名是哪一份：{:?}",
            mismatch.problems
        );
    }
}
