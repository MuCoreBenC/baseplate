import { useState } from 'react'
import { Sparkles } from 'lucide-react'
import type { State } from '../types'
import { shortTime } from '../types'

export default function VersionsPage({ state }: { state: State | null }) {
  const rows = state?.versions ?? []
  const [selected, setSelected] = useState<number | null>(null)
  const current = rows.find((v) => v.serial === selected) ?? rows[0] ?? null

  return (
    <div className="max-w-5xl">
      <h1 className="text-[24px] font-semibold tracking-tight">版本</h1>
      <p className="mt-1 text-[12px] text-muted">
        每一版是一份不可变内容；发布时刻只在第一次定版时写下，改范围不动它。
      </p>

      <div className="mt-6 grid grid-cols-[minmax(0,1fr)_320px] items-start gap-6">
        <ul className="space-y-2">
          {rows.length === 0 && (
            <li className="rounded-xl border border-dashed border-line px-6 py-10 text-center text-[12px] text-muted">
              还没有发布过任何版本
            </li>
          )}
          {rows.map((row) => (
            <li key={row.serial}>
              <button
                type="button"
                onClick={() => setSelected(row.serial)}
                className={`w-full rounded-xl border px-4 py-3 text-left transition ${
                  current?.serial === row.serial
                    ? 'border-brand/50 bg-surface2'
                    : 'border-line bg-surface hover:border-brand/30'
                }`}
              >
                <div className="flex items-center gap-3">
                  <span className="num rounded-md bg-white/6 px-2 py-0.5 text-[11px] text-cyan">第 {row.serial} 版</span>
                  {row.recommended && (
                    <span className="inline-flex items-center gap-1 rounded-full bg-violet/15 px-2 py-0.5 text-[10px] text-violet">
                      <Sparkles size={10} />推荐
                    </span>
                  )}
                  <span className="num ml-auto text-[11px] text-muted">{shortTime(row.publishedAt)}</span>
                </div>
                <p className="num mt-1.5 truncate text-[11px] text-muted">{row.clientVersionRange}</p>
              </button>
            </li>
          ))}
        </ul>

        <aside className="rounded-xl border border-line bg-surface p-5">
          {current ? (
            <>
              <p className="text-[11px] uppercase tracking-[0.16em] text-muted">这一版的四个数</p>
              <p className="num mt-2 text-[20px] font-semibold">第 {current.serial} 版</p>
              <dl className="mt-4 space-y-3 text-[11px]">
                <Row term="内容指纹" value={current.revision} />
                <Row term="目录标识" value={current.catalogRevision} />
                <Row term="适用范围" value={current.clientVersionRange} />
                <Row term="发布时间" value={shortTime(current.publishedAt)} />
                <Row term="生成时间" value={shortTime(current.generatedAt)} />
                <Row term="文件" value={`${current.files} 份`} />
                <Row term="机型" value={current.machines.join('、') || '—'} />
              </dl>
              <p className="mt-4 border-t border-line pt-3 text-[10px] leading-4 text-muted">
                改范围会换掉「目录标识」，但内容指纹与发布时间一分不动。
              </p>
            </>
          ) : (
            <p className="text-[12px] text-muted">还没有版本</p>
          )}
        </aside>
      </div>
    </div>
  )
}

function Row({ term, value }: { term: string; value: string }) {
  return (
    <div>
      <dt className="text-muted">{term}</dt>
      <dd className="num mt-0.5 break-all text-text">{value}</dd>
    </div>
  )
}
