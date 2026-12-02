export interface AutoScrapeBatchOutcome<T> {
  results: T[]
  cancelled: boolean
  total: number
  /** The batch did not start because a conflicting heavy task is running. */
  blocked?: boolean
}
