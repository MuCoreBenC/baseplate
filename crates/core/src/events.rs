//! 事件日志：`run/events.jsonl`。
//!
//! # 为什么要有它
//!
//! CLI 与 GUI 必须是同一件事的两个入口：CLI 点了下载，正开着的窗口要看得到
//! "下载中 → 完成"。做法不是让 CLI 去调 GUI 的进程内存（不可测、还容易变成两套逻辑），
//! 而是**谁干活谁记账**：
//!
//! ```text
//! CLI / GUI / 定时任务  ──写──▶  run/events.jsonl（只追加）
//!                                   │
//!                              轮询增量读
//!                                   ▼
//!                          两个窗口按 seq 刷新
//! ```
//!
//! 事件是**通知**，不是真值：真值在文件里（配置、目录、账本）。
//! 窗口重启后照样从磁盘读出正确状态，事件只用来"知道刚刚发生了什么"。

use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

pub const EVENTS_FILE: &str = "events.jsonl";
const SEQ_FILE: &str = "events.seq";
const LOCK_FILE: &str = "events.lock";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Event {
    pub seq: u64,
    pub ts: String,
    /// `cli` / `gui` / `core`
    pub actor: String,
    /// `publish` / `range-set` / `source-set` / `check` / `download-start` /
    /// `download-progress` / `download-done` / `apply` / `fail`
    pub kind: String,
    #[serde(default)]
    pub payload: serde_json::Value,
}

pub fn run_dir(root: &Path) -> PathBuf {
    root.join("run")
}

pub fn events_path(root: &Path) -> PathBuf {
    run_dir(root).join(EVENTS_FILE)
}

fn seq_path(root: &Path) -> PathBuf {
    run_dir(root).join(SEQ_FILE)
}

/// 追加一条，返回它自己（带分配到的 `seq`）。
pub fn append(root: &Path, actor: &str, kind: &str, payload: serde_json::Value) -> Result<Event> {
    std::fs::create_dir_all(run_dir(root))?;
    let _guard = Lock::acquire(root)?;
    let seq = last_seq(root) + 1;
    crate::publish::write_atomic(&seq_path(root), seq.to_string().as_bytes())?;
    let event = Event {
        seq,
        ts: crate::time::now_iso8601(),
        actor: actor.to_owned(),
        kind: kind.to_owned(),
        payload,
    };
    let line = serde_json::to_string(&event)
        .map_err(|e| Error::io("事件序列化失败").with_detail(e.to_string()))?;
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(events_path(root))?;
    writeln!(file, "{line}")?;
    Ok(event)
}

/// 读 `seq > since` 的事件。文件不存在 = 还没有任何事件。
pub fn read_since(root: &Path, since: u64) -> Result<Vec<Event>> {
    let path = events_path(root);
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => {
            return Err(Error::io(format!("读不出 {}", path.display())).with_detail(e.to_string()));
        }
    };
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        /* 半截的末行（写到一半被打断）跳过，不炸整份日志 */
        let Ok(event) = serde_json::from_str::<Event>(line) else {
            continue;
        };
        if event.seq > since {
            out.push(event);
        }
    }
    Ok(out)
}

pub fn last_seq(root: &Path) -> u64 {
    std::fs::read_to_string(seq_path(root))
        .ok()
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or_else(|| {
            read_since(root, 0)
                .map(|all| all.last().map(|e| e.seq).unwrap_or(0))
                .unwrap_or(0)
        })
}

/// 极简文件锁：CLI 与窗口同时写时，只让一个进。
struct Lock {
    path: PathBuf,
}

impl Lock {
    fn acquire(root: &Path) -> Result<Self> {
        let path = run_dir(root).join(LOCK_FILE);
        for _ in 0..100 {
            match std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
            {
                Ok(_) => return Ok(Self { path }),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
                Err(e) => return Err(Error::io("拿不到事件锁").with_detail(e.to_string())),
            }
        }
        Err(Error::io("拿不到事件锁（100 次重试都有人占着）"))
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appends_and_reads_incrementally() {
        let dir = tempfile::tempdir().unwrap();
        let a = append(
            dir.path(),
            "cli",
            "download-start",
            serde_json::json!({"serial":1}),
        )
        .unwrap();
        let b = append(
            dir.path(),
            "gui",
            "download-done",
            serde_json::json!({"serial":1}),
        )
        .unwrap();
        assert_eq!((a.seq, b.seq), (1, 2));

        let tail = read_since(dir.path(), 1).unwrap();
        assert_eq!(tail.len(), 1);
        assert_eq!(tail[0].kind, "download-done");
        assert_eq!(tail[0].actor, "gui");
    }

    #[test]
    fn a_truncated_last_line_does_not_break_the_log() {
        let dir = tempfile::tempdir().unwrap();
        append(dir.path(), "cli", "x", serde_json::json!({})).unwrap();
        let path = events_path(dir.path());
        let mut text = std::fs::read_to_string(&path).unwrap();
        text.push_str("{\"seq\":99,\"ts\":");
        std::fs::write(&path, text).unwrap();
        let all = read_since(dir.path(), 0).unwrap();
        assert_eq!(all.len(), 1, "坏行跳过，好行照读");
    }
}
