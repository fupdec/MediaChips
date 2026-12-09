import type {HistoryField} from '@shared/changeHistory'

function isEmptyValue(value: unknown): boolean {
  if (value == null || value === '') return true
  // Chip values wrap the stored value; other objects are meaningful records.
  if (typeof value === 'object' && Object.keys(value).length === 1 && 'value' in value) {
    return isEmptyValue(value.value)
  }
  return false
}

export function groupHistoryFields(fields: HistoryField[]) {
  const groups = new Map<string, Pick<HistoryField, 'entityType' | 'entityId' | 'entityName'> & {key: string; fields: HistoryField[]}>()
  for (const field of fields) {
    if (isEmptyValue(field.before) && isEmptyValue(field.after)) continue
    const key = `${field.entityType}:${field.entityId}`
    let group = groups.get(key)
    if (!group) {
      group = {key, entityType: field.entityType, entityId: field.entityId, entityName: field.entityName, fields: []}
      groups.set(key, group)
    }
    group.fields.push(field)
  }
  return [...groups.values()]
}
