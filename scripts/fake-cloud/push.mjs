#!/usr/bin/env node
/**
 * 把发布结果推到远端分支。
 *
 * 设计上它**不生成、不改版本、不动账本**：只把已经落在 `data/channels/` 的那一份
 * 提交并推送。发布失败重试时走 `baseplate publish`（内容没变 ⇒ 什么都不写），
 * 推送失败重试走这里 —— 两件事分开，才不会"重试一次就涨一个号"。
 */
import { execFileSync } from 'node:child_process'
import process from 'node:process'

const message = process.argv.slice(2).join(' ').trim() || 'chore(data): 同步发布产物'

function git(args, opts = {}) {
  return execFileSync('git', args, { encoding: 'utf8', stdio: opts.stdio ?? 'pipe' })
}

const status = git(['status', '--porcelain'])
const dirty = status
  .split('\n')
  .map((line) => line.slice(3).trim())
  .filter(Boolean)
if (dirty.length === 0) {
  console.log('没有要推的东西：工作区是干净的')
  process.exit(0)
}

const outside = dirty.filter((path) => !path.startsWith('data/channels/') && !path.startsWith('presets/'))
if (outside.length > 0) {
  console.error('✗ 只推发布产物与源数据，工作区里还有这些改动：')
  for (const path of outside) console.error(`  ${path}`)
  process.exit(1)
}

git(['add', 'data/channels', 'presets'], { stdio: 'inherit' })
git(['commit', '-m', message], { stdio: 'inherit' })
git(['push'], { stdio: 'inherit' })
console.log('✓ 已推送')
