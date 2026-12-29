<template>
  <div class="icon-name-row">
    <v-btn
      icon
      variant="tonal"
      color="primary"
      rounded="xl"
      size="48"
      :aria-label="t('meta.fields.select_icon')"
      :title="t('meta.fields.select_icon')"
      @click="showPicker = true"
    >
      <v-icon size="24">mdi-{{ icon }}</v-icon>
    </v-btn>
    <slot/>
    <DialogIcons v-model="showPicker" :icon="icon" hide-activator @apply="emit('apply', $event)"/>
  </div>
</template>

<script setup lang="ts">
import {defineAsyncComponent, ref} from 'vue'
import {useI18n} from 'vue-i18n'

const DialogIcons = defineAsyncComponent(() => import('@/components/dialogs/DialogIcons.vue'))

/** The icon button in front of the name field, which goes into the slot. */
defineProps<{icon: string}>()
const emit = defineEmits<{apply: [icon: string]}>()
const {t} = useI18n()
const showPicker = ref(false)
</script>

<style scoped>
.icon-name-row {
  display: grid;
  grid-template-columns: auto minmax(0, 1fr);
  gap: 10px;
  align-items: start;
  margin-bottom: 20px;
}
</style>
