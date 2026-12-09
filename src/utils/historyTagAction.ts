import type {HistoryField} from '@shared/changeHistory'

export function historyTagAction(field: Pick<HistoryField, 'field' | 'before' | 'after'>): 'added' | 'removed' | null {
  if (!field.field.startsWith('tag:')) return null
  if (field.after === true && (field.before == null || field.before === false)) return 'added'
  if (field.before === true && (field.after == null || field.after === false)) return 'removed'
  return null
}
