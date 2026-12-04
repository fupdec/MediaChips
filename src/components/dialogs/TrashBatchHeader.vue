<template>
  <div class="trash-batch">
    <div class="trash-batch__box" :class="{'trash-batch__box--pinned': pinned}">
      <v-checkbox-btn
        :model-value="state === 'all'"
        :indeterminate="state === 'some'"
        density="compact"
        color="primary"
        class="flex-grow-0"
        :aria-label="t('media_trash.select_batch')"
        :disabled="disabled"
        @update:model-value="emit('toggle')"
      />
      <v-icon size="16" icon="mdi-history" class="trash-batch__icon" />
      <span class="trash-batch__title">{{ title }}</span>
      <span class="trash-batch__meta">{{ meta }}</span>
      <v-spacer />
      <v-btn
        size="small"
        variant="text"
        color="primary"
        rounded="lg"
        prepend-icon="mdi-restore"
        class="trash-batch__btn"
        :disabled="disabled"
        @click="emit('restore')"
      >
        {{ t('media_trash.restore_count', {count}) }}
      </v-btn>
      <v-btn
        size="small"
        variant="text"
        color="error"
        rounded="lg"
        prepend-icon="mdi-delete-forever"
        class="trash-batch__btn"
        :disabled="disabled"
        @click="emit('purge')"
      >
        {{ t('media_trash.purge_count', {count}) }}
      </v-btn>
    </div>
  </div>
</template>

<script setup lang="ts">
import {useI18n} from 'vue-i18n'

/**
 * Header of one delete operation in the Trash list. The same component is a row of the virtual
 * list and the copy pinned to the top while that operation's rows scroll by, so both look alike.
 */
defineProps<{
  title: string
  meta: string
  count: number
  state: 'all' | 'some' | 'none'
  disabled?: boolean
  pinned?: boolean
}>()

const emit = defineEmits<{
  toggle: []
  restore: []
  purge: []
}>()

const {t} = useI18n()
</script>

<style scoped>
/* Fills its 52px virtual row; the visible box sits inside it, so the row needs no outer margins. */
.trash-batch {
  display: flex;
  align-items: center;
  height: 100%;
}

.trash-batch__box {
  display: flex;
  flex: 1 1 auto;
  align-items: center;
  gap: 8px;
  min-width: 0;
  height: 40px;
  padding: 0 8px;
  border-radius: 8px;
  background: color-mix(in srgb, rgb(var(--v-theme-on-surface)) 5%, rgb(var(--v-theme-surface)));
  font-size: .8125rem;
}

.trash-batch__box--pinned {
  box-shadow: 0 2px 8px rgba(0, 0, 0, .12);
}

.trash-batch__icon {
  color: rgba(var(--v-theme-on-surface), .6);
}

.trash-batch__title {
  font-weight: 600;
  white-space: nowrap;
}

.trash-batch__meta {
  overflow: hidden;
  color: rgba(var(--v-theme-on-surface), .6);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.trash-batch__btn {
  font-size: .8125rem;
  letter-spacing: 0;
  text-transform: none;
}
</style>
