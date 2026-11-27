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
  files: number
  machines: string[]
}

export type AuditRecord = {
  at: string
  serial: number
  from: string
  to: string
  reason: string
  by: string
}

export type State = {
  appVersion: string
  repoRoot: string
  source: SourceConfig
  versions: VersionRow[]
  latestSerial: number | null
  audit: AuditRecord[]
}

export type PublishResult = {
  serial: number
  changed: boolean
  rangeOnly: boolean
  contentDigest: string
  revision: string
  catalogRevision: string
  clientVersionRange: string
  publishedAt: string
}

export type RangePreview = {
  ok: boolean
  normalized?: string
  error?: string
}

export function shortTime(iso?: string | null): string {
  if (!iso) return '未知'
  const d = new Date(iso)
  if (Number.isNaN(d.getTime())) return '未知'
  const pad = (n: number) => String(n).padStart(2, '0')
  return `${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}`
}
