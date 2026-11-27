//! 内容摘要：**「这一版预设内容有没有被改写」的唯一判据**。
//!
//! 算法（写死，跨机器一致）：
//!
//! ```text
//! 按相对路径字典序遍历目录里的文件
//!   rel \0 sha256(字节) \n   ← 逐行喂进外层 sha256
//! ```
//!
//! 排除项只有"不是预设内容"的那几份：目录本身、来源声明、发布清单、账本、审计。
//! 少排除一份，改一次发布时间就会让内容摘要变；
//! 多排除一份，改了真内容却查不出来。
//!
//! # 为什么路径用相对路径
//!
//! 快照住在 `versions/<serial>/` 下，绝对路径里带序号。摘要只认快照**内部**的
//! 相对路径，于是「同样的内容放在第 23 版与第 24 版」得到同一个摘要 —— 这正是
//! 「内容没变不该涨号」需要的性质。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::error::{Error, Result};

/// 算摘要时跳过的文件名（不是预设内容）。
const SKIPPED: [&str; 7] = [
    "catalog.json",
    "source.json",
    "manifest.json",
    "preset-versions.json",
    "range-audit.json",
    "publish-serial.json",
    "release.json",
];

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    hex(&h.finalize())
}

pub fn sha256_file(path: &Path) -> Result<String> {
    let bytes = std::fs::read(path)
        .map_err(|e| Error::io(format!("读不出 {}", path.display())).with_detail(e.to_string()))?;
    Ok(sha256_hex(&bytes))
}

/// 一组内存里的文件算同一个摘要（算法与 [`content_digest`] 逐字节一致）。
pub fn digest_of_files(files: &[(String, Vec<u8>)]) -> String {
    let mut sorted: Vec<(&str, String)> = files
        .iter()
        .map(|(rel, bytes)| (rel.as_str(), sha256_hex(bytes)))
        .collect();
    sorted.sort_by(|a, b| a.0.cmp(b.0));
    let mut outer = Sha256::new();
    for (rel, sha) in sorted {
        outer.update(rel.as_bytes());
        outer.update([0u8]);
        outer.update(sha.as_bytes());
        outer.update(b"\n");
    }
    hex(&outer.finalize())
}

/// 目录内容摘要（见模块头）。目录不存在 ⇒ `NotFound`。
pub fn content_digest(dir: &Path) -> Result<String> {
    if !dir.is_dir() {
        return Err(Error::not_found(format!("没有这个目录：{}", dir.display())));
    }
    let mut files: BTreeMap<String, String> = BTreeMap::new();
    walk(dir, dir, &mut files)?;
    let mut outer = Sha256::new();
    for (rel, sha) in files {
        outer.update(rel.as_bytes());
        outer.update([0u8]);
        outer.update(sha.as_bytes());
        outer.update(b"\n");
    }
    Ok(hex(&outer.finalize()))
}

fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<String, String>) -> Result<()> {
    let entries = std::fs::read_dir(dir).map_err(|e| {
        Error::io(format!("读不出目录 {}", dir.display())).with_detail(e.to_string())
    })?;
    for entry in entries {
        let entry = entry.map_err(|e| Error::io(e.to_string()))?;
        let path: PathBuf = entry.path();
        if path.is_dir() {
            walk(root, &path, out)?;
            continue;
        }
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_owned();
        if SKIPPED.contains(&name.as_str()) {
            continue;
        }
        let rel = path
            .strip_prefix(root)
            .map_err(|_| Error::io("相对路径算不出来"))?
            .to_string_lossy()
            .replace('\\', "/");
        out.insert(rel, sha256_file(&path)?);
    }
    Ok(())
}

fn hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(dir: &Path, rel: &str, text: &str) {
        let p = dir.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    #[test]
    fn same_content_same_digest_even_in_different_dirs() {
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        for d in [a.path(), b.path()] {
            write(d, "presets/x.toml", "[a]\n");
            write(d, "content/machines.json", "{}");
        }
        assert_eq!(
            content_digest(a.path()).unwrap(),
            content_digest(b.path()).unwrap(),
            "摘要只认目录内部的相对路径"
        );
    }

    #[test]
    fn changing_a_byte_changes_the_digest() {
        let d = tempfile::tempdir().unwrap();
        write(d.path(), "presets/x.toml", "[a]\n");
        let before = content_digest(d.path()).unwrap();
        write(d.path(), "presets/x.toml", "[a]\n# 改了一行\n");
        assert_ne!(before, content_digest(d.path()).unwrap());
    }

    #[test]
    fn non_content_files_are_skipped() {
        let d = tempfile::tempdir().unwrap();
        write(d.path(), "presets/x.toml", "[a]\n");
        let before = content_digest(d.path()).unwrap();
        write(d.path(), "catalog.json", "{\"publishedAt\":\"later\"}");
        write(d.path(), "preset-versions.json", "{}");
        assert_eq!(
            before,
            content_digest(d.path()).unwrap(),
            "改发布时间 / 账本不该动内容摘要"
        );
    }
}
