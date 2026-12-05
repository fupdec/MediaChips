/**
 * Summarizes Chrome's style invalidation tracking events (trace category
 * disabled-by-default-devtools.timeline.invalidationTracking): which DOM
 * changes scheduled style recalcs and which selectors they matched, so a slow
 * recalc can be traced back to the class, attribute or node that caused it.
 */

export const INVALIDATION_CATEGORY = 'disabled-by-default-devtools.timeline.invalidationTracking'

/** "DIV id='x' class='item item--video big'" -> "div.item.item--video" (ids and long class lists dropped). */
export function describeTraceNode(nodeName) {
  const text = String(nodeName || '')
  const tag = (text.match(/^\s*([A-Za-z][\w-]*)/)?.[1] || '?').toLowerCase()
  const classes = (text.match(/class='([^']*)'/)?.[1] || '')
    .split(/\s+/)
    .filter((name) => name && !/^v-(theme|ripple)/.test(name))
    .slice(0, 2)
  return tag + classes.map((name) => `.${name}`).join('')
}

function changeOf(data) {
  if (data.changedClass) return `class ${data.changedClass}`
  if (data.changedAttribute) return `attr ${data.changedAttribute}`
  if (data.changedId) return `id ${data.changedId}`
  if (data.changedPseudo) return `pseudo ${data.changedPseudo}`
  return data.reason || data.invalidationSet?.[0]?.type || 'unknown'
}

function selectorsOf(data) {
  const list = Array.isArray(data.selectors) ? data.selectors : []
  return list.map((entry) => (typeof entry === 'string' ? entry : entry?.selector)).filter(Boolean)
}

const top = (map, limit) => [...map].sort((a, b) => b[1] - a[1]).slice(0, limit)
const bump = (map, key) => map.set(key, (map.get(key) || 0) + 1)

/**
 * Counts per change and node, plus the selectors that matched. Returns plain arrays of [key, count], biggest first.
 */
export function summarizeInvalidations(events, limit = 15) {
  const scheduled = new Map()
  const recalcs = new Map()
  const selectors = new Map()
  for (const event of events) {
    const data = event?.args?.data
    if (!data) continue
    if (event.name === 'ScheduleStyleInvalidationTracking') {
      bump(scheduled, `${changeOf(data)} on ${describeTraceNode(data.nodeName)}`)
    } else if (event.name === 'StyleRecalcInvalidationTracking') {
      bump(recalcs, `${data.reason || 'unknown'} on ${describeTraceNode(data.nodeName)}`)
    } else if (event.name === 'StyleInvalidatorInvalidationTracking') {
      for (const selector of selectorsOf(data)) bump(selectors, selector)
      if (data.reason) bump(recalcs, `${data.reason} on ${describeTraceNode(data.nodeName)}`)
    }
  }
  return {
    scheduled: top(scheduled, limit),
    recalcs: top(recalcs, limit),
    selectors: top(selectors, limit),
  }
}

/** Adds up per-run summaries into per-run averages. */
export function mergeInvalidationSummaries(summaries, limit = 15) {
  const merged = {}
  for (const key of ['scheduled', 'recalcs', 'selectors']) {
    const totals = new Map()
    for (const summary of summaries) {
      for (const [name, count] of summary[key]) totals.set(name, (totals.get(name) || 0) + count / summaries.length)
    }
    merged[key] = top(totals, limit).map(([name, count]) => [name, Math.round(count * 10) / 10])
  }
  return merged
}

export function printInvalidationSummary(summary) {
  const section = (title, rows) => {
    console.log(`\n${title}`)
    if (!rows.length) console.log('  (none recorded)')
    for (const [name, count] of rows) console.log(`  ${String(count).padStart(7)}  ${name}`)
  }
  section('Style invalidations scheduled by DOM changes (per run):', summary.scheduled)
  section('Elements marked for style recalc, by reason (per run):', summary.recalcs)
  section('Selectors matched by invalidations (per run):', summary.selectors)
}
