//! 工作台窗口：发布、改范围、看版本与审计。
//!
//! 与客户端同一条纪律：这一层只解析入参、调内核、交结果。
//! 所有"能不能发 / 涨不涨号 / 谁覆盖谁"都在 [`bp_core::publish`] 里，CLI 调的也是它。

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;

use bp_core::catalog::Catalog;
use bp_core::error::Error;
use bp_core::events;
use bp_core::publish::{self, PublishSpec, RangeSpec};
use bp_core::range::VersionRange;
use bp_core::snapshot;
use bp_core::source::{self, Config};
use serde::{Deserialize, Serialize};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("..")
        .canonicalize()
        .unwrap_or_else(|_| PathBuf::from("."))
}

fn app_version() -> String {
    env!("CARGO_PKG_VERSION").to_owned()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct VersionView {
    serial: u64,
    client_version_range: String,
    catalog_revision: String,
    revision: String,
    generated_at: Option<String>,
    published_at: String,
    recommended: bool,
    files: usize,
    machines: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WorkbenchState {
    app_version: String,
    repo_root: String,
    source: Config,
    versions: Vec<VersionView>,
    latest_serial: Option<u64>,
    audit: Vec<serde_json::Value>,
}

#[tauri::command]
fn wb_state() -> Result<WorkbenchState, Error> {
    let root = repo_root();
    let config = source::load_config(&root)?;
    let delivery = publish::delivery_dir(&root, &config.channel);

    let mut versions = Vec::new();
    let mut latest_serial = None;
    if let Some(index) = snapshot::load_index(&delivery)? {
        latest_serial = index.latest().map(|v| v.serial);
        for entry in index.versions.iter().rev() {
            let catalog = Catalog::parse(
                &std::fs::read(delivery.join(&entry.path).join("catalog.json")).unwrap_or_default(),
            )
            .ok();
            versions.push(VersionView {
                serial: entry.serial,
                client_version_range: entry.client_version_range.clone(),
                catalog_revision: entry.catalog_revision.clone(),
                revision: entry.revision.clone(),
                generated_at: entry.generated_at.clone(),
                published_at: entry.published_at.clone(),
                recommended: entry.recommended,
                files: catalog.as_ref().map(|c| c.files.len()).unwrap_or(0),
                machines: catalog
                    .as_ref()
                    .map(|c| c.machines.iter().map(|m| m.name.clone()).collect())
                    .unwrap_or_default(),
            });
        }
    }

    let audit: Vec<serde_json::Value> = std::fs::read(delivery.join(publish::AUDIT_FILE))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();

    Ok(WorkbenchState {
        app_version: app_version(),
        repo_root: root.to_string_lossy().into_owned(),
        source: config,
        versions,
        latest_serial,
        audit,
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PublishInput {
    range: Option<String>,
    recommended: bool,
    min_client: String,
    signature: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PublishView {
    serial: u64,
    changed: bool,
    range_only: bool,
    content_digest: String,
    revision: String,
    catalog_revision: String,
    client_version_range: String,
    published_at: String,
}

#[tauri::command]
async fn wb_publish(input: PublishInput) -> Result<PublishView, Error> {
    let root = repo_root();
    let channel = source::load_config(&root)?.channel;
    let spec = PublishSpec {
        root,
        channel,
        range: input.range,
        recommended: input.recommended,
        structure_signature: input.signature,
        min_client: input.min_client,
        now: bp_core::time::now_iso8601(),
        actor: "gui".to_owned(),
    };
    let out = tauri::async_runtime::spawn_blocking(move || publish::publish(&spec))
        .await
        .map_err(|e| Error::io(e.to_string()))??;
    Ok(PublishView {
        serial: out.serial,
        changed: out.changed,
        range_only: out.range_only,
        content_digest: out.content_digest,
        revision: out.revision,
        catalog_revision: out.catalog_revision,
        client_version_range: out.client_version_range,
        published_at: out.published_at,
    })
}

#[tauri::command]
async fn wb_range_set(range: String, reason: String) -> Result<PublishView, Error> {
    let root = repo_root();
    let channel = source::load_config(&root)?.channel;
    let spec = RangeSpec {
        root,
        channel,
        range,
        reason,
        now: bp_core::time::now_iso8601(),
        actor: "gui".to_owned(),
    };
    let out = tauri::async_runtime::spawn_blocking(move || publish::set_range(&spec))
        .await
        .map_err(|e| Error::io(e.to_string()))??;
    Ok(PublishView {
        serial: out.serial,
        changed: out.changed,
        range_only: out.range_only,
        content_digest: out.content_digest,
        revision: out.revision,
        catalog_revision: out.catalog_revision,
        client_version_range: out.client_version_range,
        published_at: out.published_at,
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RangePreview {
    ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    normalized: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

#[tauri::command]
fn wb_range_preview(range: String) -> RangePreview {
    match VersionRange::parse(&range) {
        Ok(parsed) => RangePreview {
            ok: true,
            normalized: Some(parsed.to_string()),
            error: None,
        },
        Err(e) => RangePreview {
            ok: false,
            normalized: None,
            error: Some(e.message),
        },
    }
}

#[tauri::command]
fn wb_set_source(config: Config) -> Result<Config, Error> {
    let root = repo_root();
    source::save_config(&root, &config)?;
    events::append(
        &root,
        "gui",
        "source-set",
        serde_json::json!({ "kind": config.kind, "base": config.base, "channel": config.channel }),
    )?;
    Ok(config)
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            wb_state,
            wb_publish,
            wb_range_set,
            wb_range_preview,
            wb_set_source
        ])
        .run(tauri::generate_context!())
        .expect("工作台窗口起不来");
}
