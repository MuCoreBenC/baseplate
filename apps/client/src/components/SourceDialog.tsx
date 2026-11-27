import { useEffect, useState } from 'react'
import { api } from '../api'
import type { SourceConfig } from '../types'

type Props = {
  open: boolean
  config: SourceConfig | null
  onClose: () => void
  onSaved: () => void
}

export default function SourceDialog({ open, config, onClose, onSaved }: Props) {
  const [kind, setKind] = useState<'local' | 'http'>('local')
  const [base, setBase] = useState('')
  const [channel, setChannel] = useState('base')
  const [error, setError] = useState<string | null>(null)

  useEffect(() => {
    if (!config) return
    setKind(config.kind)
    setBase(config.base)
    setChannel(config.channel)
  }, [config, open])

  if (!open) return null

  const save = () => {
    setError(null)
    api
      .setSource({ schema: 1, kind, base: base.trim(), channel: channel.trim() })
      .then(onSaved)
      .catch((e) => setError(String(e?.message ?? e)))
  }

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-ink/30 px-6 backdrop-blur-sm">
      <div className="w-full max-w-lg animate-rise rounded-xl2 bg-card p-6 shadow-lift">
        <p className="text-[16px] font-semibold text-body">数据源</p>
        <p className="mt-1 text-[12px] text-muted">
          本地目录与静态服务器用同一套路径规则；切完点一次「检查更新」。
        </p>

        <div className="mt-5 space-y-4">
          <div>
            <label className="text-[11px] uppercase tracking-wider text-muted">类型</label>
            <div className="mt-1.5 flex gap-2">
              {(['local', 'http'] as const).map((value) => (
                <button
                  key={value}
                  type="button"
                  onClick={() => setKind(value)}
                  className={`flex-1 rounded-lg border px-3 py-2 text-[12px] transition ${
                    kind === value ? 'border-brand bg-brand/8 text-brand' : 'border-line text-body hover:border-brand/30'
                  }`}
                >
                  {value === 'local' ? '本地目录' : '静态服务器'}
                </button>
              ))}
            </div>
          </div>

          <div>
            <label htmlFor="base" className="text-[11px] uppercase tracking-wider text-muted">
              {kind === 'local' ? '目录（它下面要有 channels/）' : 'URL 前缀'}
            </label>
            <input
              id="base"
              value={base}
              onChange={(e) => setBase(e.target.value)}
              spellCheck={false}
              className="num mt-1.5 w-full rounded-lg border border-line bg-paper px-3 py-2 text-[12px] text-body focus:border-brand"
              placeholder={kind === 'local' ? '/Users/you/baseplate/data' : 'http://127.0.0.1:8787'}
            />
          </div>

          <div>
            <label htmlFor="channel" className="text-[11px] uppercase tracking-wider text-muted">渠道</label>
            <input
              id="channel"
              value={channel}
              onChange={(e) => setChannel(e.target.value)}
              spellCheck={false}
              className="num mt-1.5 w-full rounded-lg border border-line bg-paper px-3 py-2 text-[12px] text-body focus:border-brand"
            />
          </div>

          {error && <p className="rounded-lg bg-bad/8 px-3 py-2 text-[12px] text-bad">{error}</p>}
        </div>

        <div className="mt-6 flex justify-end gap-2">
          <button type="button" onClick={onClose} className="rounded-lg px-4 py-2 text-[12px] text-muted transition hover:text-body">
            取消
          </button>
          <button
            type="button"
            onClick={save}
            disabled={!base.trim() || !channel.trim()}
            className="rounded-lg bg-ink px-4 py-2 text-[12px] font-medium text-white transition hover:bg-[#1c2534] disabled:cursor-not-allowed disabled:opacity-50"
          >
            保存并重连
          </button>
        </div>
      </div>
    </div>
  )
}
