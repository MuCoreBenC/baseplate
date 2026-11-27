/**
 * 「生成与发布」——新写的两页之一。
 *
 * 和原版那页的分工一样：左边是清单与状态，右边是主操作；
 * 但版本层换成了 bp-core 的三段模型：
 *
 * ```text
 * 生成   源 → 产物（暂存区，可反复重生成）
 * 固定   暂存区 → 某一版（写快照 / 账本 / 发布时间，之后不可再改）
 * 上传   本批不做，只显示仓库路径与提交号
 * ```
 *
 * 这一页不自己算摘要、不判"该涨几号" —— 全部来自后端命令。
 */
import { useCallback, useEffect, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import s from './bpPages.module.css'

type StagingFile = {
  name: string
  size: number
  state: 'new' | 'updated' | 'unchanged'
  source: string
  generatedAt: string
}

type Staging = { changed: boolean; generatedAt: string; files: StagingFile[] }

type VersionRow = {
  serial: number
  clientVersionRange: string
  catalogRevision: string
  revision: string
  generatedAt?: string | null
  publishedAt: string
  recommended: boolean
}

type BpState = { channel: string; versions: VersionRow[]; latestSerial: number }

type FixResult = {
  serial: number
  changed: boolean
  rangeOnly: boolean
  contentDigest: string
  revision: string
  catalogRevision: string
  clientVersionRange: string
  publishedAt: string
}

type FileRow = { name: string; size: number; sha256: string }

const STATE_TEXT: Record<string, { label: string; cls: string }> = {
  new: { label: '新增', cls: s.chipNew },
  updated: { label: '已更新', cls: s.chipUpdated },
  unchanged: { label: '未变', cls: s.chipSame },
}

function sizeText(n: number): string {
  if (n < 1024) return `${n} B`
  return `${(n / 1024).toFixed(1)} KB`
}

function timeText(iso?: string | null): string {
  if (!iso) return '—'
  const d = new Date(iso)
  if (Number.isNaN(d.getTime())) return '—'
  const pad = (n: number) => String(n).padStart(2, '0')
  return `${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}`
}

type Props = Record<string, unknown>

export default function BuildPage(_props: Props) {
  const [staging, setStaging] = useState<Staging | null>(null)
  const [bp, setBp] = useState<BpState | null>(null)
  const [range, setRange] = useState('')
  const [recommended, setRecommended] = useState(true)
  const [busy, setBusy] = useState<'gen' | 'fix' | null>(null)
  const [result, setResult] = useState<FixResult | null>(null)
  const [version, setVersion] = useState<number | null>(null)
  const [files, setFiles] = useState<FileRow[]>([])
  const [note, setNote] = useState<string | null>(null)

  const refresh = useCallback(() => {
    invoke<Staging>('wb_staging').then(setStaging).catch((e) => console.error('wb_staging', e))
    invoke<BpState>('wb_bp_state').then(setBp).catch((e) => console.error('wb_bp_state', e))
  }, [])

  useEffect(() => {
    refresh()
  }, [refresh])

  useEffect(() => {
    if (version === null) return
    invoke<{ serial: number; files: FileRow[] }>('wb_version_files', { serial: version })
      .then((r) => setFiles(r.files))
      .catch((e) => console.error('wb_version_files', e))
  }, [version])

  const generate = () => {
    setBusy('gen')
    setNote(null)
    invoke<Staging>('wb_generate_staging')
      .then((r) => {
        setStaging(r)
        setNote(r.changed ? `已生成：${r.files.length} 份产物` : '内容没变：一份都没写')
        invoke<BpState>('wb_bp_state').then(setBp).catch(console.error)
      })
      .catch((e) => setNote(String(e?.message ?? e)))
      .finally(() => setBusy(null))
  }

  const finalize = () => {
    setBusy('fix')
    setNote(null)
    invoke<FixResult>('wb_finalize', { range: range.trim() || null, recommended })
      .then((r) => {
        setResult(r)
        setNote(
          r.changed
            ? r.rangeOnly
              ? `第 ${r.serial} 版只改了范围（序号不变）`
              : `已固定第 ${r.serial} 版`
            : '内容与范围都没变，什么都没写',
        )
        setVersion(r.serial)
        refresh()
      })
      .catch((e) => setNote(String(e?.message ?? e)))
      .finally(() => setBusy(null))
  }

  const stagingFiles = staging?.files ?? []
  const changedCount = stagingFiles.filter((f) => f.state !== 'unchanged').length
  const versions = bp?.versions ?? []
  const latest = versions[0] ?? null

  return (
    <div className={s.page}>
      <div className={s.head}>
        <div>
          <h1 className={s.title}>生成与发布</h1>
          <p className={s.sub}>
            生成只写暂存区；固定才写快照与账本。固定之后这一版的内容不可再改。
          </p>
        </div>
        <div className={s.counts}>
          <span>暂存 {stagingFiles.length} 份</span>
          <span>·</span>
          <span>待更新 {changedCount}</span>
          <span>·</span>
          <span>已固定 {versions.length} 版</span>
        </div>
      </div>

      <div className={s.grid}>
        <section className={s.card}>
          <div className={s.cardHead}>
            <span className={s.cardTitle}>① 生成</span>
            <span className={s.cardNote}>源 → 产物，字节没变不重写</span>
            <span className={s.spacer} />
            <button type="button" className={s.btn} onClick={generate} disabled={busy !== null}>
              {busy === 'gen' ? '生成中…' : '生成全部'}
            </button>
          </div>
          <div className={s.body}>
            {stagingFiles.length === 0 ? (
              <div className={s.empty}>还没有产物。点「生成全部」把源渲染一次。</div>
            ) : (
              <div className={s.rows}>
                <div className={s.row}>
                  <span className={s.label}>文件</span>
                  <span className={s.num}>大小</span>
                  <span className={s.label}>状态</span>
                  <span className={s.num}>生成时间</span>
                </div>
                {stagingFiles.map((f) => {
                  const tone = STATE_TEXT[f.state] ?? STATE_TEXT.unchanged
                  return (
                    <div key={f.name} className={s.row}>
                      <span className={s.name} title={f.name}>
                        {f.name}
                      </span>
                      <span className={s.num}>{sizeText(f.size)}</span>
                      <span className={`${s.chip} ${tone.cls}`}>{tone.label}</span>
                      <span className={s.num}>{timeText(f.generatedAt)}</span>
                    </div>
                  )
                })}
              </div>
            )}
            <p className={s.hint}>
              产物住在 <code>data/channels/{bp?.channel ?? 'base'}/delivery/.staging/generated/</code>；
              固定之后才会复制成 <code>versions/&lt;序号&gt;/</code>。
            </p>
          </div>
        </section>

        <section className={s.card}>
          <div className={s.cardHead}>
            <span className={s.cardTitle}>② 固定发布</span>
            <span className={s.cardNote}>等于打 tag：打包好、还没上传</span>
          </div>
          <div className={s.body}>
            <label className={s.field}>
              <span className={s.label}>适用范围（留空 = 按 0.1.0 推导）</span>
              <input
                className={s.input}
                value={range}
                onChange={(e) => setRange(e.target.value)}
                placeholder={latest?.clientVersionRange ?? '>=0.1.0 <0.2.0'}
                spellCheck={false}
              />
            </label>

            <button type="button" className={s.toggle} onClick={() => setRecommended((v) => !v)}>
              <span>
                推荐更新
                <span className={s.hint} style={{ display: 'block' }}>
                  只影响客户端提示，不参与能不能用
                </span>
              </span>
              <span className={`${s.switch} ${recommended ? s.switchOn : ''}`}>
                <span className={`${s.knob} ${recommended ? s.knobOn : ''}`} />
              </span>
            </button>

            <button
              type="button"
              className={s.btn}
              onClick={finalize}
              disabled={busy !== null || stagingFiles.length === 0}
            >
              {busy === 'fix' ? '固定中…' : `固定这 ${stagingFiles.length} 份产物`}
            </button>

            {result && (
              <div className={s.result}>
                <span className={s.resultBig}>
                  第 {result.serial} 版
                  {result.rangeOnly && <span className={s.chip} style={{ marginLeft: 8 }}>只改范围</span>}
                </span>
                <span>适用范围 {result.clientVersionRange}</span>
                <span>发布时间 {timeText(result.publishedAt)}</span>
                <span className={s.num}>内容摘要 {result.contentDigest.slice(0, 12)}</span>
                <span className={s.num}>目录标识 {result.catalogRevision.slice(0, 12)}</span>
              </div>
            )}

            {note && <p className={s.hint}>{note}</p>}

            {latest && (
              <p className={s.hint}>
                云端最新：第 {latest.serial} 版 · 发布 {timeText(latest.publishedAt)} · 生成{' '}
                {timeText(latest.generatedAt)}
              </p>
            )}
          </div>
        </section>
      </div>

      <section className={s.card}>
        <div className={s.cardHead}>
          <span className={s.cardTitle}>③ 版本 ↔ 预设</span>
          <span className={s.cardNote}>点一版看它到底打包了哪些文件</span>
          <span className={s.spacer} />
          <select
            className={s.input}
            value={version ?? ''}
            onChange={(e) => setVersion(e.target.value ? Number(e.target.value) : null)}
          >
            <option value="">选一版</option>
            {versions.map((v) => (
              <option key={v.serial} value={v.serial}>
                第 {v.serial} 版 · {v.clientVersionRange}
              </option>
            ))}
          </select>
        </div>
        <div className={s.body}>
          {version === null ? (
            <div className={s.empty}>先选一版</div>
          ) : files.length === 0 ? (
            <div className={s.empty}>这一版没有预设文件</div>
          ) : (
            <div className={s.rows}>
              <div className={s.row}>
                <span className={s.label}>文件</span>
                <span className={s.num}>大小</span>
                <span className={s.label}>摘要</span>
                <span />
              </div>
              {files.map((f) => (
                <div key={f.name} className={s.row}>
                  <span className={s.name} title={f.name}>
                    {f.name}
                  </span>
                  <span className={s.num}>{sizeText(f.size)}</span>
                  <span className={s.num}>{f.sha256.slice(0, 8)}</span>
                  <span />
                </div>
              ))}
            </div>
          )}
        </div>
      </section>
    </div>
  )
}
