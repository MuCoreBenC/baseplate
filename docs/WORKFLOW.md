# 日常操作

两条路：**命令行**与**窗口**。它们做的是同一件事 —— 同一个内核、同一份状态、同一串事件。

## 0. 准备

```bash
npm install
cargo build -p bp-cli          # 产出 ./target/debug/baseplate
node scripts/setup-hooks.mjs   # 装提交闸
```

`bp` 指 `./target/debug/baseplate`。

## 1. 发布一版

### 命令行

```bash
bp init                                                  # 建 data/ 与默认本地源
bp publish --range ">=0.1.0 <0.2.0" --recommend          # 指定范围
bp publish --min-client 0.1.0                            # 或只给最低版本，范围自动推导
bp versions                                              # 看每一版
bp verify                                                # 快照 / 选版表 / 账本是否自洽
```

### 窗口

工作台 → 发布：填范围（可留空按最低版本推导）、打开"推荐更新"、点发布。
右侧流水线显示五步；失败时整步变红，序号不消耗。

## 2. 只改范围（不涨号）

### 命令行

```bash
bp range --set ">=0.2.0 <0.3.0" --reason "0.2.0 的解析器才认新字段"
```

### 窗口

工作台 → 范围：输入新范围，下面实时回显规范化结果与错误；原因必填；提交前有一句
"范围缩小可能让客户端变成不适用"的提醒。

改完：序号、内容指纹、发布时间都不动；`catalogRevision` 变；审计多一条。

## 3. 客户端收

### 命令行

```bash
bp check      --app-version 0.1.0     # 不改状态，只看
bp download   --app-version 0.1.0     # 下载并接受那一版
bp apply      --app-version 0.1.0     # 写进 active/
bp status                             # 源 / 已下载 / 已安装 / 正在下载
bp events --since 0                   # 事件流（窗口读的就是它）
```

### 窗口

客户端 → 检查更新 → 横幅出现"有新版" → 下载（行内进度）→ 应用。
行上"不适用"的版本整行降透明度，按钮不可点。

**CLI 与窗口双向可见**：`bp download` 执行时，窗口里的进度条自己会动；
在窗口里点下载，`bp status` 里也看得到同一条。

## 4. 切换源

```bash
# 本地目录
bp source set --kind local --base "$PWD/data" --channel base

# 静态服务器
bp serve --port 8787 &
bp source set --kind http --base http://127.0.0.1:8787 --channel base

# 之后照常 check / download
```

窗口里：顶栏「源」→ 类型 / 地址 / 渠道 → 保存并重连。

## 5. 推到真 git 远端

```bash
git remote add origin <url>
node scripts/fake-cloud/push.mjs "chore(data): 同步第 3 版"
```

推送只带 `data/channels/` 与 `presets/`，其他改动会被拦下。
发布失败重试 → `bp publish`（内容没变就什么都不写）；推送失败重试 → 再跑一次 push。
两件事分开，才不会"重试一次涨一个号"。

## 6. 演练与闸门

```bash
node scripts/e2e.mjs                                   # 36 条端到端断言
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test -p bp-core
npm run build                                          # 两个前端 tsc -b + vite build
```

## 7. 出问题时先看哪里

| 现象 | 看 |
|---|---|
| 客户端说"没有适用于当前版本的预设" | `bp versions` 的范围是不是都不含本机版本 |
| 客户端回落到旧版 | 正常行为：新版范围不含它，旧版仍可用 |
| `VERSION_TAMPERED` | 快照里的文件被改过；`bp verify` 会点名是第几版 |
| `VERSION_CONFLICT` | 同一个号出现两份内容 —— 换号重发，别覆盖 |
| 窗口看不到 CLI 的动作 | 看 `run/events.jsonl` 有没有新行；两端读的是同一个仓库根 |
