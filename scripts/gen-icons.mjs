#!/usr/bin/env node
/**
 * 生成两个程序的应用图标（纯 Node，不引依赖）。
 *
 * 图案：深色圆角底 + 蓝青渐变的一条"底座"横杆 + 上方一枚亮点。
 * 只有 `icons/icon.png` 是 Tauri 编译期必须的，其余尺寸给打包用。
 */
import { deflateSync } from 'node:zlib'
import { mkdirSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'

const SIZES = [32, 128, 256, 512]
const TARGETS = ['apps/client/src-tauri/icons', 'apps/workbench/src-tauri/icons']

function crc32(buf) {
  let table = crc32.table
  if (!table) {
    table = crc32.table = new Int32Array(256)
    for (let n = 0; n < 256; n += 1) {
      let c = n
      for (let k = 0; k < 8; k += 1) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1
      table[n] = c
    }
  }
  let crc = -1
  for (const byte of buf) crc = (crc >>> 8) ^ table[(crc ^ byte) & 0xff]
  return (crc ^ -1) >>> 0
}

function chunk(type, data) {
  const len = Buffer.alloc(4)
  len.writeUInt32BE(data.length)
  const body = Buffer.concat([Buffer.from(type, 'ascii'), data])
  const crc = Buffer.alloc(4)
  crc.writeUInt32BE(crc32(body))
  return Buffer.concat([len, body, crc])
}

function mix(a, b, t) {
  return Math.round(a + (b - a) * t)
}

function pixel(size, x, y) {
  const u = x / size
  const v = y / size
  // 圆角：四角按半径 22% 切掉
  const r = 0.22
  const dx = Math.min(Math.abs(u - 0.5), Math.abs(u - 0.5))
  const dy = Math.min(Math.abs(v - 0.5), Math.abs(v - 0.5))
  const cornerX = Math.max(0, dx - (0.5 - r))
  const cornerY = Math.max(0, dy - (0.5 - r))
  const outside = Math.hypot(cornerX, cornerY) > r

  if (outside) return [0, 0, 0, 0]

  // 底：深墨蓝 → 稍亮
  let rgb = [mix(11, 24, v), mix(15, 33, v), mix(23, 45, v)]

  // 底部横杆（0.30 → 0.36 高度，0.22 → 0.78 宽）
  if (v > 0.62 && v < 0.70 && u > 0.22 && u < 0.78) {
    const t = (u - 0.22) / 0.56
    rgb = [mix(59, 34, t), mix(130, 211, t), mix(246, 238, t)]
  }
  // 亮点
  if (Math.hypot(u - 0.5, v - 0.42) < 0.1) {
    rgb = [34, 211, 238]
  }
  return [...rgb, 255]
}

function png(size) {
  const raw = Buffer.alloc(size * (size * 4 + 1))
  let p = 0
  for (let y = 0; y < size; y += 1) {
    raw[p] = 0
    p += 1
    for (let x = 0; x < size; x += 1) {
      const [r, g, b, a] = pixel(size, x, y)
      raw[p] = r
      raw[p + 1] = g
      raw[p + 2] = b
      raw[p + 3] = a
      p += 4
    }
  }
  const ihdr = Buffer.alloc(13)
  ihdr.writeUInt32BE(size, 0)
  ihdr.writeUInt32BE(size, 4)
  ihdr[8] = 8
  ihdr[9] = 6
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk('IHDR', ihdr),
    chunk('IDAT', deflateSync(raw, { level: 9 })),
    chunk('IEND', Buffer.alloc(0)),
  ])
}

for (const target of TARGETS) {
  mkdirSync(target, { recursive: true })
  for (const size of SIZES) {
    writeFileSync(join(target, size === 512 ? 'icon.png' : `${size}x${size}.png`), png(size))
  }
  console.log(`✓ ${target}`)
}
