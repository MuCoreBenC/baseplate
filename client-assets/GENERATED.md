# 这是生成目录，别手改

`client-assets/` 是**客户端随包资产的交付结果**，由 `tools/assets/sync.mjs` 从
`presets/assets.toml` 的 `delivery = 'bundled'` 条目对账产出 —— 每次构建自动跑一遍，
目标文件本身就是状态（比 SHA 决定写不写、删不删）。

- 改内容请改源头：`presets/assets/**`（工作台或直接编辑）
- 换交付档位请改登记：`presets/assets.toml` 的 `delivery`
- **删掉整个目录是安全的** —— 下一次构建会重新生成
- 这个目录不入库（`.gitignore` 里有一条）

这里唯一的文件是给读的人看的，程序只读 `manifest.json` 与 `assets/**`。
