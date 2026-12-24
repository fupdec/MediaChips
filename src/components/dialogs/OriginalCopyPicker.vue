<template>
  <section class="copy-picker" :aria-label="t('originals.choose_copy')">
    <h3 class="copy-picker__title">{{ t('originals.choose_copy') }}</h3>
    <p class="copy-picker__hint">{{ t('originals.choose_copy_hint') }}</p>
    <div class="copy-picker__cards">
      <v-radio-group v-for="card in cards" :key="card.mediaId" :model-value="card.selected" :label="cards.length > 1 ? cardTitle(card) : undefined"
        :aria-label="cardTitle(card)" :disabled="disabled" density="compact" color="primary" hide-details
        @update:model-value="value => value && emit('select', card.mediaId, String(value))">
        <v-radio v-for="copy in card.copies" :key="copy.id" :value="copy.id" class="copy-picker__copy">
          <template #label>
            <span class="copy-picker__text">
              <span class="copy-picker__name">
                <v-icon :icon="COPY_PROVIDER_ICONS[copy.provider]" size="16" aria-hidden="true" />
                <strong>{{ copy.name || t('originals.providers.' + copy.provider) }}</strong>
                <span v-if="copy.name">{{ t('originals.providers.' + copy.provider) }}</span>
                <span v-if="copy.size">{{ getReadableFileSize(copy.size) }}</span>
              </span>
              <span class="copy-picker__path" :title="copy.path">{{ copy.path }}</span>
              <span class="copy-picker__name">
                <span v-if="copy.primary">{{ t('originals.main_file') }}</span>
                <span v-if="copy.relationship === 'version'">{{ t('duplicateSimilarity.version') }}</span>
                <span :class="{'text-warning': copy.availability === 'unavailable'}">{{ t('sources.catalog.states.' + copy.availability) }}</span>
              </span>
            </span>
          </template>
        </v-radio>
      </v-radio-group>
    </div>
  </section>
</template>

<script setup lang="ts">
import {useI18n} from 'vue-i18n'
import {getReadableFileSize} from '@/services/formatUtils'
import {COPY_PROVIDER_ICONS, type OriginalCopyChoice} from '@/services/originalCopyChoice'

defineProps<{cards: OriginalCopyChoice[]; disabled?: boolean}>()
const emit = defineEmits<{select: [mediaId: number, copyId: string]}>()
const {t} = useI18n()
const cardTitle = (card: OriginalCopyChoice) => {
  const main = card.copies.find(copy => copy.primary) || card.copies[0]
  return main.name || main.path
}
</script>

<style scoped lang="scss">
.copy-picker { margin-bottom: 16px; min-width: 0; }
.copy-picker__title { font-size: .75rem; font-weight: 600; }
.copy-picker__hint { margin: 2px 0 8px; font-size: .6875rem; line-height: 1.5; color: var(--operation-muted); }
.copy-picker__cards { display: grid; gap: 10px; max-height: 320px; overflow-y: auto; }
.copy-picker__copy { padding: 6px 4px; border-top: 1px solid var(--operation-border); }
.copy-picker__copy :deep(.v-label) { min-width: 0; flex: 1; opacity: 1; }
.copy-picker__text { display: flex; flex-direction: column; gap: 2px; min-width: 0; font-size: .6875rem; line-height: 1.5; }
.copy-picker__name { display: flex; flex-wrap: wrap; align-items: center; gap: 2px 8px; color: var(--operation-muted); }
.copy-picker__name strong { font-size: .75rem; font-weight: 500; overflow-wrap: anywhere; color: rgb(var(--v-theme-on-surface)); }
.copy-picker__path { overflow-wrap: anywhere; color: var(--operation-muted); }
</style>
