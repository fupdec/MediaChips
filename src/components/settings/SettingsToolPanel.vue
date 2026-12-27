<template>
  <div class="settings-tool-panel" :class="{'settings-tool-panel--inline': inlineActions}">
    <div class="settings-tool-panel__header">
      <span
        v-if="icon"
        class="settings-tool-panel__icon"
        :class="{'settings-tool-panel__icon--danger': danger}"
        aria-hidden="true"
      >
        <v-icon size="20">{{ icon.startsWith('mdi-') ? icon : `mdi-${icon}` }}</v-icon>
      </span>
      <div class="settings-tool-panel__text">
        <h3 ref="heading" tabindex="-1" class="settings-tool-panel__title">{{ title }}</h3>
        <p v-if="description" class="settings-tool-panel__description">{{ description }}</p>
      </div>
      <span v-if="status" class="settings-tool-panel__status">{{ status }}</span>
      <span v-if="documentationId || info" class="settings-tool-panel__documentation">
        <SettingsInfoHint v-if="info" :text="info"/>
        <ButtonDocumentation v-if="documentationId" :id="documentationId" dense/>
      </span>
      <slot name="actions"/>
    </div>
    <div class="settings-tool-panel__content">
      <slot/>
    </div>
  </div>
</template>

<script setup lang="ts">
import {ref} from 'vue'
import ButtonDocumentation from '@/components/ui/ButtonDocumentation.vue'
import SettingsInfoHint from '@/components/settings/SettingsInfoHint.vue'

defineProps<{
  title: string
  icon?: string
  description?: string
  status?: string
  danger?: boolean
  inlineActions?: boolean
  documentationId?: string
  info?: string | string[]
}>()

const heading = ref<HTMLElement>()
defineExpose({focus: () => heading.value?.focus()})
</script>

<style scoped>
.settings-tool-panel {
  min-width: 0;
}
.settings-tool-panel__header {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px 12px;
  min-height: 36px;
}
.settings-tool-panel__icon {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  flex: 0 0 36px;
  width: 36px;
  height: 36px;
  border-radius: 10px;
  color: rgb(var(--v-theme-primary));
  background: rgba(var(--v-theme-primary), .09);
}
.settings-tool-panel__icon--danger {
  color: rgb(var(--v-theme-error));
  background: rgba(var(--v-theme-error), .09);
}
.settings-tool-panel__text {
  display: flex;
  flex: 1 1 220px;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
  max-width: 100%;
}
.settings-tool-panel__title {
  margin: 0;
  font-size: .9375rem;
  font-weight: 700;
  line-height: 1.4;
  overflow-wrap: anywhere;
}
.settings-tool-panel__title:focus {
  outline: none;
}
.settings-tool-panel__description,
.settings-tool-panel__status {
  margin: 0;
  font-size: .8125rem;
  line-height: 1.4;
  color: rgba(var(--v-theme-on-surface), .65);
}
.settings-tool-panel__content {
  padding-top: 16px;
  min-width: 0;
}
/* Inline panels keep only their dialogs in the content area. */
.settings-tool-panel--inline .settings-tool-panel__content {
  display: contents;
}
.settings-tool-panel__header > :deep(*) {
  max-width: 100%;
}
.settings-tool-panel__documentation {
  display: flex;
  flex: 0 0 auto;
  align-items: center;
  gap: 4px;
}
@media (max-width: 600px) {
  .settings-tool-panel__status {
    display: none;
  }
}
</style>
