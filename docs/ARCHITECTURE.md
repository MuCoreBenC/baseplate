# 架构

## 一、为什么要拆成四个数

早期把"预设版本"当成一个数，它同时要回答：这是第几版、内容变没变、能不能用、目录有没有变。
四个问题互相打架：

- 只改了适用范围，内容一字未动 —— 涨号会造出一份内容完全相同的下一版；
- 不涨号，客户端又发现不了"规则变了"；
- 拿内容指纹兼职"目录变没变"，改范围就永远没人知道。

所以拆成四个，各答一件事：

| 数 | 存在哪 | 谁写 | 谁读 |
|---|---|---|---|
| `publishSerial` | 目录 + 账本 + 选版表 | 发布事务 | 客户端（第几版） |
| `contentDigest` | 账本 | 发布事务 | 校验 / 同步（有没有被改写） |
| `catalogRevision` | 目录 + 选版表 | 目录收口时派生 | 客户端（目录变没变） |
| `clientVersionRange` | 目录 + 选版表 | 发布 / 改范围 | 客户端（能不能用） |

`revision`（内容指纹）与 `catalogRevision`（目录信息指纹）都在 `Catalog::finalize` 一处派生：

```text
revision          = hash(machines + assets + files[path, sha, size])
catalogRevision   = hash(revision + structureSignature + clientVersionRange + schema + channel)
```

## 二、七种操作

| 操作 | 序号 | 内容指纹 | 适用范围 | 发布时间 |
|---|---|---|---|---|
| 软件升级，预设没变 | 不变 | 不变 | 不变 | 不变 |
| 预设内容改变 | +1 | 改变 | 重新判断 | 新时间 |
| 只修正适用范围 | 不变 | 不变 | 改变 | 不变 |
| 内容和范围都变 | +1 | 改变 | 重新判断 | 新时间 |
| 重复发布相同内容与范围 | 不变 | 不变 | 不变 | 不变 |
| 篡改已发布内容 | 拒绝 | 不匹配 | 不许绕过 | 不变 |
| 只改审计备注 | 不变 | 不变 | 不变 | 不变 |

"重复发布"这一行靠**先算后写**实现：先把源装配到暂存目录、算出内容摘要，与账本最后一条比对；
一样就直接返回 `changed=false`，一个字节都不写。

## 三、交付树

```text
data/channels/<channel>/
├── assets/                                  # A 类，各版本共享
└── delivery/
    ├── catalog.json / source.json / manifest.json   # latest 指针（老客户端照旧读）
    ├── preset-versions.json                 # 账本：serial + contentDigest + publishedAt
    ├── range-audit.json                     # 改范围审计（只追加，不参与裁决）
    └── versions/
        ├── index.json                       # 选版表
        └── <serial>/
            ├── catalog.json
            └── mkp/presets/*.toml
```

- **只有一个解析根**：客户端把 `catalog.path` 拼在渠道根后面。A 类是 `assets/…`，
  B 类是 `delivery/versions/<serial>/mkp/presets/…` —— 版本段在路径里，不引入第二个根。
- 快照直接复制，不跨版本去重：不可变性优先。单版几百 KB。

## 四、选版

`versions/index.json` 是唯一入口：

```json
{ "schema": 1, "channel": "base",
  "versions": [
    { "serial": 2, "clientVersionRange": ">=0.2.0 <0.3.0",
      "catalogRevision": "…", "revision": "…",
      "generatedAt": "…", "publishedAt": "…", "recommended": true,
      "path": "versions/2" } ] }
```

客户端：过滤出"本机版本落在范围内"的条目 → 取 `serial` 最大的一条 → 读该目录下的 `catalog.json`。
没有命中就如实报"没有适用于当前版本的预设"，**不回落到范围外版本**。

这一条同时解决了"范围缩小把客户端锁死"：它能回到更老的一版，而不是无路可走。

## 五、两个事务

### 5.1 发布

```text
源 → 暂存目录（只算，不写交付树）
算 contentDigest，与账本最后一条比：
  同内容 + 同范围 + 同推荐  ⇒ 什么都不写（changed=false）
  不同内容                  ⇒ 新号
  同内容 + 不同范围          ⇒ 沿用旧号，只改范围（记审计）
写盘：快照 → 渠道根指针 → 选版表 → 账本
任何一步失败 ⇒ 按写前字节整体还原，序号不消耗
```

账本在**最后**写：它写成功 = 这一代整代落地。写之前的任何失败都不会留下"账本记了、内容没写"。

### 5.2 改范围

```text
读最新一版快照目录
只改 clientVersionRange → 重新派生 catalogRevision
校验：内容摘要必须与账本一致（改范围不能当篡改的遮羞布）
写：该版 catalog.json + 渠道根 catalog.json + 选版表 + 追加审计
不动：serial / contentDigest / publishedAt
```

## 六、CLI 与窗口的对等

单一真值全在文件里：

```text
run/config.json          源配置
run/events.jsonl         事件（只追加，带 seq）
run/events.seq           下一个序号
run/client/store/<sha>   按内容寻址的文件
run/client/adopted.json  已下载并接受的那一版
run/client/active/…      真正装好的一份
```

- CLI 干活时写事件；窗口每 400ms 增量读，于是"CLI 下载 → 窗口进度条动"自然成立。
- 窗口干活也写同一份事件；CLI `status` / `events` 看得到。
- 两边都不缓存业务状态：命令开始读盘、结束落盘。窗口没开，CLI 照常工作。

事件是**通知**，不是真值。真值永远在文件里，窗口重启后照样读得出正确状态。

## 七、范围语法

```text
range    = interval ( "||" interval )*
interval = bound { bound }
bound    = ">=" version | "<" version
```

- 下界闭、上界开；
- 一个区间里两个下界或两个上界 ⇒ 报错（那多半是想写并集）；
- 规范化输出按书写顺序、单空格；写盘只有一种形状；
- `minClientVersion` 由范围的最小下界派生，只给老读者看，不参与裁决。

## 八、错误码

| 码 | 含义 | 谁出 |
|---|---|---|
| `NOT_FOUND` | 文件 / 版本不存在 | 各层 |
| `INVALID` | 入参或范围写错 | 解析 |
| `VERSION_CONFLICT` | 同一序号两份内容 | 账本追加 |
| `VERSION_TAMPERED` | 已发布内容被改写 | 校验 / 下载 / 改范围 |
| `OUT_OF_RANGE` | 当前客户端不在适用范围 | 消费判定 |
| `CORRUPTED` | 文件读得出来但结构不对 | 目录 / 选版表 / 账本 |
| `IO` | 磁盘 / 网络 | 各层 |

退出码：`0` 成功 · `1` 一般失败 · `2` 冲突或篡改。
