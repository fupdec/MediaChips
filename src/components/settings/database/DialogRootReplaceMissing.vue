<template>
  <v-dialog v-model="dialog" width="820" scrollable>
    <v-card rounded="xl">
      <DialogHeader icon="file-search-outline" closable :header="t('sourceMapping.replace.missing_title')"
        :subheader="t('sourceMapping.replace.missing_count', {missing: files.length, checked})" @close="dialog = false" />
      <v-card-text class="root-missing">
        <p class="root-missing__hint">{{ t('sourceMapping.replace.missing_hint') }}</p>
        <ul class="root-missing__list" data-testid="source-root-missing-list">
          <li v-for="{file, name, folder} in rows" :key="file.path" class="root-missing__item">
            <v-icon size="20" class="root-missing__icon" aria-hidden="true">{{ icons[file.reason] }}</v-icon>
            <div class="root-missing__text">
              <strong>{{ name }}</strong>
              <span v-if="folder">{{ folder }}</span>
              <span v-if="file.reason === 'size'">{{ t('sourceMapping.replace.sizes', {saved: bytes(file.savedSize), found: bytes(file.foundSize)}) }}</span>
            </div>
            <span class="root-missing__reason">{{ t('sourceMapping.replace.reasons.' + file.reason) }}</span>
          </li>
        </ul>
      </v-card-text>
    </v-card>
  </v-dialog>
</template>

<script setup lang="ts">
import {computed} from 'vue'
import {formatDisplayPath} from '@/utils/displayPath'
import {useI18n} from 'vue-i18n'
import DialogHeader from '@/components/elements/DialogHeader.vue'
import type {SourceRootReplaceMissing} from '@shared/sourceRootMapping'

const props = defineProps<{files: SourceRootReplaceMissing[]; checked: number}>()
const rows = computed(() => props.files.map(file => {
  const path = formatDisplayPath(file.path)
  const index = path.lastIndexOf('/')
  return {file, name: path.slice(index + 1), folder: index < 0 ? '' : path.slice(0, index)}
}))
const dialog = defineModel<boolean>({required: true})
const {t} = useI18n()
const icons: Record<SourceRootReplaceMissing['reason'], string> = {
  missing: 'mdi-file-question-outline', size: 'mdi-resize', unreadable: 'mdi-file-lock-outline',
}
// Exact bytes: rounded sizes of two different files often look equal.
const bytes = (value = 0) => new Intl.NumberFormat().format(value)
</script>

<style scoped>
.root-missing { display: grid; gap: 12px; }
.root-missing__hint { margin: 0; font-size: .8125rem; line-height: 1.5; color: rgba(var(--v-theme-on-surface), .65); }
.root-missing__list { display: grid; gap: 6px; margin: 0; padding: 0; list-style: none; }
.root-missing__item { display: flex; align-items: flex-start; gap: 12px; padding: 10px 12px; border-radius: 12px; background: rgba(var(--v-theme-on-surface), .035); }
.root-missing__icon { margin-top: 1px; color: rgb(var(--v-theme-warning)); }
.root-missing__text { display: grid; flex: 1; gap: 2px; min-width: 0; overflow-wrap: anywhere; }
.root-missing__text strong { font-size: .875rem; font-weight: 500; line-height: 1.4; }
.root-missing__text span { font-size: .75rem; line-height: 1.45; color: rgba(var(--v-theme-on-surface), .6); }
.root-missing__reason { flex-shrink: 0; padding: 2px 10px; border-radius: 999px; font-size: .75rem; background: rgba(var(--v-theme-warning), .14); }
@media (max-width: 600px) {
  .root-missing__item { flex-wrap: wrap; }
  .root-missing__reason { margin-inline-start: 32px; }
}
</style>
