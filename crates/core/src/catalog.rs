//! 目录：这一版预设"是什么"。
//!
//! # 两个指纹，两个职责
//!
//! | 字段 | 覆盖 | 变的时候 |
//! |---|---|---|
//! | `revision` | 内容（机型 / 资产登记 / 文件路径与 SHA） | 内容变了 |
//! | `catalogRevision` | 目录信息（内容指纹 + 结构签名 + 适用范围 + 契约代次） | 内容变了，**或**适用范围 / 结构变了 |
//!
//! 客户端"有没有新东西"看 `catalogRevision`；"内容有没有被改写"看 `contentDigest`
//! （[`crate::digest`]）；"我是第几版"看 `publishSerial`。
//! 三个数不许互相顶替 —— 混用的代价是"只改了范围"的那次发布永远没人发现。
//!
//! # 解析即校验
//!
//! 读进来的目录必须自洽：范围写得合法、两个指纹与内容对得上。
//! 对不上就是 `CORRUPTED` —— 不猜、不修、不"当作旧目录"。

use std::path::Path;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::{Error, Result};
use crate::range::VersionRange;

pub const CATALOG_FILE: &str = "catalog.json";
pub const SOURCE_FILE: &str = "source.json";
pub const MANIFEST_FILE: &str = "manifest.json";
pub const CATALOG_SCHEMA: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MachineVersion {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Machine {
    pub id: String,
    pub name: String,
    pub brand: String,
    #[serde(default)]
    pub versions: Vec<MachineVersion>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogAsset {
    pub id: String,
    /// `icon` / `model` / `guide` —— 客户端按它决定怎么展示
    pub kind: String,
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogFile {
    /// 相对**渠道根**的路径（`assets/…` 或 `delivery/versions/<serial>/…`）
    pub path: String,
    pub sha256: String,
    pub size: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub machine_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Catalog {
    pub schema: u32,
    /// 数据线（渠道）名，如 `base`
    pub channel: String,
    /// 第几版预设内容
    pub serial: u64,
    /// 内容指纹（不含身份、范围、时间）
    pub revision: String,
    /// 目录信息指纹（含范围与结构）
    pub catalog_revision: String,
    /// **唯一**兼容真值：这一段文本说了算
    pub client_version_range: String,
    /// 结构代次签名（"这批数据是什么结构"的机器真值）
    pub structure_signature: String,
    /// 旧读者视图：老客户端只认这一个数，由范围下界派生，不参与裁决
    pub min_client_version: String,
    /// 是否推荐更新（界面排序与提示用；不参与"能不能消费"）
    #[serde(default)]
    pub recommended: bool,
    /// 这一代内容生成时刻（内容不变就不动）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub generated_at: Option<String>,
    /// 这一版第一次定版时刻（改范围不动它）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub published_at: Option<String>,
    #[serde(default)]
    pub machines: Vec<Machine>,
    #[serde(default)]
    pub assets: Vec<CatalogAsset>,
    #[serde(default)]
    pub files: Vec<CatalogFile>,
}

impl Catalog {
    /// 收口：校验范围、派生两个指纹。写入磁盘前**必须**过这一步。
    pub fn finalize(mut self) -> Result<Self> {
        let range = VersionRange::parse(&self.client_version_range)?;
        /* 旧读者视图由范围派生，不单独维护 —— 两个真值必然漂移 */
        let min = range
            .lowest_lower_bound()
            .ok_or_else(|| {
                Error::invalid(format!(
                    "适用范围 `{}` 没有下界，写不出 minClientVersion",
                    self.client_version_range
                ))
            })?
            .to_string();
        self.min_client_version = min;
        self.revision = revision_of(&self);
        self.catalog_revision = catalog_revision_of(&self);
        Ok(self)
    }

    /// 读盘即校验（见模块头）。
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        let parsed: Catalog = serde_json::from_slice(bytes).map_err(|e| {
            Error::corrupted("目录读不出来（schema 或字段形状不对）").with_detail(e.to_string())
        })?;
        if parsed.schema != CATALOG_SCHEMA {
            return Err(Error::corrupted(format!(
                "目录 schema 是 {}，本程序只认 {CATALOG_SCHEMA}",
                parsed.schema
            )));
        }
        VersionRange::parse(&parsed.client_version_range).map_err(|e| {
            Error::corrupted("目录里的适用范围写坏了").with_detail(format!("{}：{e}", e.message))
        })?;
        let want_rev = revision_of(&parsed);
        if !parsed.revision.is_empty() && parsed.revision != want_rev {
            return Err(Error::corrupted("目录的内容指纹与内容对不上")
                .with_detail(format!("登记 {}，实算 {want_rev}", parsed.revision)));
        }
        let want_cat = catalog_revision_of(&parsed);
        if !parsed.catalog_revision.is_empty() && parsed.catalog_revision != want_cat {
            return Err(Error::corrupted("目录信息指纹与内容对不上")
                .with_detail(format!("登记 {}，实算 {want_cat}", parsed.catalog_revision)));
        }
        Ok(parsed)
    }

    pub fn to_pretty_json(&self) -> Result<String> {
        serde_json::to_string_pretty(self)
            .map(|mut s| {
                s.push('\n');
                s
            })
            .map_err(|e| Error::corrupted("目录序列化失败").with_detail(e.to_string()))
    }

    pub fn range(&self) -> Result<VersionRange> {
        VersionRange::parse(&self.client_version_range)
    }

    pub fn file(&self, path: &str) -> Option<&CatalogFile> {
        self.files.iter().find(|f| f.path == path)
    }
}

/// 内容指纹：机型 / 资产登记 / 文件路径与 SHA。**不含**身份、范围、时间。
pub fn revision_of(catalog: &Catalog) -> String {
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Payload<'a> {
        machines: &'a [Machine],
        assets: &'a [CatalogAsset],
        files: &'a [CatalogFile],
    }
    let bytes = serde_json::to_vec(&Payload {
        machines: &catalog.machines,
        assets: &catalog.assets,
        files: &catalog.files,
    })
    .unwrap_or_default();
    short_hash(&bytes)
}

/// 目录信息指纹：内容 + 结构签名 + 范围 + 契约代次。
///
/// 只改范围时它**必须**变 —— 客户端靠它发现"目录变了"。
pub fn catalog_revision_of(catalog: &Catalog) -> String {
    let mut h = Sha256::new();
    for part in [
        catalog.revision.as_str(),
        catalog.structure_signature.as_str(),
        catalog.client_version_range.as_str(),
        &catalog.schema.to_string(),
        &catalog.channel,
    ] {
        h.update(part.as_bytes());
        h.update([0u8]);
    }
    short_hash(&h.finalize())
}

fn short_hash(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    let digest = h.finalize();
    let mut s = String::with_capacity(16);
    for b in digest.iter().take(8) {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

pub fn read_catalog(path: &Path) -> Result<Catalog> {
    let bytes = std::fs::read(path).map_err(|e| {
        Error::not_found(format!("读不出目录 {}", path.display())).with_detail(e.to_string())
    })?;
    Catalog::parse(&bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Catalog {
        Catalog {
            schema: CATALOG_SCHEMA,
            channel: "base".into(),
            serial: 1,
            revision: String::new(),
            catalog_revision: String::new(),
            client_version_range: ">=0.1.0 <0.2.0".into(),
            structure_signature: "sig-a".into(),
            min_client_version: String::new(),
            recommended: true,
            generated_at: Some("2026-11-27T00:00:00Z".into()),
            published_at: Some("2026-11-27T00:10:00Z".into()),
            machines: vec![Machine {
                id: "m1".into(),
                name: "样例一".into(),
                brand: "Bambu Lab".into(),
                versions: vec![MachineVersion {
                    id: "v1".into(),
                    name: "标准".into(),
                }],
            }],
            assets: vec![],
            files: vec![CatalogFile {
                path: "delivery/versions/1/mkp/presets/m1.toml".into(),
                sha256: "aa".into(),
                size: 3,
                machine_id: Some("m1".into()),
                version_id: Some("v1".into()),
            }],
        }
    }

    #[test]
    fn finalize_derives_both_fingerprints_and_the_old_view() {
        let c = sample().finalize().unwrap();
        assert_eq!(c.revision.len(), 16);
        assert_eq!(c.catalog_revision.len(), 16);
        assert_eq!(c.min_client_version, "0.1.0", "旧读者视图由范围下界派生");
        assert_ne!(c.revision, c.catalog_revision);
    }

    #[test]
    fn changing_only_the_range_changes_catalog_revision_but_not_revision() {
        let a = sample().finalize().unwrap();
        let mut b = a.clone();
        b.client_version_range = ">=0.1.0 <0.3.0".into();
        let b = b.finalize().unwrap();
        assert_eq!(a.revision, b.revision, "内容没变，内容指纹不动");
        assert_ne!(
            a.catalog_revision, b.catalog_revision,
            "范围变了，目录信息指纹必须变 —— 客户端靠它发现规则更新"
        );
    }

    #[test]
    fn changing_content_changes_both() {
        let a = sample().finalize().unwrap();
        let mut b = a.clone();
        b.files[0].sha256 = "bb".into();
        let b = b.finalize().unwrap();
        assert_ne!(a.revision, b.revision);
        assert_ne!(a.catalog_revision, b.catalog_revision);
    }

    #[test]
    fn parse_rejects_a_catalog_whose_fingerprint_does_not_match() {
        let c = sample().finalize().unwrap();
        let mut v = serde_json::to_value(&c).unwrap();
        v["files"][0]["sha256"] = serde_json::json!("cc");
        let err = Catalog::parse(serde_json::to_string(&v).unwrap().as_bytes()).unwrap_err();
        assert_eq!(err.code, crate::error::Code::Corrupted);
        assert!(err.message.contains("内容指纹"), "实测：{}", err.message);
    }

    #[test]
    fn parse_rejects_a_broken_range() {
        let c = sample().finalize().unwrap();
        let mut v = serde_json::to_value(&c).unwrap();
        v["clientVersionRange"] = serde_json::json!("0.0.19");
        let err = Catalog::parse(serde_json::to_string(&v).unwrap().as_bytes()).unwrap_err();
        assert_eq!(err.code, crate::error::Code::Corrupted);
    }

    #[test]
    fn round_trips_through_json() {
        let c = sample().finalize().unwrap();
        let text = c.to_pretty_json().unwrap();
        let back = Catalog::parse(text.as_bytes()).unwrap();
        assert_eq!(c, back);
    }
}
