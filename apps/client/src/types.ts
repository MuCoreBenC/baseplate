export type SourceConfig = {
  schema: number
  kind: 'local' | 'http'
  base: string
  branch?: string | null
  channel: string
}

export type VersionRow = {
  serial: number
  clientVersionRange: string
  catalogRevision: string
  revision: string
  generatedAt?: string | null
  publishedAt: string
  recommended: boolean
  consumable: boolean
  path: string
  machines: string[]
  files: number
}

export type AdoptedFile = { path: string; sha256: string }

export type Adopted = {
  serial: number
  catalogRevision: string
  revision: string
  adoptedAt: string
  files: AdoptedFile[]
}

export type Active = {
  serial: number
  catalogRevision: string
  appliedAt: string
  files: number
}

export type State = {
  appVersion: string
  repoRoot: string
  source: SourceConfig
  adopted: Adopted | null
  active: Active | null
  versions: VersionRow[]
  latestSerial: number | null
}

export type CheckReport = {
  upToDate: boolean
  localSerial: number | null
  remoteSerial: number | null
  chosenSerial: number | null
  clientVersionRange: string | null
  catalogRevision: string | null
  readable: boolean
  message: string
}

export type DownloadReport = {
  serial: number
  files: number
  bytes: number
  adopted: boolean
}

export type BpEvent = {
  seq: number
  ts: string
  actor: string
  kind: string
  payload: Record<string, unknown>
}

/** `2026-11-27T07:42:43Z` → `11-27 07:42`（本地展示，缺失写「未知」） */
export function shortTime(iso?: string | null): string {
  if (!iso) return '未知'
  const d = new Date(iso)
  if (Number.isNaN(d.getTime())) return '未知'
  const pad = (n: number) => String(n).padStart(2, '0')
  return `${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}`
}

export function bytesText(n: number): string {
  if (n < 1024) return `${n} B`
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} KB`
  return `${(n / 1024 / 1024).toFixed(2)} MB`
}
