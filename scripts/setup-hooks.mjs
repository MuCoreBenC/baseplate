#!/usr/bin/env node
/**
 * 装闸门：把 core.hooksPath 指到版本化的 scripts/hooks。
 *
 * 为什么不是复制进 .git/hooks：复制是单向快照，改了脚本不重跑安装就等于没改，
 * 而且没有任何提示。hooksPath 指向版本目录，改脚本立刻生效。
 */
import { execFileSync } from 'node:child_process'
import { chmodSync, readdirSync } from 'node:fs'
import process from 'node:process'

const HOOKS_DIR = 'scripts/hooks'

function git(args) {
  try {
    return execFileSync('git', args, { encoding: 'utf8' }).trim()
  } catch {
    return null
  }
}

if (!git(['rev-parse', '--git-dir'])) {
  console.error('不是 git 仓库，先 git init')
  process.exit(1)
}

const wrote = git(['config', 'core.hooksPath', HOOKS_DIR])
if (wrote === null && git(['config', '--get', 'core.hooksPath']) !== HOOKS_DIR) {
  console.error('写 core.hooksPath 失败')
  process.exit(1)
}

for (const name of readdirSync(HOOKS_DIR)) {
  if (name.startsWith('_')) continue
  chmodSync(`${HOOKS_DIR}/${name}`, 0o755)
}

const actual = git(['config', '--get', 'core.hooksPath'])
console.log(`✓ core.hooksPath = ${actual}`)
console.log('  已生效的闸：pre-commit（分支 / 密钥 / 大文件）· pre-push（fmt / clippy / test）')
