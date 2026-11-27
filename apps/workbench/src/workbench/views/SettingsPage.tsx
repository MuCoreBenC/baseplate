/**
 * 「设置」——新写的两页之一。
 *
 * 只放三件事：客户端从哪儿取（源）、工作台往哪儿写（渠道）、现在是哪一次提交。
 * 推送不在这一页：本批不碰 git，只把仓库路径与提交号如实显示出来。
 */
import { useEffect, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import s from './bpPages.module.css'

type Config = {
  schema: number
  kind: 'local' | 'http'
  base: string
  branch?: string | null
  channel: string
}

type GitStatus = { root: string; commit: string; dirty: boolean }

type Props = Record<string, unknown>

export default function SettingsPage(_props: Props) {
  const [config, setConfig] = useState<Config | null>(null)
  const [git, setGit] = useState<GitStatus | null>(null)
  const [kind, setKind] = useState<'local' | 'http'>('local')
  const [base, setBase] = useState('')
  const [channel, setChannel] = useState('base')
  const [note, setNote] = useState<string | null>(null)

  useEffect(() => {
    invoke<{ config: Config }>('wb_bp_config')
      .then((r) => {
        setConfig(r.config)
        setKind(r.config.kind)
        setBase(r.config.base)
        setChannel(r.config.channel)
      })
      .catch((e) => console.error('wb_bp_config', e))
    invoke<GitStatus>('wb_git_status').then(setGit).catch((e) => console.error('wb_git_status', e))
  }, [])

  const save = () => {
    setNote(null)
    invoke<{ config: Config }>('wb_bp_set_config', {
      config: { schema: 1, kind, base: base.trim(), channel: channel.trim() },
    })
      .then((r) => {
        setConfig(r.config)
        setNote('已保存：客户端下次检查更新按这一份走')
      })
      .catch((e) => setNote(String(e?.message ?? e)))
  }

  return (
    <div className={s.page}>
      <div className={s.head}>
        <div>
          <h1 className={s.title}>设置</h1>
          <p className={s.sub}>发布目标与客户端数据源；推送不在这一页。</p>
        </div>
      </div>

      <section className={s.card}>
        <div className={s.cardHead}>
          <span className={s.cardTitle}>客户端数据源</span>
          <span className={s.cardNote}>本地目录与静态服务器同一套路径规则</span>
        </div>
        <div className={s.body}>
          <div className={s.grid} style={{ gridTemplateColumns: '150px minmax(0, 1fr) 130px' }}>
            <label className={s.field}>
              <span className={s.label}>类型</span>
              <select
                className={s.input}
                value={kind}
                onChange={(e) => setKind(e.target.value as 'local' | 'http')}
              >
                <option value="local">本地目录</option>
                <option value="http">静态服务器</option>
              </select>
            </label>
            <label className={s.field}>
              <span className={s.label}>地址（下面要有 channels/）</span>
              <input className={s.input} value={base} onChange={(e) => setBase(e.target.value)} spellCheck={false} />
            </label>
            <label className={s.field}>
              <span className={s.label}>渠道</span>
              <input className={s.input} value={channel} onChange={(e) => setChannel(e.target.value)} spellCheck={false} />
            </label>
          </div>
          <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
            <button type="button" className={s.btn} onClick={save}>
              保存
            </button>
            {note && <span className={s.hint}>{note}</span>}
          </div>
          {config && (
            <p className={s.hint}>
              当前：{config.kind === 'http' ? '静态服务器' : '本地目录'} · 渠道 {config.channel} · {config.base}
            </p>
          )}
        </div>
      </section>

      <section className={s.card}>
        <div className={s.cardHead}>
          <span className={s.cardTitle}>仓库</span>
          <span className={s.cardNote}>只读；推送本批不做</span>
        </div>
        <div className={s.body}>
          <div className={s.rows}>
            <div className={s.row} style={{ gridTemplateColumns: '110px minmax(0, 1fr)' }}>
              <span className={s.label}>路径</span>
              <span className={s.name}>{git?.root ?? '—'}</span>
            </div>
            <div className={s.row} style={{ gridTemplateColumns: '110px minmax(0, 1fr)' }}>
              <span className={s.label}>提交</span>
              <span className={s.num} style={{ textAlign: 'left' }}>
                {git?.commit ?? '—'}
              </span>
            </div>
            <div className={s.row} style={{ gridTemplateColumns: '110px minmax(0, 1fr)' }}>
              <span className={s.label}>工作区</span>
              <span className={s.name}>{git ? (git.dirty ? '有未提交改动' : '干净') : '—'}</span>
            </div>
          </div>
          <p className={s.hint}>
            发布产物在 <code>data/channels/&lt;渠道&gt;/delivery/</code>；源在 <code>presets/</code>。
          </p>
        </div>
      </section>
    </div>
  )
}
