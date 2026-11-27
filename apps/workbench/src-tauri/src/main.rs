//! 工作台入口。
//!
//! 两种跑法：
//!
//! ```text
//! baseplate-workbench                     开窗
//! baseplate-workbench generate            生成到暂存区（不开窗，打 JSON）
//! baseplate-workbench finalize [--range R] [--recommend]
//! baseplate-workbench staging             看暂存区
//! ```
//!
//! 后三条是**同一个内核的另一个入口**：窗口里点「生成」「固定」走的就是这两条命令，
//! 所以 CLI 跑出来的结果与界面上点出来的逐字节一致。

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();

    if let Some(command) = args.first() {
        match run_headless(command, &args[1..]) {
            Ok(code) => return code,
            Err(message) => {
                eprintln!("✗ {message}");
                return ExitCode::from(2);
            }
        }
    }

    let boot = bp_workbench_lib::boot::Runtime::initialize().expect("运行环境初始化失败");
    bp_workbench_lib::run(boot);
    ExitCode::SUCCESS
}

fn run_headless(command: &str, rest: &[String]) -> Result<ExitCode, String> {
    use bp_workbench_lib::workbench::app::build;

    /* 与窗口启动同一套运行环境：数据根、语言、迁移都走它 */
    let _boot = bp_workbench_lib::boot::Runtime::initialize().map_err(|e| e.to_string())?;

    match command {
        "generate" => {
            let report = build::generate_to_staging().map_err(|e| e.message)?;
            println!(
                "{}",
                serde_json::to_string(&report).map_err(|e| e.to_string())?
            );
            Ok(ExitCode::SUCCESS)
        }
        "staging" => {
            let report = build::wb_staging().map_err(|e| e.message)?;
            println!(
                "{}",
                serde_json::to_string(&report).map_err(|e| e.to_string())?
            );
            Ok(ExitCode::SUCCESS)
        }
        "finalize" => {
            let range = flag(rest, "--range");
            let recommended = rest.iter().any(|a| a == "--recommend");
            let root = bp_workbench_lib::workbench::paths::repo_root();
            let channel = bp_core::source::load_config(&root)
                .map(|c| c.channel)
                .unwrap_or_else(|_| "base".to_owned());
            let spec = bp_core::publish::PublishSpec {
                root,
                channel,
                range,
                recommended,
                structure_signature: "bp-1".to_owned(),
                min_client: "0.1.0".to_owned(),
                now: bp_workbench_lib::workbench::clock::now_iso8601(),
                actor: "cli".to_owned(),
            };
            let out = bp_core::publish::finalize_staging(&spec).map_err(|e| e.message)?;
            println!(
                "{}",
                serde_json::json!({
                    "command": "finalize",
                    "ok": true,
                    "changed": out.changed,
                    "rangeOnly": out.range_only,
                    "serial": out.serial,
                    "contentDigest": out.content_digest,
                    "revision": out.revision,
                    "catalogRevision": out.catalog_revision,
                    "clientVersionRange": out.client_version_range,
                    "publishedAt": out.published_at,
                })
            );
            Ok(ExitCode::SUCCESS)
        }
        other => Err(format!(
            "不认识的命令 `{other}`（generate / finalize / staging）"
        )),
    }
}

fn flag(rest: &[String], name: &str) -> Option<String> {
    let pos = rest.iter().position(|a| a == name)?;
    rest.get(pos + 1).cloned()
}
