import { useEffect, useMemo, useState } from 'react'
import { AlertTriangle, ArrowRight, CheckCircle2, Loader2 } from 'lucide-react'
import { api } from '../api'
import type { RangePreview, State } from '../types'

type Props = {
  state: State | null
  onDone: (message: string) => void
  onError: (message: string) => void
}

export default function RangePage({ state, onDone, onError }: Props) {
  const latest = state?.versions.find((v) => v.serial === state.latestSerial) ?? null
  const [range, setRange] = useState('')
  const [reason, setReason] = useState('')
  const [preview, setPreview] = useState<RangePreview | null>(null)
  const [busy, setBusy] = useState(false)

  useEffect(() => {
    if (latest) setRange(latest.clientVersionRange)
  }, [latest])

  useEffect(() => {
    if (!range.trim()) {
      setPreview(null)
      return
    }
    const timer = window.setTimeout(() => {
      api.rangePreview(range).then(setPreview).catch((e) => setPreview({ ok: false, error: String(e?.message ?? e) }))
    }, 180)
    return () => window.clearTimeout(timer)
  }, [range])

  const changed = useMemo(() => latest && latest.clientVersionRange !== (preview?.normalized ?? range), [latest, preview, range])
  const canSubmit = Boolean(preview?.ok && reason.trim() && changed)

  const submit = () => {
    if (!latest) return
    setBusy(true)
    api
      .rangeSet(range.trim(), reason.trim())
      .then((out) => {
        setBusy(false)
        setReason('')
        onDone(`第 ${out.serial} 版适用范围已改为 ${out.clientVersionRange}`)
      })
      .catch((e) => {
        setBusy(false)
        onError(String(e?.message ?? e))
      })
  }

  return (
    <div className="max-w-4xl">
      <h1 className="text-[24px] font-semibold tracking-tight">适用范围</h1>
      <p className="mt-1 text-[12px] text-muted">
        改范围不涨号、不改发布时间、不动内容指纹；只换掉「目录标识」，让客户端发现规则变了。
      </p>

      {!latest ? (
        <div className="mt-6 rounded-xl border border-dashed border-line px-6 py-10 text-center text-[12px] text-muted">
          先发布一版再来改范围
        </div>
      ) : (
        <div className="mt-6 grid grid-cols-[minmax(0,1fr)_300px] items-start gap-6">
          <div className="space-y-4 rounded-xl border border-line bg-surface p-5">
            <div className="flex items-center gap-3 rounded-lg bg-ink px-3 py-2.5">
              <span className="num text-[11px] text-muted">第 {latest.serial} 版当前</span>
              <span className="num ml-auto text-[12px] text-text">{latest.clientVersionRange}</span>
            </div>

            <label className="block">
              <span className="text-[11px] uppercase tracking-[0.14em] text-muted">新的范围</span>
              <input
                value={range}
                onChange={(e) => setRange(e.target.value)}
                spellCheck={false}
                placeholder=">=0.1.0 <0.2.0"
                className="num mt-1.5 w-full rounded-lg border border-line bg-ink px-3 py-2.5 text-[13px] focus:border-brand"
              />
            </label>

            <div className="min-h-[42px] rounded-lg border border-line bg-ink px-3 py-2.5 text-[11px]">
              {!range.trim() ? (
                <span className="text-muted">写一条范围，下面会实时校验</span>
              ) : !preview ? (
                <span className="text-muted">校验中…</span>
              ) : preview.ok ? (
                <span className="num flex items-center gap-2 text-good">
                  <CheckCircle2 size={13} />规范化：{preview.normalized}
                </span>
              ) : (
                <span className="num flex items-center gap-2 text-bad">
                  <AlertTriangle size={13} />{preview.error}
                </span>
              )}
            </div>

            <label className="block">
              <span className="text-[11px] uppercase tracking-[0.14em] text-muted">为什么改（必填，进审计）</span>
              <textarea
                value={reason}
                onChange={(e) => setReason(e.target.value)}
                rows={3}
                placeholder="例：0.0.19 的解析器也能读这一代字段，实测通过"
                className="mt-1.5 w-full resize-none rounded-lg border border-line bg-ink px-3 py-2.5 text-[12px] focus:border-brand"
              />
            </label>

            <div className="flex items-center gap-2 rounded-lg border border-warn/25 bg-warn/8 px-3 py-2 text-[11px] text-warn">
              <AlertTriangle size={13} />
              范围缩小可能让正在用这一版的客户端变成「不适用」；它们会回落到更老的一版，不会被锁死。
            </div>

            <button
              type="button"
              onClick={submit}
              disabled={!canSubmit || busy}
              className="flex w-full items-center justify-center gap-2 rounded-lg bg-white/8 py-2.5 text-[13px] font-medium transition hover:bg-white/12 disabled:cursor-not-allowed disabled:opacity-40"
            >
              {busy ? <Loader2 size={14} className="animate-spin" /> : <ArrowRight size={14} />}
              {busy ? '写入中…' : '只改范围'}
            </button>
          </div>

          <aside className="space-y-4">
            <div className="rounded-xl border border-line bg-surface p-5">
              <p className="text-[11px] uppercase tracking-[0.16em] text-muted">改完会发生什么</p>
              <ul className="mt-3 space-y-2 text-[11px] leading-5 text-muted">
                <li className="flex justify-between gap-3">
                  <span>预设序号</span>
                  <span className="num text-text">第 {latest.serial} 版（不变）</span>
                </li>
                <li className="flex justify-between gap-3">
                  <span>内容指纹</span>
                  <span className="num text-text">不变</span>
                </li>
                <li className="flex justify-between gap-3">
                  <span>发布时间</span>
                  <span className="num text-text">不变</span>
                </li>
                <li className="flex justify-between gap-3">
                  <span>目录标识</span>
                  <span className="num text-cyan">会变</span>
                </li>
                <li className="flex justify-between gap-3">
                  <span>审计</span>
                  <span className="text-text">追加一条</span>
                </li>
              </ul>
            </div>
            <div className="rounded-xl border border-line bg-gradient-to-br from-surface to-surface2 p-5 text-[11px] leading-5 text-muted">
              客户端下次检查更新时按「目录标识」发现变化，重新读一遍范围 —— 序号没动也能看见。
            </div>
          </aside>
        </div>
      )}
    </div>
  )
}
