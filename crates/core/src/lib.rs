//! 预设数据链内核。
//!
//! 这个 crate **不依赖任何界面框架**：发布、下载、版本判断、事件记录全在这里，
//! CLI 与两个 Tauri 程序都只是它的薄壳。于是「CLI 与 GUI 一模一样」不是靠两套代码
//! 保持同步，而是结构上只有一套。
//!
//! # 四个标识各答一件事
//!
//! | 标识 | 回答 | 不回答 |
//! |---|---|---|
//! | `publishSerial` | 第几版预设内容 | 内容变没变、能不能用 |
//! | `contentDigest` | 内容有没有被改写 | 谁新 |
//! | `catalogRevision` | 目录信息（范围 / 结构 / 摘要）有没有变 | 内容变没变 |
//! | `clientVersionRange` | 当前软件能不能消费 | 有没有新版本 |
//!
//! 细节见仓库根的 `docs/ARCHITECTURE.md`。

pub mod catalog;
pub mod digest;
pub mod download;
pub mod error;
pub mod events;
pub mod ledger;
pub mod publish;
pub mod range;
pub mod snapshot;
pub mod source;
pub mod time;
pub mod version;

pub use catalog::{Catalog, CatalogFile, Machine, MachineVersion};
pub use error::{Code, Error, Result};
pub use range::VersionRange;
pub use snapshot::{VersionIndex, VersionRef};
pub use version::Version;
