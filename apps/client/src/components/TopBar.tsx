import { Check, Cloud, HardDrive, RefreshCw, Settings2 } from 'lucide-react'
import type { State } from '../types'

type Props = {
  state: State | null
  busy: 'check' | 'download' | 'apply' | null
  onCheck: () => void
  onOpenSource: () => void
}

export default function TopBar({ state, busy, onCheck, onOpenSource }: Props) {
  const kind = state?.source.kind === 'http' ? '云端' : '本地'
  const Icon = state?.source.kind === 'http' ? Cloud : HardDrive

  return (
    <header className="fixed inset-x-0 top-0 z-40 border-b border-line bg-card/85 backdrop-blur-xl">
      <div className="mx-auto flex h-16 max-w-[1180px] items-center gap-4 px-8">
        <div className="flex items-center gap-3">
          <div className="flex h-9 w-9 items-center justify-center rounded-xl bg-gradient-to-br from-brand to-cyan text-[15px] font-semibold text-white shadow-card">
            B
          </div>
          <div className="leading-tight">
            <p className="text-[15px] font-semibold tracking-tight text-body">Baseplate</p>
            <p className="text-[11px] text-muted">预设库 · 客户端</p>
          </div>
        </div>

        <div className="ml-2 hidden items-center gap-2 rounded-full border border-line bg-paper px-3 py-1.5 md:flex">
          <Icon size={14} className="text-brand" />
          <span className="text-[12px] font-medium text-body">{kind}</span>
          <span className="text-[11px] text-muted">渠道 {state?.source.channel ?? '—'}</span>
          <span className="h-3 w-px bg-line" />
          <span className="max-w-[220px] truncate text-[11px] text-muted">{state?.source.base ?? ''}</span>
        </div>

        <div className="ml-auto flex items-center gap-2">
          <span className="hidden rounded-full bg-paper px-3 py-1.5 text-[11px] text-muted sm:inline">
            本机 {state?.appVersion ?? '—'}
          </span>
          <button
            type="button"
            onClick={onOpenSource}
            className="flex items-center gap-1.5 rounded-full border border-line bg-card px-3 py-1.5 text-[12px] text-body transition hover:border-brand/40 hover:text-brand"
          >
            <Settings2 size={14} />
            源
          </button>
          <button
            type="button"
            onClick={onCheck}
            disabled={busy === 'check'}
            className="flex items-center gap-1.5 rounded-full bg-ink px-4 py-2 text-[12px] font-medium text-white transition hover:bg-[#1c2534] disabled:cursor-not-allowed disabled:opacity-60"
          >
            <RefreshCw size={14} className={busy === 'check' ? 'animate-spin' : ''} />
            {busy === 'check' ? '检查中' : '检查更新'}
          </button>
          <span className="flex h-8 w-8 items-center justify-center rounded-full bg-good/12 text-good" title="在线">
            <Check size={15} />
          </span>
        </div>
      </div>
    </header>
  )
}
