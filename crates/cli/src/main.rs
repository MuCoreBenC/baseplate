//! `baseplate` 命令行 —— 与两个窗口**同一内核**的另一个入口。
//!
//! 约定（脚本与 AI 都靠它）：
//!
//! - **stdout 一行 JSON**（可解析），**stderr 人话摘要**；
//! - 退出码：`0` 成功 · `1` 一般失败 · `2` 冲突 / 篡改（要人处理）；
//! - CLI 干的每一件事都写 `run/events.jsonl`，开着的窗口会实时看到。

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use bp_core::download;
use bp_core::error::{Code, Error, Result};
use bp_core::events;
use bp_core::publish::{self, PublishSpec, RangeSpec};
use bp_core::snapshot;
use bp_core::source::{self, Config};
use serde_json::{Value, json};

const USAGE: &str = "\
baseplate —— 预设数据链（工作台 + 客户端的命令行入口）

  bp init [--channel base]
  bp publish [--channel base] [--range R] [--min-client V] [--sig S] [--recommend]
  bp range --set R --reason \"为什么改\" [--channel base]
  bp versions [--channel base]
  bp verify [--channel base]
  bp source show
  bp source set --kind local|http --base X [--branch B] [--channel C]
  bp check   [--app-version V]
  bp download [--serial N] [--app-version V]
  bp apply   [--app-version V]
  bp status
  bp events [--since N]
  bp serve [--port 8787]
";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(code) => ExitCode::from(code),
        Err(e) => {
            eprintln!("✗ {}", e.message);
            if let Some(d) = &e.detail {
                eprintln!("  {d}");
            }
            eprintln!("  错误码 {}", e.code.as_str());
            let mut value = serde_json::to_value(&e).unwrap_or_else(|_| json!({}));
            value["ok"] = json!(false);
            println!("{}", serde_json::to_string(&value).unwrap_or_default());
            ExitCode::from(e.code.exit_code() as u8)
        }
    }
}

fn run(args: &[String]) -> Result<u8> {
    let Some(command) = args.first().map(String::as_str) else {
        eprint!("{USAGE}");
        return Ok(1);
    };
    let rest = &args[1..];
    let root = repo_root();

    match command {
        "help" | "--help" | "-h" => {
            eprint!("{USAGE}");
            Ok(0)
        }
        "init" => cmd_init(&root, rest),
        "publish" => cmd_publish(&root, rest),
        "range" => cmd_range(&root, rest),
        "versions" => cmd_versions(&root, rest),
        "verify" => cmd_verify(&root, rest),
        "source" => cmd_source(&root, rest),
        "check" => cmd_check(&root, rest),
        "download" => cmd_download(&root, rest),
        "apply" => cmd_apply(&root, rest),
        "status" => cmd_status(&root),
        "events" => cmd_events(&root, rest),
        "serve" => cmd_serve(&root, rest),
        other => Err(Error::invalid(format!(
            "不认识的命令 `{other}`（bp help 看用法）"
        ))),
    }
}

fn repo_root() -> PathBuf {
    if let Some(dir) = std::env::var_os("BP_ROOT") {
        return PathBuf::from(dir);
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .canonicalize()
        .unwrap_or_else(|_| PathBuf::from("."))
}

fn flag(rest: &[String], name: &str) -> Option<String> {
    let pos = rest.iter().position(|a| a == name)?;
    rest.get(pos + 1).cloned()
}

fn has(rest: &[String], name: &str) -> bool {
    rest.iter().any(|a| a == name)
}

fn channel(rest: &[String]) -> String {
    flag(rest, "--channel").unwrap_or_else(|| "base".to_owned())
}

fn app_version(rest: &[String]) -> String {
    flag(rest, "--app-version")
        .unwrap_or_else(|| bp_core::version::Version::new(0, 1, 0).to_string())
}

fn actor() -> String {
    "cli".to_owned()
}

fn emit(value: Value, code: u8) -> Result<u8> {
    if let Some(summary) = value.get("summary").and_then(Value::as_str) {
        eprintln!("✓ {summary}");
    }
    println!("{value}");
    Ok(code)
}

/* ---------- 工作台 ---------- */

fn cmd_init(root: &Path, rest: &[String]) -> Result<u8> {
    let channel = channel(rest);
    let config = Config {
        schema: 1,
        kind: "local".to_owned(),
        base: root.join("data").to_string_lossy().replace('\\', "/"),
        branch: None,
        channel: channel.clone(),
    };
    source::save_config(root, &config)?;
    for dir in ["presets/library", "public/assets", "data/channels"] {
        std::fs::create_dir_all(root.join(dir))?;
    }
    events::append(root, &actor(), "init", json!({ "channel": channel }))?;
    emit(
        json!({
            "command": "init",
            "ok": true,
            "changed": true,
            "channel": channel,
            "root": root.to_string_lossy(),
            "summary": format!("已准备好仓库与默认本地源（渠道 {channel}）"),
        }),
        0,
    )
}

fn cmd_publish(root: &Path, rest: &[String]) -> Result<u8> {
    let channel = channel(rest);
    let spec = PublishSpec {
        root: root.to_path_buf(),
        channel: channel.clone(),
        range: flag(rest, "--range"),
        recommended: has(rest, "--recommend"),
        structure_signature: flag(rest, "--sig").unwrap_or_else(|| "demo-1".to_owned()),
        min_client: flag(rest, "--min-client").unwrap_or_else(|| "0.1.0".to_owned()),
        now: bp_core::time::now_iso8601(),
        actor: actor(),
    };
    let out = publish::publish(&spec)?;
    let summary = if out.changed {
        if out.range_only {
            format!("第 {} 版只改了适用范围（序号不变）", out.serial)
        } else {
            format!("已发布第 {} 版", out.serial)
        }
    } else {
        format!("第 {} 版内容与范围都没变，什么都没写", out.serial)
    };
    emit(
        json!({
            "command": "publish",
            "ok": true,
            "changed": out.changed,
            "rangeOnly": out.range_only,
            "serial": out.serial,
            "contentDigest": out.content_digest,
            "revision": out.revision,
            "catalogRevision": out.catalog_revision,
            "clientVersionRange": out.client_version_range,
            "publishedAt": out.published_at,
            "summary": summary,
        }),
        0,
    )
}

fn cmd_range(root: &Path, rest: &[String]) -> Result<u8> {
    let set = flag(rest, "--set").ok_or_else(|| Error::invalid("缺 `--set \"<范围>\"`"))?;
    let reason = flag(rest, "--reason")
        .ok_or_else(|| Error::invalid("缺 `--reason \"为什么改\"`（审计要留原因）"))?;
    let spec = RangeSpec {
        root: root.to_path_buf(),
        channel: channel(rest),
        range: set,
        reason,
        now: bp_core::time::now_iso8601(),
        actor: actor(),
    };
    let out = publish::set_range(&spec)?;
    let summary = if out.changed {
        format!(
            "第 {} 版适用范围已改为 {}",
            out.serial, out.client_version_range
        )
    } else {
        format!("第 {} 版适用范围本来就是这条，什么都没写", out.serial)
    };
    emit(
        json!({
            "command": "range",
            "ok": true,
            "changed": out.changed,
            "serial": out.serial,
            "clientVersionRange": out.client_version_range,
            "catalogRevision": out.catalog_revision,
            "publishedAt": out.published_at,
            "summary": summary,
        }),
        0,
    )
}

fn cmd_versions(root: &Path, rest: &[String]) -> Result<u8> {
    let channel = channel(rest);
    let delivery = publish::delivery_dir(root, &channel);
    let index = snapshot::load_index(&delivery)?
        .ok_or_else(|| Error::not_found("这条渠道还没发布过（先 bp publish）"))?;
    let versions: Vec<Value> = index
        .versions
        .iter()
        .rev()
        .map(|v| {
            json!({
                "serial": v.serial,
                "clientVersionRange": v.client_version_range,
                "catalogRevision": v.catalog_revision,
                "revision": v.revision,
                "generatedAt": v.generated_at,
                "publishedAt": v.published_at,
                "recommended": v.recommended,
            })
        })
        .collect();
    emit(
        json!({
            "command": "versions",
            "ok": true,
            "changed": false,
            "channel": channel,
            "count": versions.len(),
            "versions": versions,
            "summary": format!("{} 版", index.versions.len()),
        }),
        0,
    )
}

fn cmd_verify(root: &Path, rest: &[String]) -> Result<u8> {
    let channel = channel(rest);
    let problems = publish::verify(root, &channel)?;
    let ok = problems.is_empty();
    emit(
        json!({
            "command": "verify",
            "ok": ok,
            "changed": false,
            "channel": channel,
            "problems": problems,
            "summary": if ok { "快照 / 选版表 / 账本一致".to_owned() } else { format!("{} 处不一致", problems.len()) },
        }),
        if ok { 0 } else { 2 },
    )
}

/* ---------- 源 ---------- */

fn cmd_source(root: &Path, rest: &[String]) -> Result<u8> {
    let sub = rest.first().map(String::as_str).unwrap_or("show");
    match sub {
        "show" => {
            let config = source::load_config(root)?;
            emit(
                json!({
                    "command": "source",
                    "ok": true,
                    "changed": false,
                    "config": config,
                    "summary": config.describe(),
                }),
                0,
            )
        }
        "set" => {
            let kind =
                flag(rest, "--kind").ok_or_else(|| Error::invalid("缺 `--kind local|http`"))?;
            let base =
                flag(rest, "--base").ok_or_else(|| Error::invalid("缺 `--base <目录或 URL>`"))?;
            let channel = channel(rest);
            let config = Config {
                schema: 1,
                kind,
                base,
                branch: flag(rest, "--branch"),
                channel: channel.clone(),
            };
            source::save_config(root, &config)?;
            events::append(
                root,
                &actor(),
                "source-set",
                json!({ "kind": config.kind, "base": config.base, "channel": channel }),
            )?;
            emit(
                json!({
                    "command": "source",
                    "ok": true,
                    "changed": true,
                    "config": config,
                    "summary": format!("源已切到 {}", config.describe()),
                }),
                0,
            )
        }
        other => Err(Error::invalid(format!(
            "source 只认 show / set，读到 `{other}`"
        ))),
    }
}

/* ---------- 客户端 ---------- */

fn cmd_check(root: &Path, rest: &[String]) -> Result<u8> {
    let report = download::check(root, &app_version(rest), &actor())?;
    let mut value = serde_json::to_value(&report)
        .map_err(|e| Error::io("检查结果序列化失败").with_detail(e.to_string()))?;
    value["command"] = json!("check");
    value["ok"] = json!(true);
    value["changed"] = json!(false);
    value["summary"] = json!(report.message);
    emit(value, 0)
}

fn cmd_download(root: &Path, rest: &[String]) -> Result<u8> {
    let serial = match flag(rest, "--serial") {
        Some(s) => Some(
            s.parse::<u64>()
                .map_err(|_| Error::invalid(format!("`--serial {s}` 不是数字")))?,
        ),
        None => None,
    };
    let report = download::download(root, &app_version(rest), &actor(), serial)?;
    emit(
        json!({
            "command": "download",
            "ok": true,
            "changed": true,
            "serial": report.serial,
            "files": report.files,
            "bytes": report.bytes,
            "summary": format!("第 {} 版已下载（{} 份文件，{} 字节）", report.serial, report.files, report.bytes),
        }),
        0,
    )
}

fn cmd_apply(root: &Path, rest: &[String]) -> Result<u8> {
    let n = download::apply(root, &app_version(rest), &actor())?;
    emit(
        json!({
            "command": "apply",
            "ok": true,
            "changed": true,
            "files": n,
            "summary": format!("已应用（{n} 份文件写入 active/）"),
        }),
        0,
    )
}

fn cmd_status(root: &Path) -> Result<u8> {
    let config = source::load_config(root)?;
    let adopted = download::load_adopted(root)?;
    let active: Option<Value> =
        std::fs::read_to_string(download::client_dir(root).join(download::ACTIVE_FILE))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok());
    let recent = events::read_since(root, events::last_seq(root).saturating_sub(20))?;
    let running = recent.iter().rev().find(|e| {
        e.kind == "download-start"
            && !recent
                .iter()
                .any(|x| x.kind == "download-done" && x.seq > e.seq)
    });
    emit(
        json!({
            "command": "status",
            "ok": true,
            "changed": false,
            "source": config,
            "adopted": adopted,
            "active": active,
            "downloading": running.map(|e| e.payload.clone()),
            "lastEvent": events::last_seq(root),
            "summary": format!(
                "{} · 本机{} · 已装{}",
                config.describe(),
                adopted.as_ref().map(|a| format!("第 {} 版", a.serial)).unwrap_or_else(|| "没下载过".into()),
                active.and_then(|v| v.get("serial").and_then(Value::as_u64)).map(|s| format!("第 {s} 版")).unwrap_or_else(|| "没装".into()),
            ),
        }),
        0,
    )
}

fn cmd_events(root: &Path, rest: &[String]) -> Result<u8> {
    let since = flag(rest, "--since")
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0);
    let list = events::read_since(root, since)?;
    emit(
        json!({
            "command": "events",
            "ok": true,
            "changed": false,
            "events": list,
            "summary": format!("{} 条", list.len()),
        }),
        0,
    )
}

/* ---------- 本地云端 ---------- */

fn cmd_serve(root: &Path, rest: &[String]) -> Result<u8> {
    let port = flag(rest, "--port")
        .and_then(|p| p.parse::<u16>().ok())
        .unwrap_or(8787);
    let base = root.join("data");
    let addr = format!("127.0.0.1:{port}");
    let listener = std::net::TcpListener::bind(&addr)
        .map_err(|e| Error::io(format!("起不了本地云端 {addr}")).with_detail(e.to_string()))?;
    eprintln!("✓ 本地云端在 http://{addr} （对外服务 {}）", base.display());
    println!(
        "{}",
        json!({
            "command": "serve",
            "ok": true,
            "changed": false,
            "url": format!("http://{addr}"),
            "root": base.to_string_lossy(),
            "summary": format!("本地云端 http://{addr}"),
        })
    );
    for stream in listener.incoming() {
        let Ok(stream) = stream else { continue };
        let base = base.clone();
        std::thread::spawn(move || {
            let _ = handle(stream, &base);
        });
    }
    Ok(0)
}

fn handle(mut stream: std::net::TcpStream, base: &Path) -> std::io::Result<()> {
    use std::io::Read;
    let mut buf = [0u8; 4096];
    let n = stream.read(&mut buf)?;
    let request = String::from_utf8_lossy(&buf[..n]);
    let path = request
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .unwrap_or("/");
    let path = path.split(['?', '#']).next().unwrap_or("/");
    let rel = path.trim_start_matches('/');
    if rel.split('/').any(|seg| seg == "..") {
        return respond(&mut stream, 403, "text/plain", b"forbidden");
    }
    let file = base.join(rel);
    match std::fs::read(&file) {
        Ok(bytes) => respond(&mut stream, 200, mime_of(rel), &bytes),
        Err(_) => respond(&mut stream, 404, "text/plain", b"not found"),
    }
}

fn respond(
    stream: &mut std::net::TcpStream,
    status: u16,
    mime: &str,
    body: &[u8],
) -> std::io::Result<()> {
    use std::io::Write;
    let head = format!(
        "HTTP/1.1 {status} {}\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        if status == 200 { "OK" } else { "Error" },
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}

fn mime_of(rel: &str) -> &'static str {
    match rel.rsplit('.').next().unwrap_or("") {
        "json" => "application/json",
        "toml" => "text/plain; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "webp" => "image/webp",
        "txt" | "md" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

#[allow(dead_code)]
fn require_code(code: Code) -> bool {
    matches!(code, Code::Conflict | Code::Tampered)
}
