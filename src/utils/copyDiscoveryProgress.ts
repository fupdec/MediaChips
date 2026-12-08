/** Compact progress for the notifications copy-discovery card. */
export type CopyDiscoveryProgressJob = {
  state: string
  done?: number | null
  total?: number | null
}

export type CopyDiscoveryProgressView = {
  /** Real percentage when candidates are known; null means "no % yet". */
  percent: number | null
  /** Spin the bar only while work is running and we still lack a trustworthy total. */
  indeterminate: boolean
  /** Draw a progress track (known % or busy without %). */
  showBar: boolean
}

/** Prefer a real percent once items exist; never fake a stuck 0% while paused. */
export function copyDiscoveryProgress(jobs: CopyDiscoveryProgressJob[]): CopyDiscoveryProgressView {
  if (!jobs.length) return {percent: null, indeterminate: false, showBar: false}
  const busy = jobs.some(job => job.state !== 'paused')
  const totals = jobs.reduce((sum, job) => {
    const total = Number(job.total) || 0
    if (total <= 0) return sum
    return {done: sum.done + Math.min(total, Math.max(0, Number(job.done) || 0)), total: sum.total + total}
  }, {done: 0, total: 0})
  if (totals.total <= 0) {
    return {percent: null, indeterminate: busy, showBar: busy}
  }
  const percent = Math.min(99, Math.max(0, Math.round((totals.done / totals.total) * 100)))
  return {percent, indeterminate: false, showBar: true}
}
