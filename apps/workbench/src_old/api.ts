import { invoke } from '@tauri-apps/api/core'
import type { PublishResult, RangePreview, SourceConfig, State } from './types'

export function inTauri(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window
}

export const api = {
  state: () => invoke<State>('wb_state'),
  publish: (input: { range: string | null; recommended: boolean; minClient: string; signature: string }) =>
    invoke<PublishResult>('wb_publish', input),
  rangeSet: (range: string, reason: string) => invoke<PublishResult>('wb_range_set', { range, reason }),
  rangePreview: (range: string) => invoke<RangePreview>('wb_range_preview', { range }),
  setSource: (config: SourceConfig) => invoke<SourceConfig>('wb_set_source', { config }),
}
