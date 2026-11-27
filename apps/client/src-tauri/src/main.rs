//! 客户端窗口：把内核的状态摊到界面上。
//!
//! 这一层只做三件事：解析入参、调 [`bp_core`]、把结果交出去。
//! **没有业务判断** —— "能不能用"只在内核 [`bp_core::download::ensure_consumable`] 一处。
//! 这样 CLI 与这个窗口做的是同一件事，不是两套实现互相对齐。

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;

use bp_core::catalog::Catalog;
use bp_core::download::{self, Adopted, DownloadReport};
use bp_core::error::Error;
use bp_core::events::{self, Event};
use bp_core::range::VersionRange;
use bp_core::snapshot::VersionIndex;
use bp_core::source::{self, Config, Source};
use serde::Serialize;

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
    consumable: bool,
    path: String,
    machines: Vec<String>,
    files: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ClientState {
    app_version: String,
    repo_root: String,
    source: Config,
    adopted: Option<Adopted>,
    active: Option<serde_json::Value>,
    versions: Vec<VersionView>,
    latest_serial: Option<u64>,
    source_error: Option<String>,
}

#[tauri::command]
fn client_state() -> Result<ClientState, Error> {
    let root = repo_root();
    let config = source::load_config(&root)?;
    let app = app_version();
    /* 列表与「检查更新」走**同一个源**（本地目录与静态服务器同一套路径规则） */
    let read = Source::new(config.clone()).and_then(|src| {
        let index_bytes = src.read_rel("delivery/versions/index.json")?;
        let index: VersionIndex = serde_json::from_slice(&index_bytes)
            .map_err(|e| Error::corrupted("选版表读不出来").with_detail(e.to_string()))?;
        Ok((src, index))
    });

    let mut source_error = None;
    let mut versions = Vec::new();
    let mut latest_serial = None;

    match read {
        Ok((src, index)) => {
            latest_serial = index.latest().map(|v| v.serial);
            let parsed_app = bp_core::version::Version::parse(&app).ok();
            for entry in index.versions.iter().rev() {
                let catalog = src
                    .read_rel(&format!("delivery/{}/catalog.json", entry.path))
                    .ok()
                    .and_then(|bytes| Catalog::parse(&bytes).ok());
                let consumable = VersionRange::parse(&entry.client_version_range)
                    .map(|r| parsed_app.map(|v| r.contains_version(v)).unwrap_or(false))
                    .unwrap_or(false);
                versions.push(VersionView {
                    serial: entry.serial,
                    client_version_range: entry.client_version_range.clone(),
                    catalog_revision: entry.catalog_revision.clone(),
                    revision: entry.revision.clone(),
                    generated_at: entry.generated_at.clone(),
                    published_at: entry.published_at.clone(),
                    recommended: entry.recommended,
                    consumable,
                    path: entry.path.clone(),
                    machines: catalog
                        .as_ref()
                        .map(|c| c.machines.iter().map(|m| m.name.clone()).collect())
                        .unwrap_or_default(),
                    files: catalog.as_ref().map(|c| c.files.len()).unwrap_or(0),
                });
            }
        }
        Err(e) if e.code == bp_core::error::Code::NotFound => {
            source_error = Some("这个源里还没有选版表（还没发布过）".to_owned());
        }
        Err(e) => source_error = Some(e.message),
    }

    let active = std::fs::read_to_string(download::client_dir(&root).join(download::ACTIVE_FILE))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok());

    Ok(ClientState {
        app_version: app,
        repo_root: root.to_string_lossy().into_owned(),
        adopted: download::load_adopted(&root)?,
        source: config,
        versions,
        latest_serial,
        active,
        source_error,
    })
}

#[tauri::command]
async fn client_check() -> Result<download::CheckReport, Error> {
    let root = repo_root();
    let app = app_version();
    tauri::async_runtime::spawn_blocking(move || download::check(&root, &app, "gui"))
        .await
        .map_err(|e| Error::io(e.to_string()))?
}

#[tauri::command]
async fn client_download(serial: Option<u64>) -> Result<DownloadReport, Error> {
    let root = repo_root();
    let app = app_version();
    tauri::async_runtime::spawn_blocking(move || download::download(&root, &app, "gui", serial))
        .await
        .map_err(|e| Error::io(e.to_string()))?
}

#[tauri::command]
async fn client_apply() -> Result<usize, Error> {
    let root = repo_root();
    let app = app_version();
    tauri::async_runtime::spawn_blocking(move || download::apply(&root, &app, "gui"))
        .await
        .map_err(|e| Error::io(e.to_string()))?
}

#[tauri::command]
fn client_set_source(config: Config) -> Result<Config, Error> {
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

#[tauri::command]
fn client_events(since: u64) -> Result<Vec<Event>, Error> {
    events::read_since(&repo_root(), since)
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            client_state,
            client_check,
            client_download,
            client_apply,
            client_set_source,
            client_events
        ])
        .run(tauri::generate_context!())
        .expect("客户端窗口起不来");
}
