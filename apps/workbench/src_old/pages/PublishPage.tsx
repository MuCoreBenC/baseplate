import { useEffect, useRef, useState } from 'react'
import { Check, CircleDashed, Loader2, Rocket } from 'lucide-react'
import { api } from '../api'
import type { PublishResult, State } from '../types'
import { shortTime } from '../types'

const STEPS = ['装配内容', '写快照', '更新选版表', '追加账本', '刷新指针']

type Props = {
  state: State | null
  onDone: (message: string) => void
  onError: (message: string) => void
}

export default function PublishPage({ state, onDone, onError }: Props) {
  const [range, setRange] = useState('')
  const [minClient, setMinClient] = useState('0.1.0')
  const [signature, setSignature] = useState('demo-1')
  const [recommended, setRecommended] = useState(true)
  const [busy, setBusy] = useState(false)
  const [step, setStep] = useState(-1)
  const [result, setResult] = useState<PublishResult | null>(null)
  const timer = useRef<number | null>(null)

  useEffect(() => () => {
    if (timer.current) window.clearInterval(timer.current)
  }, [])

  const run = () => {
    setBusy(true)
    setResult(null)
    setStep(0)
    let i = 0
    timer.current = window.setInterval(() => {
      i += 1
      setStep(Math.min(i, STEPS.length - 1))
    }, 240)

    api
      .publish({ range: range.trim() === '' ? null : range.trim(), recommended, minClient, signature })
      .then((out) => {
        if (timer.current) window.clearInterval(timer.current)
        setStep(STEPS.length)
        setResult(out)
        setBusy(false)
        onDone(
          out.changed
            ? out.rangeOnly
              ? `第 ${out.serial} 版只改了范围（序号不变）`
              : `已发布第 ${out.serial} 版`
            : '内容与范围都没变，什么都没写',
        )
      })
      .catch((e) => {
        if (timer.current) window.clearInterval(timer.current)
        setBusy(false)
        setStep(-1)
        onError(String(e?.message ?? e))
      })
  }

  const latest = state?.versions.find((v) => v.serial === state.latestSerial) ?? null

  return (
    <div className="grid max-w-5xl grid-cols-[minmax(0,1fr)_360px] items-start gap-6">
      <section>
        <h1 className="text-[24px] font-semibold tracking-tight">发布</h1>
        <p className="mt-1 text-[12px] text-muted">
          内容变了才涨号；只改范围不涨号。重复发布同一份内容什么都不写。
        </p>

        <div className="mt-6 space-y-4 rounded-xl border border-line bg-surface p-5 shadow-panel">
          <Field label="适用范围" hint="留空 = 由最低客户端版本推导">
            <input
              value={range}
              onChange={(e) => setRange(e.target.value)}
              spellCheck={false}
              placeholder={latest ? latest.clientVersionRange : '>=0.1.0 <0.2.0'}
              className="num w-full rounded-lg border border-line bg-ink px-3 py-2 text-[12px] focus:border-brand"
            />
          </Field>
          <div className="grid grid-cols-2 gap-4">
            <Field label="最低客户端版本" hint="推导下界用">
              <input
                value={minClient}
                onChange={(e) => setMinClient(e.target.value)}
                spellCheck={false}
                className="num w-full rounded-lg border border-line bg-ink px-3 py-2 text-[12px] focus:border-brand"
              />
            </Field>
            <Field label="结构签名" hint="这一代数据的结构">
              <input
                value={signature}
                onChange={(e) => setSignature(e.target.value)}
                spellCheck={false}
                className="num w-full rounded-lg border border-line bg-ink px-3 py-2 text-[12px] focus:border-brand"
              />
            </Field>
          </div>

          <button
            type="button"
            onClick={() => setRecommended((v) => !v)}
            className="flex w-full items-center justify-between rounded-lg border border-line bg-ink px-3 py-2.5 text-left transition hover:border-brand/40"
          >
            <span>
              <span className="block text-[12px]">推荐更新</span>
              <span className="block text-[10px] text-muted">只影响界面提示，不参与能不能用</span>
            </span>
            <span className={`relative h-5 w-9 rounded-full transition ${recommended ? 'bg-cyan' : 'bg-white/15'}`}>
              <span
                className={`absolute top-0.5 h-4 w-4 rounded-full bg-ink transition-all ${recommended ? 'left-[18px]' : 'left-0.5'}`}
              />
            </span>
          </button>

          <button
            type="button"
            onClick={run}
            disabled={busy}
            className="flex w-full items-center justify-center gap-2 rounded-lg bg-gradient-to-r from-brand to-cyan py-2.5 text-[13px] font-medium text-ink transition hover:brightness-110 disabled:cursor-not-allowed disabled:opacity-60"
          >
            {busy ? <Loader2 size={15} className="animate-spin" /> : <Rocket size={15} />}
            {busy ? '发布中…' : '发布这一版'}
          </button>
        </div>
      </section>

      <aside className="space-y-4">
        <div className="rounded-xl border border-line bg-surface p-5">
          <p className="text-[11px] uppercase tracking-[0.16em] text-muted">流水线</p>
          <ul className="mt-3 space-y-2.5">
            {STEPS.map((label, index) => {
              const done = step > index
              const active = step === index && busy
              return (
                <li key={label} className="flex items-center gap-2.5 text-[12px]">
                  {done ? (
                    <span className="flex h-5 w-5 items-center justify-center rounded-full bg-good/15 text-good">
                      <Check size={11} />
                    </span>
                  ) : active ? (
                    <Loader2 size={18} className="animate-spin text-cyan" />
                  ) : (
                    <CircleDashed size={18} className="text-muted/50" />
                  )}
                  <span className={done ? 'text-text' : active ? 'text-cyan' : 'text-muted'}>{label}</span>
                  {done && <span className="num ml-auto text-[10px] text-muted">ok</span>}
                </li>
              )
            })}
          </ul>
          <p className="mt-3 border-t border-line pt-3 text-[10px] leading-4 text-muted">
            五步是一次事务：任何一步失败整体还原，序号不消耗。
          </p>
        </div>

        {result && (
          <div className="animate-rise rounded-xl border border-line bg-surface p-5">
            <p className="text-[11px] uppercase tracking-[0.16em] text-muted">上一次结果</p>
            <p className="num mt-2 text-[18px] font-semibold">
              第 {result.serial} 版
              {result.rangeOnly && <span className="ml-2 rounded bg-violet/15 px-2 py-0.5 text-[10px] text-violet">只改范围</span>}
              {!result.changed && <span className="ml-2 rounded bg-white/8 px-2 py-0.5 text-[10px] text-muted">无变化</span>}
            </p>
            <dl className="mt-3 space-y-1.5 text-[11px]">
              <Line term="适用范围" value={result.clientVersionRange} />
              <Line term="内容指纹" value={result.revision.slice(0, 12)} />
              <Line term="目录标识" value={result.catalogRevision.slice(0, 12)} />
              <Line term="发布时间" value={shortTime(result.publishedAt)} />
            </dl>
          </div>
        )}

        {latest && (
          <div className="rounded-xl border border-line bg-gradient-to-br from-surface to-surface2 p-5">
            <p className="text-[11px] uppercase tracking-[0.16em] text-muted">云端最新</p>
            <p className="num mt-1 text-[13px]">第 {latest.serial} 版 · {latest.clientVersionRange}</p>
            <p className="mt-1 text-[11px] text-muted">
              发布 {shortTime(latest.publishedAt)} · 生成 {shortTime(latest.generatedAt)}
            </p>
          </div>
        )}
      </aside>
    </div>
  )
}

function Field(props: { label: string; hint: string; children: React.ReactNode }) {
  return (
    <label className="block">
      <span className="flex items-baseline justify-between">
        <span className="text-[11px] uppercase tracking-[0.14em] text-muted">{props.label}</span>
        <span className="text-[10px] text-muted/70">{props.hint}</span>
      </span>
      <span className="mt-1.5 block">{props.children}</span>
    </label>
  )
}

function Line({ term, value }: { term: string; value: string }) {
  return (
    <div className="flex items-center justify-between gap-3">
      <dt className="text-muted">{term}</dt>
      <dd className="num text-text">{value}</dd>
    </div>
  )
}
