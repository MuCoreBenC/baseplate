import { useCallback, useEffect, useState } from 'react'
import { Boxes, GitBranch, History, Radio, Rocket, Settings2, SlidersHorizontal } from 'lucide-react'
import { api, inTauri } from './api'
import PublishPage from './pages/PublishPage'
import VersionsPage from './pages/VersionsPage'
import RangePage from './pages/RangePage'
import type { State } from './types'
import { shortTime } from './types'

type Tab = 'publish' | 'versions' | 'range' | 'audit' | 'settings'

const NAV: { id: Tab; label: string; icon: typeof Rocket }[] = [
  { id: 'publish', label: '发布', icon: Rocket },
  { id: 'versions', label: '版本', icon: Boxes },
  { id: 'range', label: '范围', icon: SlidersHorizontal },
  { id: 'audit', label: '审计', icon: History },
  { id: 'settings', label: '设置', icon: Settings2 },
]

export default function App() {
  const [tab, setTab] = useState<Tab>('publish')
  const [state, setState] = useState<State | null>(null)
  const [toast, setToast] = useState<string | null>(null)
  const [error, setError] = useState<string | null>(null)

  const refresh = useCallback(() => {
    api
      .state()
      .then(setState)
      .catch((e) => setError(String(e?.message ?? e)))
  }, [])

  useEffect(() => {
    if (!inTauri()) return
    refresh()
    const timer = window.setInterval(refresh, 3000)
    return () => window.clearInterval(timer)
  }, [refresh])

  useEffect(() => {
    if (!toast) return
    const timer = window.setTimeout(() => setToast(null), 2600)
    return () => window.clearTimeout(timer)
  }, [toast])

  if (!inTauri()) {
    return (
      <div className="flex min-h-screen items-center justify-center px-8">
        <div className="max-w-md rounded-2xl border border-line bg-surface p-8">
          <p className="text-lg font-semibold">需要桌面运行时</p>
          <p className="mt-2 text-sm leading-6 text-muted">
            用 <code className="rounded bg-ink px-1 text-cyan">npm run tauri:workbench</code> 启动。
          </p>
        </div>
      </div>
    )
  }

  const latest = state?.versions.find((v) => v.serial === state.latestSerial) ?? null

  return (
    <div className="min-h-screen bg-ink text-text">
      <aside className="fixed inset-y-0 left-0 z-30 flex w-[220px] flex-col border-r border-line bg-surface/80 backdrop-blur">
        <div className="flex items-center gap-3 px-5 py-5">
          <div className="flex h-9 w-9 items-center justify-center rounded-xl bg-gradient-to-br from-brand to-cyan text-[15px] font-semibold text-ink">
            B
          </div>
          <div className="leading-tight">
            <p className="text-[14px] font-semibold">Baseplate</p>
            <p className="text-[10px] uppercase tracking-[0.16em] text-muted">工作台</p>
          </div>
        </div>

        <nav className="mt-2 flex-1 space-y-1 px-3">
          {NAV.map((item) => {
            const Icon = item.icon
            const active = tab === item.id
            return (
              <button
                key={item.id}
                type="button"
                onClick={() => setTab(item.id)}
                className={`flex w-full items-center gap-2.5 rounded-lg px-3 py-2 text-[13px] transition ${
                  active ? 'bg-white/6 text-text' : 'text-muted hover:bg-white/4 hover:text-text'
                }`}
              >
                <Icon size={15} className={active ? 'text-cyan' : ''} />
                {item.label}
                {active && <span className="ml-auto h-1.5 w-1.5 rounded-full bg-cyan" />}
              </button>
            )
          })}
        </nav>

        <div className="border-t border-line px-5 py-4">
          <p className="text-[10px] uppercase tracking-[0.16em] text-muted">当前渠道</p>
          <p className="num mt-1 text-[12px]">{state?.source.channel ?? '—'}</p>
          <p className="mt-2 flex items-center gap-1.5 text-[10px] text-muted">
            <Radio size={10} className="text-good" />
            {state ? (state.source.kind === 'http' ? '静态服务器' : '本地目录') : '读取中'}
          </p>
        </div>
      </aside>

      <div className="ml-[220px]">
        <header className="sticky top-0 z-20 flex h-16 items-center gap-4 border-b border-line bg-ink/85 px-8 backdrop-blur">
          <div className="min-w-0">
            <p className="truncate text-[12px] text-muted">仓库</p>
            <p className="num truncate text-[12px] text-text">{state?.repoRoot ?? '—'}</p>
          </div>
          <div className="ml-auto flex items-center gap-3">
            <span className="hidden items-center gap-1.5 rounded-full border border-line px-3 py-1.5 text-[11px] text-muted md:flex">
              <GitBranch size={12} />
              {state?.source.kind === 'http' ? state.source.base : '本地源'}
            </span>
            <span className="rounded-full bg-white/6 px-3 py-1.5 text-[11px] text-text">
              最新 {state?.latestSerial ? `第 ${state.latestSerial} 版` : '还没发布'}
            </span>
            <button
              type="button"
              onClick={() => setTab('publish')}
              className="flex items-center gap-1.5 rounded-full bg-gradient-to-r from-brand to-cyan px-4 py-2 text-[12px] font-medium text-ink transition hover:brightness-110"
            >
              <Rocket size={13} />
              发布
            </button>
          </div>
        </header>

        <main className="px-8 py-7">
          {error && (
            <div className="mb-5 rounded-xl border border-bad/30 bg-bad/10 px-4 py-3 text-[12px] text-bad">
              {error}
              <button type="button" onClick={() => setError(null)} className="ml-3 underline">
                知道了
              </button>
            </div>
          )}

          {tab === 'publish' && (
            <PublishPage
              state={state}
              onDone={(message) => {
                setToast(message)
                refresh()
              }}
              onError={setError}
            />
          )}
          {tab === 'versions' && <VersionsPage state={state} />}
          {tab === 'range' && (
            <RangePage
              state={state}
              onDone={(message) => {
                setToast(message)
                refresh()
              }}
              onError={setError}
            />
          )}
          {tab === 'audit' && <AuditTab state={state} />}
          {tab === 'settings' && <SettingsTab state={state} onSaved={refresh} onError={setError} />}
        </main>
      </div>

      {toast && (
        <div className="pointer-events-none fixed bottom-8 left-1/2 z-50 -translate-x-1/2 animate-rise rounded-full border border-white/10 bg-surface2 px-4 py-2 text-[12px] text-text shadow-panel">
          {toast}
        </div>
      )}

      {latest && tab === 'publish' && (
        <div className="pointer-events-none fixed bottom-4 right-6 text-[10px] text-muted">
          最新一版发布于 {shortTime(latest.publishedAt)}
        </div>
      )}
    </div>
  )
}

function AuditTab({ state }: { state: State | null }) {
  const records = state?.audit ?? []
  return (
    <section className="max-w-4xl">
      <Header title="审计" note="改范围的记录只追加，不参与裁决" />
      {records.length === 0 ? (
        <Empty text="还没有改过适用范围" />
      ) : (
        <ul className="mt-6 space-y-3">
          {records
            .slice()
            .reverse()
            .map((r, i) => (
              <li key={i} className="rounded-xl border border-line bg-surface px-4 py-3 animate-rise">
                <div className="flex items-center gap-3">
                  <span className="num rounded-md bg-white/6 px-2 py-0.5 text-[11px] text-cyan">第 {r.serial} 版</span>
                  <span className="num text-[11px] text-muted">{shortTime(r.at)}</span>
                  <span className="ml-auto text-[10px] uppercase tracking-wider text-muted">{r.by}</span>
                </div>
                <p className="num mt-2 text-[12px]">
                  <span className="text-muted">from </span>
                  {r.from}
                  <span className="mx-2 text-muted">→</span>
                  {r.to}
                </p>
                <p className="mt-1 text-[11px] text-muted">{r.reason}</p>
              </li>
            ))}
        </ul>
      )}
    </section>
  )
}

function SettingsTab(props: { state: State | null; onSaved: () => void; onError: (m: string) => void }) {
  const [kind, setKind] = useState<'local' | 'http'>('local')
  const [base, setBase] = useState('')
  const [channel, setChannel] = useState('base')

  useEffect(() => {
    if (!props.state) return
    setKind(props.state.source.kind)
    setBase(props.state.source.base)
    setChannel(props.state.source.channel)
  }, [props.state])

  return (
    <section className="max-w-3xl">
      <Header title="设置" note="工作台指向哪个源、往哪个渠道发" />

      <div className="mt-6 rounded-xl border border-line bg-surface p-5">
        <p className="text-[12px] font-medium">发布目标</p>
        <div className="mt-3 grid gap-3 sm:grid-cols-[160px_1fr_140px]">
          <select
            value={kind}
            onChange={(e) => setKind(e.target.value as 'local' | 'http')}
            className="rounded-lg border border-line bg-ink px-3 py-2 text-[12px] text-text"
          >
            <option value="local">本地目录</option>
            <option value="http">静态服务器</option>
          </select>
          <input
            value={base}
            onChange={(e) => setBase(e.target.value)}
            spellCheck={false}
            className="num rounded-lg border border-line bg-ink px-3 py-2 text-[12px] focus:border-brand"
            placeholder={kind === 'local' ? '/path/to/baseplate/data' : 'http://127.0.0.1:8787'}
          />
          <input
            value={channel}
            onChange={(e) => setChannel(e.target.value)}
            spellCheck={false}
            className="num rounded-lg border border-line bg-ink px-3 py-2 text-[12px] focus:border-brand"
            placeholder="base"
          />
        </div>
        <button
          type="button"
          onClick={() =>
            api
              .setSource({ schema: 1, kind, base: base.trim(), channel: channel.trim() })
              .then(() => props.onSaved())
              .catch((e) => props.onError(String(e?.message ?? e)))
          }
          className="mt-3 rounded-lg bg-white/8 px-4 py-2 text-[12px] transition hover:bg-white/12"
        >
          保存
        </button>
      </div>

      <div className="mt-4 rounded-xl border border-line bg-surface p-5">
        <p className="text-[12px] font-medium">本地云端</p>
        <p className="mt-1 text-[11px] text-muted">在仓库根跑这一句，客户端把源切到同一个地址即可。</p>
        <pre className="num mt-3 overflow-x-auto rounded-lg bg-ink px-3 py-2 text-[11px] text-cyan">
          cargo run -p bp-cli -- serve --port 8787
        </pre>
      </div>
    </section>
  )
}

function Header({ title, note }: { title: string; note: string }) {
  return (
    <div>
      <h1 className="text-[24px] font-semibold tracking-tight">{title}</h1>
      <p className="mt-1 text-[12px] text-muted">{note}</p>
    </div>
  )
}

function Empty({ text }: { text: string }) {
  return (
    <div className="mt-6 rounded-xl border border-dashed border-line px-6 py-10 text-center text-[12px] text-muted">
      {text}
    </div>
  )
}
