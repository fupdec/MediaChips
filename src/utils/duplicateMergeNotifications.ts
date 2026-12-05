interface MergeIssues {
  unavailableCopyPaths?: string[]
  fileWarnings?: string[]
}

/** Paths listed in a merge-issue notification; the rest are counted. */
const ISSUE_LINES = 5

export function duplicateMergeNotifications(results: MergeIssues[], bulk = false) {
  const notifications: {type: 'info' | 'warning', title: string, text: string}[] = []
  const unavailable = results.flatMap(result => result.unavailableCopyPaths || [])
  const warnings = results.flatMap(result => result.fileWarnings || [])
  const list = (lines: string[]) => [...lines.slice(0, ISSUE_LINES), ...(lines.length > ISSUE_LINES ? [`+${lines.length - ISSUE_LINES}`] : [])].join('\n')
  // A bulk merge already reports its outcome; unavailable backup copies need no separate toast.
  if (!bulk && unavailable.length) notifications.push({type: 'info', title: 'media.dialogs.duplicate_review_unavailable_copies', text: list(unavailable)})
  if (warnings.length) notifications.push({type: 'warning', title: 'duplicateSimilarity.filesRetained', text: list(warnings)})
  return notifications
}
