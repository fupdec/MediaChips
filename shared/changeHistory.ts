export type HistoryEntity = 'media' | 'tag' | 'mark'

export interface HistoryOperation {
  id: string
  source: string
  occurredAt: string
  fields: number
  items: number
  remaining: number
}

export interface HistoryField {
  id: number
  entityType: HistoryEntity
  entityId: number
  entityName: string
  field: string
  fieldLabel: string
  before: unknown
  after: unknown
  restoredAt: string | null
}

export interface HistoryPage<T> {
  items: T[]
  hasMore: boolean
}

/** Journal size for Settings; `bytes` is an estimate. Above `maxRows` the oldest operations are trimmed. */
export interface HistoryStorage {
  rows: number
  bytes: number
  maxRows: number
}
