# Baseplate

预设数据链的**地基仓库**：一套内核，三个入口 —— 工作台（Tauri）、客户端（Tauri）、命令行（CLI）。

这里只做"预设怎么发、怎么收、怎么判断能不能用"，不含切片器后处理、不含图片标注。
目的是把版本模型、发布事务、消费判定、事件流先跑通，再搬回真正的产品仓库。

## 三句话说明设计

1. **一个序号只绑一份不可变的预设内容。** 内容变了才 +1，改后的文件不许覆盖旧号。
2. **适用范围是唯一的兼容真值。** 机器按结构推导、人可以修正；改范围不涨号、不改发布时间。
3. **目录信息有自己的指纹。** 范围变了 `catalogRevision` 就变，客户端照样能发现。

## 四个数各答一件事

| 数 | 回答 | 不回答 |
|---|---|---|
| `publishSerial` | 第几版预设内容 | 内容变没变、能不能用 |
| `contentDigest` | 内容有没有被改写 | 谁新 |
| `catalogRevision` | 目录信息（范围 / 结构 / 摘要）有没有变 | 内容变没变 |
| `clientVersionRange` | 当前软件能不能消费 | 有没有新版本 |

## 快速开始

```bash
# 依赖
npm install
cargo build -p bp-cli

# 初始化（建 data/ 与默认本地源）
./target/debug/baseplate init

# 发布第一版（内容来自 presets/library/）
./target/debug/baseplate publish --range ">=0.1.0 <0.2.0"

# 客户端：检查 → 下载 → 应用
./target/debug/baseplate check
./target/debug/baseplate download
./target/debug/baseplate apply

# 起本地云端（另一个终端）
./target/debug/baseplate serve --port 8787
./target/debug/baseplate source set --kind http --base http://127.0.0.1:8787 --channel base
```

两个窗口：

```bash
npm run tauri:client      # 客户端
npm run tauri:workbench   # 工作台
```

完整演练（36 条断言，从空仓库跑到回落 / 篡改 / HTTP 源）：

```bash
node scripts/e2e.mjs
```

## 目录

```text
crates/core     内核：目录 / 范围 / 快照 / 账本 / 下载 / 更新 / 事件（零 Tauri 依赖）
crates/cli      命令行入口（与两个窗口同一内核）
apps/client     Tauri 客户端
apps/workbench  Tauri 工作台
presets/        预设源（改它内容才会变）
public/assets   A 类资产（图标 / 模型 / 图）
data/channels   交付树（可被静态服务器直接对外服务）
run/            本机状态与事件流（不进库）
scripts/        假云端推送 / 闸门 / 图标 / 端到端演练
```

设计细节见 [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md)，日常操作见 [`docs/WORKFLOW.md`](docs/WORKFLOW.md)。
