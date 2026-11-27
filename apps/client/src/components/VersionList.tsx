import { Box, Download, Layers, ShieldAlert, Sparkles } from 'lucide-react'
import { shortTime } from '../types'
import type { VersionRow } from '../types'

type Props = {
  rows: VersionRow[]
  adoptedSerial: number | null
  activeSerial: number | null
  selected: number | null
  progress: { serial: number; done: number; total: number } | null
  busy: 'check' | 'download' | 'apply' | null
  onSelect: (serial: number) => void
  onDownload: (serial: number) => void
}

export default function VersionList(props: Props) {
  const { rows } = props
  if (rows.length === 0) {
    return (
      <div className="rounded-xl2 border border-dashed border-line bg-card p-10 text-center">
        <p className="text-[14px] font-medium text-body">这个源里还没有版本</p>
        <p className="mt-1 text-[12px] text-muted">
          在工作台发布一版，或把源切到已经发布过的目录。
        </p>
      </div>
    )
  }

  return (
    <ul className="space-y-3">
      {rows.map((row) => (
        <Row key={row.serial} row={row} {...props} />
      ))}
    </ul>
  )
}

function Row({ row, adoptedSerial, activeSerial, selected, progress, busy, onSelect, onDownload }: Props & { row: VersionRow }) {
  const isActive = activeSerial === row.serial
  const isAdopted = adoptedSerial === row.serial
  const isSelected = selected === row.serial
  const downloading = progress?.serial === row.serial
  const pct = downloading && progress!.total > 0 ? Math.round((progress!.done / progress!.total) * 100) : 0

  const status = !row.consumable
    ? { text: '不适用', tone: 'bg-paper text-muted border-line' }
    : isActive
      ? { text: '使用中', tone: 'bg-good/10 text-good border-good/25' }
      : isAdopted
        ? { text: '已下载', tone: 'bg-brand/10 text-brand border-brand/25' }
        : { text: '可下载', tone: 'bg-paper text-muted border-line' }

  return (
    <li
      className={`group relative overflow-hidden rounded-xl2 border bg-card transition-all duration-200 ${
        isSelected ? 'border-brand/40 shadow-card' : 'border-line hover:border-brand/25 hover:shadow-card'
      } ${row.consumable ? '' : 'opacity-[0.72]'}`}
    >
      <button type="button" onClick={() => onSelect(row.serial)} className="w-full px-4 py-4 text-left">
        <div className="flex items-start gap-4">
          <div className="flex h-11 w-11 shrink-0 flex-col items-center justify-center rounded-xl border border-line bg-paper">
            <span className="text-[10px] uppercase tracking-wider text-muted">ver</span>
            <span className="num text-[15px] font-semibold leading-4 text-body">{row.serial}</span>
          </div>

          <div className="min-w-0 flex-1">
            <div className="flex flex-wrap items-center gap-2">
              {row.machines.length > 0 ? (
                row.machines.map((m) => (
                  <span key={m} className="inline-flex items-center gap-1 rounded-full bg-paper px-2 py-0.5 text-[11px] text-body">
                    <Box size={11} className="text-muted" />
                    {m}
                  </span>
                ))
              ) : (
                <span className="inline-flex items-center gap-1 rounded-full bg-paper px-2 py-0.5 text-[11px] text-body">
                  <Layers size={11} className="text-muted" />整套预设
                </span>
              )}
              {row.recommended && (
                <span className="inline-flex items-center gap-1 rounded-full bg-violet/10 px-2 py-0.5 text-[11px] text-violet">
                  <Sparkles size={11} />推荐
                </span>
              )}
              <span className={`inline-flex items-center rounded-full border px-2 py-0.5 text-[11px] ${status.tone}`}>{status.text}</span>
            </div>

            <p className="num mt-2 text-[12px] text-muted">适用 {row.clientVersionRange}</p>

            <div className="mt-2 grid grid-cols-2 gap-x-6 gap-y-1 text-[11px] text-muted sm:grid-cols-4">
              <span>发布 <span className="num text-body">{shortTime(row.publishedAt)}</span></span>
              <span>生成 <span className="num text-body">{shortTime(row.generatedAt)}</span></span>
              <span>文件 <span className="num text-body">{row.files}</span></span>
              <span className="truncate">指纹 <span className="num text-body">{row.revision.slice(0, 8)}</span></span>
            </div>
          </div>

          <div className="flex shrink-0 flex-col items-end gap-2">
            {!row.consumable ? (
              <span className="inline-flex items-center gap-1 rounded-full border border-line px-3 py-1.5 text-[12px] text-muted">
                <ShieldAlert size={13} />本机不适用
              </span>
            ) : isAdopted ? (
              <span className="rounded-full bg-paper px-3 py-1.5 text-[12px] text-body">已下载</span>
            ) : (
              <span
                onClick={(e) => {
                  e.stopPropagation()
                  onDownload(row.serial)
                }}
                className={`inline-flex items-center gap-1.5 rounded-full px-3 py-1.5 text-[12px] font-medium transition ${
                  busy === 'download'
                    ? 'cursor-not-allowed bg-paper text-muted'
                    : 'bg-ink text-white hover:bg-[#1c2534]'
                }`}
              >
                <Download size={13} />下载
              </span>
            )}
          </div>
        </div>

        {downloading && (
          <div className="mt-3">
            <div className="h-1.5 overflow-hidden rounded-full bg-paper">
              <div
                className="h-full rounded-full bg-gradient-to-r from-brand to-cyan transition-all duration-300"
                style={{ width: `${Math.max(4, pct)}%` }}
              />
            </div>
            <p className="num mt-1 text-[11px] text-muted">
              下载中 {progress!.done}/{progress!.total} · {pct}%
            </p>
          </div>
        )}
      </button>
    </li>
  )
}
