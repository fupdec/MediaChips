<template>
  <div class="backup-create-button">
    <slot/>
    <v-menu
      v-model="menuOpen"
      location="bottom start"
      :offset="6"
      :disabled="disabled || loading"
      :transition="false"
      max-width="360"
    >
      <template #activator="{props: menuProps}">
        <v-btn
          v-bind="menuProps"
          v-tooltip:top="t('settings_labels.database.backup_options')"
          class="backup-create-button__toggle"
          color="success"
          :variant="variant"
          icon="mdi-chevron-down"
          :disabled="disabled || loading"
          :aria-label="t('settings_labels.database.backup_options')"
        />
      </template>
      <v-list
        density="compact"
        class="backup-create-menu"
        lines="two"
        nav
        rounded="lg"
        min-width="260"
      >
        <v-list-item
          prepend-icon="mdi-archive-outline"
          :title="t('settings_labels.database.backup_kind_manual')"
          :subtitle="t('settings_labels.database.create_backup_full_hint')"
          :disabled="disabled || loading"
          @click="create(false)"
        />
        <v-list-item
          prepend-icon="mdi-database-outline"
          :title="t('settings_labels.database.create_backup_db_only')"
          :subtitle="t('settings_labels.database.create_backup_db_only_hint')"
          :disabled="disabled || loading"
          @click="create(true)"
        />
      </v-list>
    </v-menu>
  </div>
</template>

<script setup lang="ts">
import {ref, watch} from 'vue'
import {useI18n} from 'vue-i18n'

const props = withDefaults(defineProps<{
  variant?: 'flat' | 'tonal'
  disabled?: boolean
  loading?: boolean
}>(), {variant: 'flat'})
const emit = defineEmits<{create: [databaseOnly: boolean]}>()
const {t} = useI18n()
const menuOpen = ref(false)

watch(() => props.disabled || props.loading, (blocked) => {
  if (blocked) menuOpen.value = false
})

function create(databaseOnly: boolean) {
  menuOpen.value = false
  if (props.disabled || props.loading) return
  emit('create', databaseOnly)
}
</script>

<style scoped>
.backup-create-button {
  display: inline-flex;
  align-items: stretch;
  max-width: 100%;
  border-radius: 999px;
  overflow: hidden;
}

.backup-create-button :deep(.v-btn) {
  min-width: 0;
  margin: 0;
  border-radius: 0 !important;
}

.backup-create-button :deep(.v-btn:first-child) {
  padding-inline-start: 16px;
  padding-inline-end: 12px !important;
}

.backup-create-button :deep(.backup-create-button__toggle) {
  position: relative;
  flex: 0 0 38px;
  width: 38px;
  min-width: 38px;
  height: auto !important;
  align-self: stretch;
  padding: 0;
}

.backup-create-button :deep(.backup-create-button__toggle)::before {
  content: '';
  position: absolute;
  inset-block: 8px;
  inset-inline-start: 0;
  width: 1px;
  background: currentColor;
  opacity: 0.35;
  pointer-events: none;
  z-index: 1;
}

.backup-create-button :deep(.v-btn:focus-visible) {
  outline: 2px solid currentColor;
  outline-offset: -4px;
}

.backup-create-menu :deep(.v-list-item-subtitle) {
  white-space: normal;
}
</style>
