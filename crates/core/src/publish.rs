//! 发布事务：把「源里的预设」变成「某一版的快照 + 选版表 + 账本 + 指针」。
//!
//! # 两个事务
//!
//! | 事务 | 动什么 | 不动什么 |
//! |---|---|---|
//! | 新版本（内容变了） | 新快照、选版表、账本、latest 指针、发布时间 | 旧版本的任何字节 |
//! | 改范围（内容没变） | 该版目录的 `clientVersionRange` / `catalogRevision`、选版表、审计 | 序号、内容摘要、发布时间 |
//!
//! 第二个事务是这套设计的关键：**范围是"谁能用它"，不是"它是什么"**。
//! 改范围涨号会逼出一份内容完全相同的下一版，那正是要避免的事。
//!
//! # 顺序与回滚
//!
//! ```text
//! 1. 源 → 暂存目录（只算，不落交付树）
//! 2. 算内容摘要；与账本比对决定"新版本 / 只改范围 / 什么都不用做"
//! 3. 写盘（每一步都先记下旧字节）
//! 4. 任何一步失败 ⇒ 按记下的旧字节整体还原，序号不消耗
//! ```
//!
//! 第 2 步先算后写，是为了让"重复发布相同内容"真的零写入。

use std::path::{Path, PathBuf};

use crate::catalog::{
    CATALOG_SCHEMA, Catalog, CatalogAsset, CatalogFile, MANIFEST_FILE, Machine, MachineVersion,
    SOURCE_FILE,
};
use crate::digest::{content_digest, sha256_hex};
use crate::error::{Error, Result};
use crate::events;
use crate::ledger::{self, Ledger, LedgerEntry};
use crate::range::VersionRange;
use crate::snapshot::{self, VersionIndex, VersionRef};

pub const CATALOG_REL: &str = "catalog.json";
pub const AUDIT_FILE: &str = "range-audit.json";
pub const LATEST_CATALOG: &str = "catalog.json";

/// 一份 A 类资产：(相对路径, 字节, sha256, 字节数)。
pub type AssetBlob = (String, Vec<u8>, String, u64);

#[derive(Debug, Clone)]
pub struct PublishSpec {
    pub root: PathBuf,
    pub channel: String,
    /// 人工指定的范围；`None` = 由 `min_client` 推导
    pub range: Option<String>,
    pub recommended: bool,
    pub structure_signature: String,
    pub min_client: String,
    pub now: String,
    /// 谁发起的（`cli` / `gui`），进事件
    pub actor: String,
}

#[derive(Debug, Clone)]
pub struct PublishOutcome {
    pub serial: u64,
    pub content_digest: String,
    pub revision: String,
    pub catalog_revision: String,
    pub client_version_range: String,
    pub published_at: String,
    /// `false` = 内容与范围都没变，这一次什么都没写
    pub changed: bool,
    /// `true` = 只是把范围改了（同号）
    pub range_only: bool,
}

#[derive(Debug, Clone)]
pub struct RangeSpec {
    pub root: PathBuf,
    pub channel: String,
    pub range: String,
    pub reason: String,
    pub now: String,
    pub actor: String,
}

/// 渠道里的路径。
pub fn channel_dir(root: &Path, channel: &str) -> PathBuf {
    root.join("data").join("channels").join(channel)
}

pub fn delivery_dir(root: &Path, channel: &str) -> PathBuf {
    channel_dir(root, channel).join("delivery")
}

pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| Error::io(format!("没有父目录：{}", path.display())))?;
    std::fs::create_dir_all(parent)?;
    let tmp = parent.join(format!(
        ".{}.tmp",
        path.file_name().and_then(|s| s.to_str()).unwrap_or("file")
    ));
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        Error::io(format!("写不进 {}", path.display())).with_detail(e.to_string())
    })
}

/// 写盘事务：记录每个目标文件的旧字节与新建目录，失败整体还原。
pub(crate) struct Tx {
    backup: Vec<(PathBuf, Option<Vec<u8>>)>,
    created_dirs: Vec<PathBuf>,
}

impl Tx {
    fn new() -> Self {
        Self {
            backup: Vec::new(),
            created_dirs: Vec::new(),
        }
    }

    fn track(&mut self, path: &Path) {
        if self.backup.iter().any(|(p, _)| p == path) {
            return;
        }
        self.backup
            .push((path.to_path_buf(), std::fs::read(path).ok()));
    }

    fn mkdir_all(&mut self, dir: &Path) -> Result<()> {
        if !dir.exists() {
            self.created_dirs.push(dir.to_path_buf());
            std::fs::create_dir_all(dir)?;
        }
        Ok(())
    }

    fn write(&mut self, path: &Path, bytes: &[u8]) -> Result<()> {
        self.track(path);
        write_atomic(path, bytes)
    }

    fn rollback(self) {
        for (path, old) in self.backup.iter().rev() {
            match old {
                Some(bytes) => {
                    let _ = write_atomic(path, bytes);
                }
                None => {
                    let _ = std::fs::remove_file(path);
                }
            }
        }
        for dir in self.created_dirs.iter().rev() {
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    fn finish(self) {}
}

/// 暂存区（生成态）：源渲染出来的产物住这里，固定之前可以反复重生成。
pub const STAGING_DIR: &str = ".staging/generated";

pub fn staging_dir(root: &Path, channel: &str) -> PathBuf {
    delivery_dir(root, channel).join(STAGING_DIR)
}

/// **固定**：把暂存区里已经生成好的产物定成某一版。
///
/// 与 [`publish`] 的区别只有一个：产物从暂存区读，不再从 `presets/library/` 现装配。
/// 版本判据、回滚、账本、事件全部走同一条路（[`commit`]）。
pub fn finalize_staging(spec: &PublishSpec) -> Result<PublishOutcome> {
    let channel = normalize_channel(&spec.channel)?;
    let dir = staging_dir(&spec.root, &channel);
    if !dir.is_dir() {
        return Err(Error::not_found("暂存区还没建 —— 先生成一次再固定"));
    }
    let staged = walk_files(&dir)?;
    if staged.is_empty() {
        return Err(Error::not_found("暂存区里没有产物 —— 先生成一次再固定"));
    }
    commit(spec, &channel, staged)
}

/// 发布 = 从 `presets/library/` 现装配 + 固定（命令行与端到端演练走这一条）。
pub fn publish(spec: &PublishSpec) -> Result<PublishOutcome> {
    let channel = normalize_channel(&spec.channel)?;
    let staging = stage_presets(&spec.root)?;
    let staged = walk_files(&staging)?;
    let _ = std::fs::remove_dir_all(&staging);
    commit(spec, &channel, staged)
}

/// 两个入口共用的事务本体：算摘要 → 决定涨不涨号 → 写盘（失败整体还原）。
fn commit(
    spec: &PublishSpec,
    channel: &str,
    staged: Vec<(String, Vec<u8>)>,
) -> Result<PublishOutcome> {
    let channel = channel.to_owned();
    let root = &spec.root;
    let delivery = delivery_dir(root, &channel);

    let mut ledger = ledger::load(&delivery)?.unwrap_or_else(|| Ledger::new(&channel));
    let mut index = snapshot::load_index(&delivery)?.unwrap_or_else(|| VersionIndex::new(&channel));

    /* ① 内容摘要：只认产物本身，不认它在哪个号下 */
    let content_digest = crate::digest::digest_of_files(&staged);

    /* ② 与账本比对：内容同就沿用号 */
    let latest = ledger.latest().cloned();
    let range_text = match &spec.range {
        Some(text) => VersionRange::parse(text)?.to_string(),
        None => VersionRange::derive_from_min(&spec.min_client)?.to_string(),
    };
    let serial = match &latest {
        Some(entry) if entry.content_digest == content_digest => entry.serial,
        _ => ledger.next_serial(),
    };
    let is_new_version = latest
        .as_ref()
        .map(|e| e.content_digest != content_digest)
        .unwrap_or(true);

    let previous = index.get(serial).cloned();
    let same_range = previous
        .as_ref()
        .map(|p| p.client_version_range == range_text)
        .unwrap_or(false);
    if !is_new_version
        && same_range
        && previous.as_ref().map(|p| p.recommended) == Some(spec.recommended)
    {
        let prev = previous.expect("同内容必然有上一版");
        events::append(
            root,
            &spec.actor,
            "publish",
            serde_json::json!({ "serial": serial, "changed": false }),
        )?;
        return Ok(PublishOutcome {
            serial,
            content_digest,
            revision: prev.revision,
            catalog_revision: prev.catalog_revision,
            client_version_range: prev.client_version_range,
            published_at: prev.published_at,
            changed: false,
            range_only: false,
        });
    }

    /* ③ 组装这一版目录 */
    let snapshot_rel = snapshot::snapshot_rel(serial);
    let mut catalog = Catalog {
        schema: CATALOG_SCHEMA,
        channel: channel.clone(),
        serial,
        revision: String::new(),
        catalog_revision: String::new(),
        client_version_range: range_text.clone(),
        structure_signature: spec.structure_signature.clone(),
        min_client_version: String::new(),
        recommended: spec.recommended,
        generated_at: if is_new_version {
            Some(spec.now.clone())
        } else {
            previous.as_ref().and_then(|p| p.generated_at.clone())
        },
        published_at: Some(if is_new_version {
            spec.now.clone()
        } else {
            previous
                .as_ref()
                .map(|p| p.published_at.clone())
                .unwrap_or_else(|| spec.now.clone())
        }),
        machines: sample_machines(),
        assets: vec![],
        files: vec![],
    };

    /* A 类：资产原地住在渠道根的 assets/ 下（各版共享，不随号复制） */
    let assets = collect_assets(root)?;
    for (rel, _, sha, size) in &assets {
        catalog.assets.push(CatalogAsset {
            id: asset_id(rel),
            kind: asset_kind(rel),
            path: format!("assets/{rel}"),
        });
        catalog.files.push(CatalogFile {
            path: format!("assets/{rel}"),
            sha256: sha.clone(),
            size: *size,
            machine_id: None,
            version_id: None,
        });
    }

    /* B 类：这一版的预设文件 */
    for (logical, bytes) in &staged {
        let remote = format!("delivery/{snapshot_rel}/{logical}");
        catalog.files.push(CatalogFile {
            path: remote,
            sha256: sha256_hex(bytes),
            size: bytes.len() as u64,
            machine_id: machine_of(logical),
            version_id: version_of(logical),
        });
    }
    catalog.files.sort_by(|a, b| a.path.cmp(&b.path));

    let catalog = catalog.finalize()?;
    let published_at = catalog
        .published_at
        .clone()
        .unwrap_or_else(|| spec.now.clone());
    let catalog_text = catalog.to_pretty_json()?;

    /* ④ 写盘（全在 Tx 里） */
    let mut tx = Tx::new();
    let outcome = write_version(
        &mut tx,
        &channel,
        &delivery,
        &snapshot_rel,
        &staged,
        &assets,
        &catalog_text,
        &mut index,
        &mut ledger,
        &content_digest,
        published_at.clone(),
        is_new_version,
        previous.is_some(),
        spec,
        &range_text,
    );
    match outcome {
        Ok(out) => {
            tx.finish();
            events::append(
                root,
                &spec.actor,
                if out.range_only {
                    "publish-range"
                } else {
                    "publish"
                },
                serde_json::json!({
                    "serial": out.serial,
                    "changed": out.changed,
                    "range": out.client_version_range,
                }),
            )?;
            Ok(out)
        }
        Err(e) => {
            tx.rollback();
            Err(e)
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn write_version(
    tx: &mut Tx,
    channel: &str,
    delivery: &Path,
    snapshot_rel: &str,
    staged: &[(String, Vec<u8>)],
    assets: &[AssetBlob],
    catalog_text: &str,
    index: &mut VersionIndex,
    ledger: &mut Ledger,
    content_digest: &str,
    published_at: String,
    is_new_version: bool,
    existed: bool,
    spec: &PublishSpec,
    range_text: &str,
) -> Result<PublishOutcome> {
    let catalog = Catalog::parse(catalog_text.as_bytes())?;
    let snapshot_dir = delivery.join(snapshot_rel);

    /* A 类资产同步到渠道根（各版共享）；内容没变就不写 */
    let channel_root = delivery
        .parent()
        .ok_or_else(|| Error::io("交付根没有父目录（渠道根）"))?;
    for (rel, bytes, _, _) in assets {
        let target = channel_root.join("assets").join(rel);
        let same = std::fs::read(&target)
            .map(|old| old == *bytes)
            .unwrap_or(false);
        if !same {
            if let Some(parent) = target.parent() {
                tx.mkdir_all(parent)?;
            }
            tx.write(&target, bytes)?;
        }
    }

    /* 新版本才复制内容；只改范围时快照里的文件一个字节都不动 */
    if is_new_version {
        tx.mkdir_all(&snapshot_dir)?;
        for (logical, bytes) in staged {
            tx.write(&snapshot_dir.join(logical), bytes)?;
        }
    }
    tx.write(&snapshot_dir.join(CATALOG_REL), catalog_text.as_bytes())?;

    /* 渠道根指针：老客户端照旧读这里 */
    tx.write(&delivery.join(LATEST_CATALOG), catalog_text.as_bytes())?;
    let source = serde_json::json!({
        "schema": 1,
        "channel": channel,
        "catalog": "catalog.json",
        "versions": "versions/index.json",
        "filesRoot": "../..",
    });
    tx.write(
        &delivery.join(SOURCE_FILE),
        format!(
            "{}\n",
            serde_json::to_string_pretty(&source).unwrap_or_default()
        )
        .as_bytes(),
    )?;
    let manifest = serde_json::json!({
        "schema": 1,
        "channel": channel,
        "serial": catalog.serial,
        "publishedAt": published_at,
        "files": catalog.files,
    });
    tx.write(
        &delivery.join(MANIFEST_FILE),
        format!(
            "{}\n",
            serde_json::to_string_pretty(&manifest).unwrap_or_default()
        )
        .as_bytes(),
    )?;

    /* 改范围要记下旧值 —— upsert 之后就只剩新的了 */
    let previous_range = index
        .get(catalog.serial)
        .map(|v| v.client_version_range.clone())
        .unwrap_or_default();
    index.upsert(VersionRef {
        serial: catalog.serial,
        client_version_range: range_text.to_owned(),
        catalog_revision: catalog.catalog_revision.clone(),
        revision: catalog.revision.clone(),
        generated_at: catalog.generated_at.clone(),
        published_at: published_at.clone(),
        recommended: catalog.recommended,
        path: snapshot_rel.to_owned(),
    });
    snapshot::save_index(delivery, index)?;

    if is_new_version {
        ledger.append(LedgerEntry {
            serial: catalog.serial,
            content_digest: content_digest.to_owned(),
            published_at: published_at.clone(),
        })?;
        ledger::save(delivery, ledger)?;
    }

    if !is_new_version && existed {
        append_audit(
            delivery,
            &serde_json::json!({
                "at": spec.now,
                "serial": catalog.serial,
                "from": previous_range,
                "to": range_text,
                "reason": "发布时修正适用范围（内容未变，序号不变）",
                "by": spec.actor,
            }),
        )?;
    }

    Ok(PublishOutcome {
        serial: catalog.serial,
        content_digest: content_digest.to_owned(),
        revision: catalog.revision.clone(),
        catalog_revision: catalog.catalog_revision.clone(),
        client_version_range: range_text.to_owned(),
        published_at,
        changed: true,
        range_only: !is_new_version,
    })
}

/// 只改范围：序号、内容摘要、发布时间一字节不动。
pub fn set_range(spec: &RangeSpec) -> Result<PublishOutcome> {
    let channel = normalize_channel(&spec.channel)?;
    let delivery = delivery_dir(&spec.root, &channel);
    let new_range = VersionRange::parse(&spec.range)?.to_string();

    let mut index = snapshot::load_index(&delivery)?
        .ok_or_else(|| Error::not_found("这条渠道还没发布过，没有可改范围的版本"))?;
    let latest = index
        .latest()
        .cloned()
        .ok_or_else(|| Error::not_found("选版表是空的 —— 先发布一版"))?;

    let old_range = latest.client_version_range.clone();
    if old_range == new_range {
        return Ok(PublishOutcome {
            serial: latest.serial,
            content_digest: String::new(),
            revision: latest.revision,
            catalog_revision: latest.catalog_revision,
            client_version_range: new_range,
            published_at: latest.published_at,
            changed: false,
            range_only: true,
        });
    }

    let snapshot_dir = delivery.join(&latest.path);
    let mut catalog = crate::catalog::read_catalog(&snapshot_dir.join(CATALOG_REL))?;
    /* 只动这一格，然后重算目录信息指纹 */
    catalog.client_version_range = new_range.clone();
    let catalog = catalog.finalize()?;
    let catalog_text = catalog.to_pretty_json()?;

    /* 校验：内容摘要必须与账本一致（改范围不能成为篡改的遮羞布） */
    if let Some(ledger) = ledger::load(&delivery)? {
        let digest = content_digest(&snapshot_dir)?;
        ledger.check_digest(catalog.serial, &digest)?;
    }

    let mut tx = Tx::new();
    let result = (|| -> Result<()> {
        tx.write(&snapshot_dir.join(CATALOG_REL), catalog_text.as_bytes())?;
        tx.write(&delivery.join(LATEST_CATALOG), catalog_text.as_bytes())?;
        index.upsert(VersionRef {
            serial: catalog.serial,
            client_version_range: new_range.clone(),
            catalog_revision: catalog.catalog_revision.clone(),
            revision: catalog.revision.clone(),
            generated_at: catalog.generated_at.clone(),
            published_at: catalog
                .published_at
                .clone()
                .unwrap_or(latest.published_at.clone()),
            recommended: catalog.recommended,
            path: latest.path.clone(),
        });
        snapshot::save_index(&delivery, &index)?;
        append_audit(
            &delivery,
            &serde_json::json!({
                "at": spec.now,
                "serial": catalog.serial,
                "from": old_range,
                "to": new_range,
                "reason": spec.reason,
                "by": spec.actor,
            }),
        )
    })();

    match result {
        Ok(()) => {
            tx.finish();
            events::append(
                &spec.root,
                &spec.actor,
                "range-set",
                serde_json::json!({
                    "serial": catalog.serial,
                    "from": old_range,
                    "to": new_range,
                    "reason": spec.reason,
                }),
            )?;
            Ok(PublishOutcome {
                serial: catalog.serial,
                content_digest: String::new(),
                revision: catalog.revision.clone(),
                catalog_revision: catalog.catalog_revision.clone(),
                client_version_range: new_range,
                published_at: catalog.published_at.clone().unwrap_or_default(),
                changed: true,
                range_only: true,
            })
        }
        Err(e) => {
            tx.rollback();
            Err(e)
        }
    }
}

fn append_audit(delivery: &Path, record: &serde_json::Value) -> Result<()> {
    let path = delivery.join(AUDIT_FILE);
    let mut items: Vec<serde_json::Value> = match std::fs::read(&path) {
        Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_default(),
        Err(_) => Vec::new(),
    };
    items.push(record.clone());
    let text = serde_json::to_string_pretty(&items)
        .map_err(|e| Error::io("审计记录序列化失败").with_detail(e.to_string()))?;
    write_atomic(&path, format!("{text}\n").as_bytes())
}

/// 校验整条渠道：快照与账本、选版表是否自洽。
///
/// 返回问题清单（空 = 通过）。这是 `bp verify` 的本体，也是改范围 / 同步前的闸。
pub fn verify(root: &Path, channel: &str) -> Result<Vec<String>> {
    let channel = normalize_channel(channel)?;
    let delivery = delivery_dir(root, &channel);
    let mut problems = Vec::new();

    let Some(index) = snapshot::load_index(&delivery)? else {
        return Ok(vec!["这条渠道还没有选版表 —— 还没发布过".to_owned()]);
    };
    let ledger = ledger::load(&delivery)?;
    let latest = crate::catalog::read_catalog(&delivery.join(LATEST_CATALOG))?;
    let Some(latest_ref) = index.latest() else {
        return Ok(vec!["选版表是空的".to_owned()]);
    };
    if latest_ref.serial != latest.serial {
        problems.push(format!(
            "渠道根指针是第 {} 版，选版表最新是第 {} 版",
            latest.serial, latest_ref.serial
        ));
    }

    for entry in &index.versions {
        let dir = delivery.join(&entry.path);
        let catalog = match crate::catalog::read_catalog(&dir.join(CATALOG_REL)) {
            Ok(c) => c,
            Err(e) => {
                problems.push(format!("第 {} 版：{}", entry.serial, e.message));
                continue;
            }
        };
        if catalog.serial != entry.serial {
            problems.push(format!(
                "第 {} 版的目录里写的是第 {} 版",
                entry.serial, catalog.serial
            ));
        }
        if catalog.catalog_revision != entry.catalog_revision {
            problems.push(format!(
                "第 {} 版的目录信息指纹与选版表对不上",
                entry.serial
            ));
        }
        if let Some(ledger) = &ledger {
            let digest = content_digest(&dir)?;
            if let Err(e) = ledger.check_digest(entry.serial, &digest) {
                problems.push(format!("第 {} 版：{}", entry.serial, e.message));
            }
        }
    }
    Ok(problems)
}

/* ---------- 源与资产 ---------- */

fn stage_presets(root: &Path) -> Result<PathBuf> {
    let src = root.join("presets").join("library");
    if !src.is_dir() {
        return Err(Error::not_found(format!(
            "没有预设源目录：{}（先在 presets/library 放几份 .toml）",
            src.display()
        )));
    }
    let staging = root.join("data").join(".staging").join(format!(
        "publish-{}-{}",
        std::process::id(),
        crate::time::now_unix()
    ));
    let files = walk_files(&src)?;
    if files.is_empty() {
        return Err(Error::not_found("presets/library 里一份预设都没有"));
    }
    for (rel, bytes) in files {
        write_atomic(&staging.join("presets").join(rel), &bytes)?;
    }
    Ok(staging)
}

fn collect_assets(root: &Path) -> Result<Vec<AssetBlob>> {
    let src = root.join("public").join("assets");
    if !src.is_dir() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for (rel, bytes) in walk_files(&src)? {
        let sha = sha256_hex(&bytes);
        let size = bytes.len() as u64;
        out.push((rel, bytes, sha, size));
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(out)
}

/// 把 public/assets 同步进渠道根的 assets/（各版共享）。
pub fn sync_assets(root: &Path, channel: &str) -> Result<usize> {
    let channel = normalize_channel(channel)?;
    let src = root.join("public").join("assets");
    if !src.is_dir() {
        return Ok(0);
    }
    let dst = channel_dir(root, &channel).join("assets");
    let mut n = 0;
    for (rel, bytes) in walk_files(&src)? {
        let target = dst.join(&rel);
        let same = std::fs::read(&target)
            .map(|old| old == bytes)
            .unwrap_or(false);
        if !same {
            write_atomic(&target, &bytes)?;
        }
        n += 1;
    }
    Ok(n)
}

fn normalize_channel(channel: &str) -> Result<String> {
    let c = channel.trim();
    if c.is_empty() {
        return Err(Error::invalid("渠道名是空的"));
    }
    if c.contains("..") || c.contains('/') || c.contains('\\') {
        return Err(Error::invalid(format!("渠道名不合法：`{c}`")));
    }
    Ok(c.to_owned())
}

fn walk_files(dir: &Path) -> Result<Vec<(String, Vec<u8>)>> {
    let mut out = Vec::new();
    walk_into(dir, dir, &mut out)?;
    out.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(out)
}

fn walk_into(root: &Path, dir: &Path, out: &mut Vec<(String, Vec<u8>)>) -> Result<()> {
    let entries = std::fs::read_dir(dir).map_err(|e| {
        Error::io(format!("读不出目录 {}", dir.display())).with_detail(e.to_string())
    })?;
    for entry in entries {
        let path = entry.map_err(|e| Error::io(e.to_string()))?.path();
        if path.is_dir() {
            walk_into(root, &path, out)?;
            continue;
        }
        let rel = path
            .strip_prefix(root)
            .map_err(|_| Error::io("相对路径算不出来"))?
            .to_string_lossy()
            .replace('\\', "/");
        let bytes = std::fs::read(&path)?;
        out.push((rel, bytes));
    }
    Ok(())
}

fn asset_id(rel: &str) -> String {
    rel.rsplit('/')
        .next()
        .unwrap_or(rel)
        .split('.')
        .next()
        .unwrap_or(rel)
        .to_owned()
}

fn asset_kind(rel: &str) -> String {
    if rel.starts_with("icons/") {
        "icon".to_owned()
    } else if rel.starts_with("models/") {
        "model".to_owned()
    } else {
        "guide".to_owned()
    }
}

/// 文件名约定：`<machine>-<version>.toml`（如 `a1-standard.toml`）。
fn machine_of(rel: &str) -> Option<String> {
    rel.rsplit('/')
        .next()
        .and_then(|name| name.strip_suffix(".toml"))
        .and_then(|stem| stem.split_once('-'))
        .map(|(machine, _)| machine.to_owned())
}

fn version_of(rel: &str) -> Option<String> {
    rel.rsplit('/')
        .next()
        .and_then(|name| name.strip_suffix(".toml"))
        .and_then(|stem| stem.split_once('-'))
        .map(|(_, version)| version.to_owned())
}

fn sample_machines() -> Vec<Machine> {
    vec![
        Machine {
            id: "a1".into(),
            name: "A1".into(),
            brand: "Bambu Lab".into(),
            versions: vec![MachineVersion {
                id: "standard".into(),
                name: "标准".into(),
            }],
        },
        Machine {
            id: "p1s".into(),
            name: "P1S".into(),
            brand: "Bambu Lab".into(),
            versions: vec![MachineVersion {
                id: "standard".into(),
                name: "标准".into(),
            }],
        },
    ]
}

#[cfg(test)]
mod finalize_tests {
    use super::*;

    fn spec(root: &Path) -> PublishSpec {
        PublishSpec {
            root: root.to_path_buf(),
            channel: "base".to_owned(),
            range: Some(">=0.1.0 <0.2.0".to_owned()),
            recommended: false,
            structure_signature: "t-1".to_owned(),
            min_client: "0.1.0".to_owned(),
            now: "2026-11-27T10:00:00Z".to_owned(),
            actor: "test".to_owned(),
        }
    }

    #[test]
    fn finalize_turns_the_staging_dir_into_a_version() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let staging = staging_dir(root, "base").join("presets");
        std::fs::create_dir_all(&staging).unwrap();
        std::fs::write(
            staging.join("a1-standard.toml"),
            "[print]\nlayer_height = 0.2\n",
        )
        .unwrap();
        std::fs::write(
            staging.join("p1s-standard.toml"),
            "[print]\nlayer_height = 0.25\n",
        )
        .unwrap();

        let out = finalize_staging(&spec(root)).expect("固定");
        assert_eq!(out.serial, 1);
        assert!(out.changed);
        let snapshot = delivery_dir(root, "base").join("versions/1/presets");
        assert!(
            snapshot.join("a1-standard.toml").is_file(),
            "产物必须进快照"
        );

        /* 再固定一次：内容没变 ⇒ 同一号、不写 */
        let again = finalize_staging(&spec(root)).expect("再固定");
        assert_eq!(again.serial, 1);
        assert!(!again.changed, "同内容不该再写一遍");
    }

    #[test]
    fn an_empty_staging_dir_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let err = finalize_staging(&spec(dir.path())).unwrap_err();
        assert_eq!(err.code, crate::error::Code::NotFound);
    }
}
