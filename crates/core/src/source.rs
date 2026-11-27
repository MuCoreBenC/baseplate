//! 源：客户端从哪儿取目录与文件。
//!
//! ```text
//! local  base = <某个目录>   read  <base>/channels/<channel>/<rel>
//! http   base = <某个 URL>   GET   <base>/channels/<channel>/<rel>
//! ```
//!
//! **只有一个解析根**：`channels/<channel>/` 之下。快照多版本靠路径里的
//! `delivery/versions/<serial>/` 段区分，不靠第二个根 —— 少一个根就少一类
//! "两个入口拼出不同地址"的问题。
//!
//! 本地与 http 的差别只在"怎么拿到字节"，其余（选版、校验、落盘、事件）完全共用。

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

const CONFIG_FILE: &str = "config.json";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Config {
    #[serde(default = "default_schema")]
    pub schema: u32,
    /// `local` / `http`
    pub kind: String,
    /// 本地目录或 URL 前缀（它下面要有 `channels/<channel>/`）
    pub base: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    pub channel: String,
}

fn default_schema() -> u32 {
    1
}

impl Config {
    /// 默认源：本仓库的 `data/` 目录（拿到手就能跑，不需要先起服务器）。
    pub fn local_default(root: &Path) -> Self {
        Self {
            schema: 1,
            kind: "local".to_owned(),
            base: root.join("data").to_string_lossy().replace('\\', "/"),
            branch: None,
            channel: "base".to_owned(),
        }
    }

    pub fn is_http(&self) -> bool {
        self.kind == "http"
    }

    /// 人看的一句话（界面顶栏用）。
    pub fn describe(&self) -> String {
        match self.kind.as_str() {
            "http" => format!("{} · 渠道 {}", self.base, self.channel),
            _ => format!("本地 · 渠道 {}", self.channel),
        }
    }

    pub fn validate(&self) -> Result<()> {
        if self.kind != "local" && self.kind != "http" {
            return Err(Error::invalid(format!(
                "源类型只认 local / http，读到 `{}`",
                self.kind
            )));
        }
        if self.base.trim().is_empty() {
            return Err(Error::invalid("源的 base 是空的"));
        }
        if self.channel.trim().is_empty()
            || self.channel.contains('/')
            || self.channel.contains("..")
        {
            return Err(Error::invalid(format!("渠道名不合法：`{}`", self.channel)));
        }
        Ok(())
    }
}

pub fn config_path(root: &Path) -> PathBuf {
    crate::events::run_dir(root).join(CONFIG_FILE)
}

pub fn load_config(root: &Path) -> Result<Config> {
    let path = config_path(root);
    match std::fs::read(&path) {
        Ok(bytes) => {
            let config: Config = serde_json::from_slice(&bytes).map_err(|e| {
                Error::corrupted("源配置读不出来").with_detail(format!("{}：{e}", path.display()))
            })?;
            config.validate()?;
            Ok(config)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Config::local_default(root)),
        Err(e) => Err(Error::io(format!("读不出 {}", path.display())).with_detail(e.to_string())),
    }
}

pub fn save_config(root: &Path, config: &Config) -> Result<()> {
    config.validate()?;
    let text = serde_json::to_string_pretty(config)
        .map_err(|e| Error::io("源配置序列化失败").with_detail(e.to_string()))?;
    crate::publish::write_atomic(&config_path(root), format!("{text}\n").as_bytes())
}

/// 一次取字节的抽象。调用方只给"相对渠道根的路径"。
pub struct Source {
    config: Config,
}

impl Source {
    pub fn new(config: Config) -> Result<Self> {
        config.validate()?;
        Ok(Self { config })
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    pub fn read_rel(&self, rel: &str) -> Result<Vec<u8>> {
        let rel = safe_rel(rel)?;
        if self.config.is_http() {
            let url = format!(
                "{}/channels/{}/{}",
                self.config.base.trim_end_matches('/'),
                self.config.channel,
                rel
            );
            http_get(&url)
        } else {
            let path = Path::new(&self.config.base)
                .join("channels")
                .join(&self.config.channel)
                .join(&rel);
            std::fs::read(&path).map_err(|e| {
                Error::not_found(format!("取不到 {}", path.display())).with_detail(e.to_string())
            })
        }
    }
}

fn safe_rel(rel: &str) -> Result<String> {
    let trimmed = rel.trim_start_matches('/');
    if trimmed.is_empty() {
        return Err(Error::invalid("路径是空的"));
    }
    if trimmed.split('/').any(|seg| seg == ".." || seg.is_empty()) {
        return Err(Error::invalid(format!("路径不合法：`{rel}`")));
    }
    Ok(trimmed.to_owned())
}

fn http_get(url: &str) -> Result<Vec<u8>> {
    let response = ureq::get(url)
        .call()
        .map_err(|e| Error::io(format!("取不到 {url}")).with_detail(e.to_string()))?;
    let mut bytes = Vec::new();
    use std::io::Read;
    response
        .into_reader()
        .read_to_end(&mut bytes)
        .map_err(|e| Error::io(format!("读不完 {url}")).with_detail(e.to_string()))?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_points_at_the_repo_data_dir() {
        let root = Path::new("/tmp/x");
        let c = Config::local_default(root);
        assert_eq!(c.kind, "local");
        assert!(c.base.ends_with("/data"));
        assert_eq!(c.channel, "base");
    }

    #[test]
    fn local_source_reads_under_channels() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir
            .path()
            .join("channels")
            .join("base")
            .join("delivery")
            .join("versions")
            .join("index.json");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, b"{}").unwrap();

        let mut config = Config::local_default(dir.path());
        config.base = dir.path().to_string_lossy().into_owned();
        let source = Source::new(config).unwrap();
        assert_eq!(
            source.read_rel("delivery/versions/index.json").unwrap(),
            b"{}"
        );
    }

    #[test]
    fn path_traversal_is_rejected() {
        for bad in ["../x", "a/../../b", ""] {
            assert!(safe_rel(bad).is_err(), "`{bad}` 应该被拒");
        }
    }

    #[test]
    fn http_config_validates_but_does_not_dial() {
        let c = Config {
            schema: 1,
            kind: "http".into(),
            base: "http://127.0.0.1:8787".into(),
            branch: None,
            channel: "base".into(),
        };
        c.validate().unwrap();
        assert!(c.describe().contains("127.0.0.1"));
    }
}
