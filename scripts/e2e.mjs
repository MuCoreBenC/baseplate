#!/usr/bin/env node
/**
 * 端到端演练：从空仓库跑完整条数据链，每一步都断言。
 *
 * 跑法：`node scripts/e2e.mjs`
 *
 * 它验的是**行为**，不是"文件存在"：
 * 序号该不该涨、发布时间该不该动、范围外能不能装、篡改能不能拦住 ——
 * 任何一条不对就退出码 2。
 *
 * 演练结束会把交付树留在一个适合演示的状态（两版，第二版推荐）。
 */
import { execFileSync } from 'node:child_process'
import { existsSync, readFileSync, rmSync, writeFileSync, appendFileSync } from 'node:fs'
import { join } from 'node:path'
import process from 'node:process'

const ROOT = process.cwd()
const BP = join(ROOT, 'target/debug/baseplate')
const DATA = join(ROOT, 'data')
const RUN = join(ROOT, 'run')

let passed = 0
const failures = []

function sh(args, expectFail = false) {
  try {
    const out = execFileSync(BP, args, { encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] })
    if (expectFail) throw new Error(`本该失败却成功了：${args.join(' ')}`)
    return JSON.parse(out.trim().split('\n').pop())
  } catch (e) {
    if (!expectFail) throw e
    const text = String(e.stdout ?? '')
    const line = text.trim().split('\n').pop()
    return JSON.parse(line)
  }
}

function check(name, condition, detail = '') {
  if (condition) {
    passed += 1
    console.log(`  ✓ ${name}`)
  } else {
    failures.push(`${name}${detail ? `：${detail}` : ''}`)
    console.log(`  ✗ ${name}${detail ? `：${detail}` : ''}`)
  }
}

function eq(name, actual, expected) {
  check(name, JSON.stringify(actual) === JSON.stringify(expected), `实测 ${JSON.stringify(actual)}，应为 ${JSON.stringify(expected)}`)
}

function events() {
  const path = join(RUN, 'events.jsonl')
  if (!existsSync(path)) return []
  return readFileSync(path, 'utf8')
    .split('\n')
    .filter(Boolean)
    .map((line) => JSON.parse(line))
}

console.log('== 准备：清空交付树与客户端状态 ==')
rmSync(DATA, { recursive: true, force: true })
rmSync(RUN, { recursive: true, force: true })

/* 演练会改一份预设；先把上次留下的标记行抹掉，保证每次从同一份源开始 */
const sourcePreset = join(ROOT, 'presets/library/a1-standard.toml')
const cleanSource = readFileSync(sourcePreset, 'utf8')
  .split('\n')
  .filter((line) => !line.startsWith('# e2e:'))
  .join('\n')
  .replace(/\n+$/, '\n')
writeFileSync(sourcePreset, cleanSource)
execFileSync('cargo', ['build', '-q', '-p', 'bp-cli', '-p', 'baseplate-workbench'], { cwd: ROOT, stdio: 'inherit' })

console.log('\n== 1) 初始化并发布第 1 版 ==')
const init = sh(['init'])
check('init 成功', init.ok === true)
const first = sh(['publish', '--range', '>=0.1.0 <0.2.0'])
eq('第 1 版', first.serial, 1)
check('涨了内容指纹', first.revision.length === 16, first.revision)

console.log('\n== 2) 客户端检查 / 下载 / 应用 ==')
const check1 = sh(['check', '--app-version', '0.1.0'])
eq('检查选中第 1 版', check1.chosenSerial, 1)
const dl = sh(['download', '--app-version', '0.1.0'])
eq('下载第 1 版', dl.serial, 1)
const apply1 = sh(['apply', '--app-version', '0.1.0'])
check('应用写了文件', apply1.files > 0, String(apply1.files))

const eventList = events()
const kinds = eventList.map((e) => e.kind)
check('事件里有下载开始', kinds.includes('download-start'))
check('事件里有逐份进度', kinds.filter((k) => k === 'download-progress').length >= 2)
check('事件里有下载完成', kinds.includes('download-done'))
check('事件都记了 actor=cli', eventList.filter((e) => e.actor !== 'cli').length === 0)

console.log('\n== 3) 重复发布同一份内容：什么都不写 ==')
const again = sh(['publish', '--range', '>=0.1.0 <0.2.0'])
eq('序号不变', again.serial, 1)
check('changed=false', again.changed === false, String(again.changed))
const skip = readFileSync(join(DATA, 'channels/base/delivery/versions/index.json'), 'utf8')
check('选版表里只有一版', JSON.parse(skip).versions.length === 1)

console.log('\n== 4) 改内容再发布：涨号，发布时间更新 ==')
/* 等一秒：发布时间是秒级，同一秒内两次发布会看不出"前进" */
await new Promise((resolve) => setTimeout(resolve, 1100))
appendFileSync(sourcePreset, '\n# e2e: 调了一个参数\n')
const second = sh(['publish', '--range', '>=0.1.0 <0.2.0', '--recommend'])
eq('涨到第 2 版', second.serial, 2)
check('内容指纹变了', second.revision !== first.revision)
check('发布时间前进了', second.publishedAt > first.publishedAt, `${first.publishedAt} → ${second.publishedAt}`)

console.log('\n== 5) 0.1.0 升到第 2 版（此时范围还含它）==')
const upgrade = sh(['check', '--app-version', '0.1.0'])
eq('0.1.0 看到第 2 版', upgrade.chosenSerial, 2)
const dlUp = sh(['download', '--app-version', '0.1.0'])
eq('0.1.0 下载第 2 版', dlUp.serial, 2)

console.log('\n== 6) 只改范围：序号 / 内容指纹 / 发布时间都不动 ==')
const before = sh(['versions']).versions.find((v) => v.serial === 2)
const ranged = sh(['range', '--set', '>=0.2.0 <0.3.0', '--reason', 'e2e：0.2.0 的解析器才认新字段'])
eq('序号不变', ranged.serial, 2)
eq('发布时间不变', ranged.publishedAt, before.publishedAt)
check('目录标识变了', ranged.catalogRevision !== before.catalogRevision)
const audit = JSON.parse(readFileSync(join(DATA, 'channels/base/delivery/range-audit.json'), 'utf8'))
eq('审计记了一条', audit.length, 1)
eq('审计记了旧范围', audit[0].from, '>=0.1.0 <0.2.0')

console.log('\n== 7) 范围缩小后：0.1.0 回落到第 1 版，0.2.5 取第 2 版 ==')
const fallback = sh(['check', '--app-version', '0.1.0'])
eq('0.1.0 选第 1 版', fallback.chosenSerial, 1)
eq('0.1.0 本机仍是第 2 版', fallback.localSerial, 2)
check('回落不是「新版」', fallback.message.includes('回落'), fallback.message)
const older = sh(['download', '--app-version', '0.1.0'])
eq('0.1.0 下载到第 1 版', older.serial, 1)
const blocked = sh(['apply', '--app-version', '0.2.5'], true)
eq('0.2.5 装第 1 版被拦', blocked.code, 'OUT_OF_RANGE')
const newer = sh(['check', '--app-version', '0.2.5'])
eq('0.2.5 选第 2 版', newer.chosenSerial, 2)
const dl2 = sh(['download', '--app-version', '0.2.5'])
eq('0.2.5 下载第 2 版', dl2.serial, 2)
const apply2 = sh(['apply', '--app-version', '0.2.5'])
check('0.2.5 能装', apply2.files > 0)

console.log('\n== 8) 篡改已发布内容：拦住，且不写账本 ==')
const target = join(DATA, 'channels/base/delivery/versions/2/presets/a1-standard.toml')
const original = readFileSync(target)
writeFileSync(target, `${original}\n# 偷改\n`)
const badVerify = sh(['verify'], true)
check('verify 报不一致', badVerify.ok === false && badVerify.problems.length === 1, JSON.stringify(badVerify.problems))
const badDownload = sh(['download', '--serial', '2', '--app-version', '0.2.5'], true)
eq('下载同一版被拦', badDownload.code, 'VERSION_TAMPERED')
writeFileSync(target, original)
eq('还原后 verify 通过', sh(['verify']).ok, true)

console.log('\n== 9) 静态服务器：同一套消费代码 ==')
const { spawn } = await import('node:child_process')
const port = 8800 + Math.floor(Math.random() * 100)
const server = spawn(BP, ['serve', '--port', String(port)], { stdio: 'ignore' })
await new Promise((resolve) => setTimeout(resolve, 700))
sh(['source', 'set', '--kind', 'http', '--base', `http://127.0.0.1:${port}`, '--channel', 'base'])
const viaHttp = sh(['check', '--app-version', '0.2.5'])
eq('HTTP 源也能选版', viaHttp.chosenSerial, 2)
sh(['source', 'set', '--kind', 'local', '--base', join(ROOT, 'data'), '--channel', 'base'])
server.kill()

console.log('\n== 10) 切回本地并留一个可演示的状态 ==')
sh(['range', '--set', '>=0.1.0 <0.3.0', '--reason', 'e2e：复查后确认 0.1.0 也能读，扩回'])
const final = sh(['versions'])
eq('最终仍是两版', final.count, 2)

console.log('\n== 11) 工作台链路：生成 → 固定 → 客户端可见 ==')
const WB = join(ROOT, 'target/debug/baseplate-workbench')
function wb(args) {
  const out = execFileSync(WB, args, { encoding: 'utf8', cwd: ROOT })
  return JSON.parse(out.trim().split('\n').pop())
}
const gen1 = wb(['generate'])
check('生成写进暂存区', gen1.files.length > 0, `${gen1.files.length} 份`)
check('首次生成有变化', gen1.changed === true)
const gen2 = wb(['generate'])
check('再生成是空转', gen2.changed === false && gen2.files.every((f) => f.state === 'unchanged'))
const fixed = wb(['finalize', '--range', '>=0.1.0 <0.4.0', '--recommend'])
eq('固定成第 3 版', fixed.serial, 3)
check('固定给了发布时间', Boolean(fixed.publishedAt))
const seen = sh(['check', '--app-version', '0.1.0'])
eq('客户端看见第 3 版', seen.chosenSerial, 3)
const fetched = sh(['download', '--app-version', '0.1.0'])
eq('客户端能下载第 3 版', fetched.serial, 3)
const again2 = wb(['finalize', '--range', '>=0.1.0 <0.4.0', '--recommend'])
eq('同内容同范围再固定不涨号', again2.serial, 3)
check('再固定什么都不写', again2.changed === false)

console.log('\n----------------------------------------')
if (failures.length === 0) {
  console.log(`✓ 全部通过：${passed} 条`)
  process.exit(0)
}
console.log(`✗ ${failures.length} 条失败（通过 ${passed} 条）`)
for (const f of failures) console.log(`  - ${f}`)
process.exit(2)
