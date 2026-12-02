import {computed, toValue, type MaybeRefOrGetter} from 'vue'
import {useI18n} from 'vue-i18n'
import {heavyTaskI18nKey, useTasksStore} from '@/stores/tasks'
import type {HeavyTaskKind} from '@shared/heavyTaskConflict'

/**
 * Reactive "can this heavy operation start now" for start buttons and menu items.
 * `blocked` is also true while the same kind is already running.
 */
export function useHeavyTaskLock(kind: MaybeRefOrGetter<HeavyTaskKind>) {
  const {t} = useI18n()
  const tasksStore = useTasksStore()
  const blockedBy = computed(() => tasksStore.heavyConflict(toValue(kind)))
  const blocked = computed(() => blockedBy.value !== null)
  const blockedHint = computed(() => {
    if (!blockedBy.value) return ''
    const key = tasksStore.isRemoteHeavyKind(blockedBy.value) ? 'heavy_tasks.busy_hint_remote' : 'heavy_tasks.busy_hint'
    return t(key, {task: t(heavyTaskI18nKey(blockedBy.value))})
  })
  return {blockedBy, blocked, blockedHint}
}
