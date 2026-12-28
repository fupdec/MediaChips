<template>
  <section class="copy-picker" :aria-label="t('originals.choose_copy')">
    <div class="copy-picker__header">
      <h3 class="copy-picker__title">{{ t('originals.choose_copy') }}</h3>
      <span class="copy-picker__count">{{ totalCopies }}</span>
    </div>
    <p class="copy-picker__hint">{{ t('originals.choose_copy_hint') }}</p>
    <div class="copy-picker__cards">
      <div v-for="card in cards" :key="card.mediaId" class="copy-picker__group">
        <div v-if="cards.length > 1" class="copy-picker__group-title" :title="cardTitle(card)">
          {{ cardTitle(card) }}
        </div>
        <v-radio-group :model-value="card.selected"
          :aria-label="cardTitle(card)" :disabled="disabled" density="compact" color="primary" hide-details
          @update:model-value="value => value && emit('select', card.mediaId, String(value))">
          <v-radio
            v-for="copy in card.copies"
            :key="copy.id"
            :value="copy.id"
            class="copy-picker__copy"
            :class="{'copy-picker__copy--selected': copy.id === card.selected}"
          >
            <template #label>
              <span class="copy-picker__row">
                <span class="copy-picker__icon" aria-hidden="true">
                  <v-icon :icon="COPY_PROVIDER_ICONS[copy.provider]" size="18" />
                </span>
                <span class="copy-picker__text">
                  <span class="copy-picker__name">
                    <strong>{{ copy.name || t('originals.providers.' + copy.provider) }}</strong>
                    <span v-if="copy.name" class="copy-picker__provider">{{ t('originals.providers.' + copy.provider) }}</span>
                    <span v-if="copy.size" class="copy-picker__size">{{ getReadableFileSize(copy.size) }}</span>
                  </span>
                  <CompactPath class="copy-picker__path" :path="copy.path" />
                  <span class="copy-picker__badges">
                    <span v-if="copy.primary" class="copy-picker__badge copy-picker__badge--primary">{{ t('originals.main_file') }}</span>
                    <span v-if="copy.relationship === 'version'" class="copy-picker__badge copy-picker__badge--info">{{ t('duplicateSimilarity.version') }}</span>
                    <span class="copy-picker__badge" :class="copy.availability === 'available' ? 'copy-picker__badge--success' : copy.availability === 'unavailable' ? 'copy-picker__badge--warning' : undefined">
                      <span class="copy-picker__dot" aria-hidden="true" />
                      {{ t('sources.catalog.states.' + copy.availability) }}
                    </span>
                  </span>
                </span>
              </span>
            </template>
          </v-radio>
        </v-radio-group>
      </div>
    </div>
  </section>
</template>

<script setup lang="ts">
import {formatDisplayPath} from '@/utils/displayPath'
import {computed} from 'vue'
import {useI18n} from 'vue-i18n'
import {getReadableFileSize} from '@/services/formatUtils'
import CompactPath from '@/components/elements/CompactPath.vue'
import {COPY_PROVIDER_ICONS, type OriginalCopyChoice} from '@/services/originalCopyChoice'

const props = defineProps<{cards: OriginalCopyChoice[]; disabled?: boolean}>()
const emit = defineEmits<{select: [mediaId: number, copyId: string]}>()
const {t} = useI18n()
const totalCopies = computed(() => props.cards.reduce((sum, card) => sum + card.copies.length, 0))
const cardTitle = (card: OriginalCopyChoice) => {
  const main = card.copies.find(copy => copy.primary) || card.copies[0]
  return main.name || formatDisplayPath(main.path)
}
</script>

<style scoped lang="scss">
.copy-picker { margin-bottom: 16px; min-width: 0; }
.copy-picker__header { display: flex; align-items: center; gap: 8px; }
.copy-picker__title { font-size: .75rem; font-weight: 600; }
.copy-picker__count {
  padding: 1px 7px; border-radius: 999px;
  background: rgba(var(--v-theme-primary), .1); color: rgb(var(--v-theme-primary));
  font-size: .6875rem; font-weight: 600; font-variant-numeric: tabular-nums;
}
.copy-picker__hint { margin: 2px 0 10px; font-size: .6875rem; line-height: 1.5; color: var(--operation-muted); }
.copy-picker__cards { display: grid; gap: 10px; max-height: 320px; overflow-y: auto; padding-right: 2px; }
.copy-picker__group { display: grid; gap: 6px; }
.copy-picker__group-title {
  font-size: .6875rem; font-weight: 600; color: var(--operation-muted);
  overflow: hidden; text-overflow: ellipsis; white-space: nowrap;
}
.copy-picker__group :deep(.v-selection-control-group) { display: grid; gap: 6px; }
.copy-picker__copy {
  padding: 8px 10px;
  border: 1px solid rgba(var(--v-theme-on-surface), .08);
  border-radius: 10px;
  background: rgba(var(--v-theme-on-surface), .025);
  transition: border-color .15s ease, background-color .15s ease;
  &:hover {
    border-color: rgba(var(--v-theme-primary), .25);
    background: rgba(var(--v-theme-on-surface), .04);
  }
  &--selected {
    border-color: rgba(var(--v-theme-primary), .4);
    background: rgba(var(--v-theme-primary), .07);
  }
  &--selected:hover {
    border-color: rgba(var(--v-theme-primary), .55);
    background: rgba(var(--v-theme-primary), .09);
  }
}
.copy-picker__copy :deep(.v-label) { min-width: 0; flex: 1; opacity: 1; }
.copy-picker__row { display: flex; align-items: flex-start; gap: 10px; min-width: 0; width: 100%; }
.copy-picker__icon {
  display: grid; place-items: center; flex-shrink: 0;
  width: 30px; height: 30px; margin-top: 1px; border-radius: 8px;
  color: rgb(var(--v-theme-primary)); background: rgba(var(--v-theme-primary), .1);
}
.copy-picker__text { display: flex; flex-direction: column; gap: 3px; min-width: 0; flex: 1; font-size: .6875rem; line-height: 1.45; }
.copy-picker__name { display: flex; flex-wrap: wrap; align-items: center; gap: 2px 8px; color: var(--operation-muted); }
.copy-picker__name strong { font-size: .75rem; font-weight: 600; overflow-wrap: anywhere; color: rgb(var(--v-theme-on-surface)); }
.copy-picker__provider { font-size: .6875rem; }
.copy-picker__size { font-size: .6875rem; font-variant-numeric: tabular-nums; white-space: nowrap; }
.copy-picker__path { color: var(--operation-muted); }
.copy-picker__badges { display: flex; flex-wrap: wrap; align-items: center; gap: 4px 6px; margin-top: 2px; }
.copy-picker__badge {
  display: inline-flex; align-items: center; gap: 4px;
  padding: 0 7px; border-radius: 999px;
  font-size: .625rem; font-weight: 500; line-height: 1.7;
  background: rgba(var(--v-theme-on-surface), .06); color: var(--operation-muted);
  &--primary { background: rgba(var(--v-theme-primary), .14); color: rgb(var(--v-theme-primary)); }
  &--info { background: rgba(var(--v-theme-info), .14); color: rgb(var(--v-theme-info)); }
  &--success { background: rgba(var(--v-theme-success), .12); color: rgb(var(--v-theme-success)); }
  &--warning { background: rgba(var(--v-theme-warning), .14); color: rgb(var(--v-theme-warning)); }
}
.copy-picker__dot { width: 5px; height: 5px; border-radius: 50%; background: currentColor; }
</style>
