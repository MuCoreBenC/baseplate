import { invoke } from '@tauri-apps/api/core'
import type { BpEvent, CheckReport, DownloadReport, SourceConfig, State } from './types'

export function inTauri(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window
}

export const api = {
  state: () => invoke<State>('client_state'),
  check: () => invoke<CheckReport>('client_check'),
  download: (serial: number | null) => invoke<DownloadReport>('client_download', { serial }),
  apply: () => invoke<number>('client_apply'),
  setSource: (config: SourceConfig) => invoke<SourceConfig>('client_set_source', { config }),
  events: (since: number) => invoke<BpEvent[]>('client_events', { since }),
}
