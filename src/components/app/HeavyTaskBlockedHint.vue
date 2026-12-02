<template>
  <div
    v-if="blocked && !active"
    class="heavy-task-blocked-hint text-caption text-warning d-flex align-center ga-1"
  >
    <v-icon icon="mdi-timer-sand" size="14"/>
    <span>{{ blockedHint }}</span>
  </div>
</template>

<script setup lang="ts">
import {useHeavyTaskLock} from '@/composable/useHeavyTaskLock'
import type {HeavyTaskKind} from '@/services/heavyTaskConflict'

/** Explains why a start button is disabled; hidden while this caller's own run is active. */
const props = defineProps<{
  kind: HeavyTaskKind
  active?: boolean
}>()

const {blocked, blockedHint} = useHeavyTaskLock(() => props.kind)
</script>

<style scoped>
.heavy-task-blocked-hint {
  margin-top: 6px;
}
</style>
