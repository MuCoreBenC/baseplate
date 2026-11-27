import { useCallback, useEffect, useRef, useState } from 'react'
import { api, inTauri } from './api'
import TopBar from './components/TopBar'
import VersionList from './components/VersionList'
import SidePanel from './components/SidePanel'
import SourceDialog from './components/SourceDialog'
import ErrorNote from './components/ErrorNote'
import type { BpEvent, CheckReport, State } from './types'

export default function App() {
  const [state, setState] = useState<State | null>(null)
  const [check, setCheck] = useState<CheckReport | null>(null)
  const [selected, setSelected] = useState<number | null>(null)
  const [progress, setProgress] = useState<{ serial: number; done: number; total: number } | null>(null)
  const [busy, setBusy] = useState<'check' | 'download' | 'apply' | null>(null)
  const [error, setError] = useState<{ message: string; code?: string; detail?: string | null } | null>(null)
  const [toast, setToast] = useState<string | null>(null)
  const [sourceOpen, setSourceOpen] = useState(false)
  const since = useRef(0)

  const refresh = useCallback(() => {
    api
      .state()
      .then((next) => {
        setState(next)
        setSelected((cur) => cur ?? next.adopted?.serial ?? next.latestSerial ?? null)
      })
      .catch((e) => setError({ message: '读不出本机状态', detail: String(e) }))
  }, [])

  useEffect(() => {
    if (!inTauri()) return
    refresh()
    const timer = window.setInterval(() => {
      api
        .events(since.current)
        .then((list) => {
          if (list.length === 0) return
          since.current = list[list.length - 1].seq
          applyEvents(list)
        })
        .catch((e) => console.error('events', e))
    }, 400)
    return () => window.clearInterval(timer)
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [refresh])

  function applyEvents(list: BpEvent[]) {
    for (const event of list) {
      if (event.kind === 'download-start') {
        setProgress({
          serial: Number(event.payload.serial ?? 0),
          done: 0,
          total: Number(event.payload.files ?? 0),
        })
      } else if (event.kind === 'download-progress') {
        setProgress({
          serial: Number(event.payload.serial ?? 0),
          done: Number(event.payload.done ?? 0),
          total: Number(event.payload.total ?? 0),
        })
      } else if (event.kind === 'download-done') {
        setProgress(null)
        setToast(`第 ${event.payload.serial} 版已下载`)
        refresh()
      } else if (event.kind === 'fail') {
        setProgress(null)
        setError({ message: '下载失败', code: String(event.payload.code ?? '') })
      } else if (event.kind === 'publish' || event.kind === 'range-set' || event.kind === 'source-set') {
        refresh()
      }
    }
  }

  const runCheck = () => {
    setBusy('check')
    setError(null)
    api
      .check()
      .then((report) => {
        setCheck(report)
        setToast(report.message)
      })
      .catch((e) => setError({ message: '检查更新失败', code: e?.code, detail: e?.detail ?? String(e) }))
      .finally(() => setBusy(null))
  }

  const runDownload = (serial: number) => {
    setBusy('download')
    setError(null)
    api
      .download(serial)
      .then(() => refresh())
      .catch((e) => {
        setProgress(null)
        setError({ message: '下载失败', code: e?.code, detail: e?.detail ?? String(e) })
      })
      .finally(() => setBusy(null))
  }

  const runApply = () => {
    setBusy('apply')
    setError(null)
    api
      .apply()
      .then((files) => {
        setToast(`已应用（${files} 份文件）`)
        refresh()
      })
      .catch((e) => setError({ message: '应用失败', code: e?.code, detail: e?.detail ?? String(e) }))
      .finally(() => setBusy(null))
  }

  useEffect(() => {
    if (!toast) return
    const timer = window.setTimeout(() => setToast(null), 2600)
    return () => window.clearTimeout(timer)
  }, [toast])

  if (!inTauri()) {
    return (
      <div className="flex min-h-screen items-center justify-center px-8">
        <div className="max-w-md rounded-2xl bg-card p-8 shadow-card">
          <p className="text-lg font-semibold text-body">需要桌面运行时</p>
          <p className="mt-2 text-sm leading-6 text-muted">
            这个界面读的是本机文件与 Tauri 命令。用 <code className="rounded bg-paper px-1">npm run tauri:client</code>{' '}
            启动，或先跑 <code className="rounded bg-paper px-1">npx tauri dev</code>。
          </p>
        </div>
      </div>
    )
  }

  const rows = state?.versions ?? []
  const chosen = rows.find((row) => row.serial === selected) ?? null
  const downloading = progress

  return (
    <div className="min-h-screen bg-paper">
      <TopBar
        state={state}
        busy={busy}
        onCheck={runCheck}
        onOpenSource={() => setSourceOpen(true)}
      />

      <main className="pt-[64px] pb-24">
        <div className="mx-auto max-w-[1180px] px-8">
          <header className="flex items-end justify-between gap-6 pt-10">
            <div>
              <h1 className="text-[26px] font-semibold tracking-tight text-body">预设库</h1>
              <p className="mt-1.5 text-[13px] text-muted">
                只列出适用于当前版本 {state?.appVersion ?? '—'} 的预设；不适用的照样显示，标出来。
              </p>
            </div>
            <div className="text-right">
              <p className="text-[11px] uppercase tracking-[0.14em] text-muted">最近检查</p>
              <p className="num mt-1 text-[13px] text-body">{check ? check.message : '还没检查过'}</p>
            </div>
          </header>

          {error && (
            <ErrorNote
              message={error.message}
              code={error.code}
              detail={error.detail}
              onClose={() => setError(null)}
            />
          )}

          {check && !check.upToDate && check.chosenSerial !== null && (
            <UpdateBanner
              message={check.message}
              serial={check.chosenSerial}
              onDownload={() => runDownload(check.chosenSerial as number)}
              busy={busy === 'download'}
            />
          )}

          <div className="mt-6 grid grid-cols-[minmax(0,1fr)_320px] items-start gap-6">
            <VersionList
              rows={rows}
              adoptedSerial={state?.adopted?.serial ?? null}
              activeSerial={state?.active?.serial ?? null}
              selected={selected}
              progress={downloading}
              busy={busy}
              onSelect={setSelected}
              onDownload={runDownload}
            />
            <SidePanel
              state={state}
              active={chosen}
              onApply={runApply}
              busy={busy === 'apply'}
            />
          </div>
        </div>
      </main>

      <footer className="fixed inset-x-0 bottom-0 border-t border-line bg-card/90 backdrop-blur">
        <div className="mx-auto flex h-12 max-w-[1180px] items-center justify-between px-8 text-[12px] text-muted">
          <span className="truncate">
            {state ? `${state.source.kind === 'http' ? '云端' : '本地'} · 渠道 ${state.source.channel} · ${state.source.base}` : '读取中…'}
          </span>
          <span className="num">{state?.active ? `使用中：第 ${state.active.serial} 版` : '未安装'}</span>
        </div>
      </footer>

      <SourceDialog
        open={sourceOpen}
        config={state?.source ?? null}
        onClose={() => setSourceOpen(false)}
        onSaved={() => {
          setSourceOpen(false)
          setToast('源已切换')
          refresh()
          api.check().then(setCheck).catch(console.error)
        }}
      />

      {toast && (
        <div className="pointer-events-none fixed bottom-20 left-1/2 z-50 -translate-x-1/2 animate-rise rounded-full bg-ink px-4 py-2 text-[12px] text-white shadow-lift">
          {toast}
        </div>
      )}
    </div>
  )
}

function UpdateBanner(props: { message: string; serial: number; onDownload: () => void; busy: boolean }) {
  return (
    <div className="mt-6 flex items-center gap-4 overflow-hidden rounded-xl2 bg-gradient-to-r from-brand via-[#4f8ef7] to-cyan p-4 text-white shadow-lift animate-rise">
      <div className="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl bg-white/15 text-[15px] font-semibold num">
        v{props.serial}
      </div>
      <div className="min-w-0 flex-1">
        <p className="text-[14px] font-medium">{props.message}</p>
        <p className="mt-0.5 text-[12px] text-white/75">下载后先落仓库，点「应用」才写进使用中那一份。</p>
      </div>
      <button
        type="button"
        onClick={props.onDownload}
        disabled={props.busy}
        className="shrink-0 rounded-full bg-white px-4 py-2 text-[13px] font-medium text-ink transition hover:bg-white/90 disabled:cursor-not-allowed disabled:opacity-60"
      >
        {props.busy ? '下载中…' : '下载'}
      </button>
    </div>
  )
}
