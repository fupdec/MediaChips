<template>
  <section v-if="cards.length" class="missing-trash" data-testid="missing-media-trash">
    <div class="missing-trash__header">
      <div class="missing-trash__title">{{ t('missingMedia.cleanupTitle') }}</div>
      <label class="missing-trash__check">
        <input
          type="checkbox"
          data-testid="select-all-missing"
          :checked="allSelected"
          :indeterminate="selected.length > 0 && !allSelected"
          :disabled="busy || disabled || !bulkCards.length"
          @change="toggleAll(($event.target as HTMLInputElement).checked)"
        />
        <span>{{ t('media_trash.select_all') }}</span>
      </label>
    </div>

    <ul class="missing-trash__list">
      <li v-for="card in visibleCards" :key="card.id">
        <label class="missing-trash__check" :title="formatDisplayPath(card.path)">
          <input
            type="checkbox"
            :checked="selectedSet.has(card.id)"
            :disabled="busy || disabled || !card.path"
            @change="toggle(card.id, ($event.target as HTMLInputElement).checked)"
          />
          <span class="missing-trash__path">{{ formatDisplayPath(card.path) || t('fileAvailability.noPath') }}</span>
          <span v-if="card.disconnectedDrive" class="missing-trash__offline">
            <v-icon icon="mdi-usb-flash-drive-outline" size="14"/>
            {{ t('missingMedia.driveDisconnected') }}
          </span>
        </label>
      </li>
    </ul>

    <div v-if="cards.length > visibleCards.length" class="missing-trash__more">
      <v-btn variant="text" size="small" @click="limit += PAGE_SIZE">
        {{ t('missingMedia.showMore', {count: formatNumber(Math.min(PAGE_SIZE, cards.length - visibleCards.length))}) }}
      </v-btn>
    </div>

    <div class="missing-trash__footer">
      <span class="text-body-2 text-medium-emphasis" role="status">
        {{ t('media_trash.selected_count', {count: selected.length, total: cards.length}) }}
      </span>
      <v-btn
        color="error"
        variant="tonal"
        size="small"
        prepend-icon="mdi-delete-outline"
        data-testid="trash-selected-missing"
        :disabled="!selected.length || busy || disabled"
        :loading="busy"
        @click="trashSelected"
      >
        {{ t('missingMedia.trashSelected', {count: selected.length}) }}
      </v-btn>
    </div>
  </section>
</template>

<script setup lang="ts">
import {computed, ref, watch} from 'vue'
import {useI18n} from 'vue-i18n'
import type {MissingMediaCard, TrashedMissingMedia} from '@shared/fileAvailability'
import {confirmMissingMediaTrash, trashMissingCards} from '@/services/missingMediaService'
import {formatDisplayPath} from '@/utils/displayPath'

const props = defineProps<{
  cards: MissingMediaCard[]
  library: string
  disabled?: boolean
}>()
const emit = defineEmits<{
  trashed: [items: TrashedMissingMedia[]]
  skipped: [items: MissingMediaCard[]]
  busy: [value: boolean]
}>()
const {t, locale} = useI18n()
const PAGE_SIZE = 100
const limit = ref(PAGE_SIZE)
const selectedIds = ref<number[]>([])
const busy = ref(false)

const visibleCards = computed(() => props.cards.slice(0, limit.value))
const selectedSet = computed(() => new Set(selectedIds.value))
const selected = computed(() => props.cards.filter(card => selectedSet.value.has(card.id)))
/** Select-all leaves disconnected drives out unless every remaining card is on one. */
const bulkCards = computed(() => {
  const selectable = props.cards.filter(card => card.path)
  const connected = selectable.filter(card => !card.disconnectedDrive)
  return connected.length ? connected : selectable
})
const allSelected = computed(() => bulkCards.value.length > 0 && bulkCards.value.every(card => selectedSet.value.has(card.id)))

function formatNumber(value: number) {
  return new Intl.NumberFormat(locale?.value === 'cn' ? 'zh-CN' : locale?.value === 'tw' ? 'zh-TW' : locale?.value || 'en').format(value)
}

function toggle(id: number, checked: boolean) {
  selectedIds.value = checked
    ? [...new Set([...selectedIds.value, id])]
    : selectedIds.value.filter(item => item !== id)
}

function toggleAll(checked: boolean) {
  selectedIds.value = checked ? bulkCards.value.map(card => card.id) : []
}

watch(() => props.cards, cards => {
  const ids = new Set(cards.map(card => card.id))
  selectedIds.value = selectedIds.value.filter(id => ids.has(id))
})

async function trashSelected() {
  if (busy.value || props.disabled || !selected.value.length) return
  const cards = [...selected.value]
  const library = props.library
  busy.value = true
  emit('busy', true)
  try {
    if (!await confirmMissingMediaTrash(cards)) return
    const confirmedDrives = [...new Set(cards.flatMap(card => card.disconnectedDrive ? [card.disconnectedDrive] : []))]
    const result = await trashMissingCards(library, cards, confirmedDrives)
    selectedIds.value = []
    if (result.trashed.length) emit('trashed', result.trashed)
    if (result.skipped.length) emit('skipped', result.skipped)
  } finally {
    busy.value = false
    emit('busy', false)
  }
}
</script>

<style scoped>
.missing-trash {
  margin-top: 14px;
  overflow: hidden;
  border: 1px solid rgba(var(--v-theme-on-surface), .1);
  border-radius: 12px;
  background: rgb(var(--v-theme-surface));
}
.missing-trash__header,
.missing-trash__footer {
  display: flex;
  align-items: center;
  justify-content: space-between;
  flex-wrap: wrap;
  gap: 8px 16px;
  padding: 12px 14px;
}
.missing-trash__title {
  font-size: .875rem;
  font-weight: 600;
}
.missing-trash__list {
  list-style: none;
  margin: 0;
  padding: 0;
  max-height: 22rem;
  overflow-y: auto;
  border-block: 1px solid rgba(var(--v-theme-on-surface), .08);
}
.missing-trash__list li + li {
  border-top: 1px solid rgba(var(--v-theme-on-surface), .07);
}
.missing-trash__list .missing-trash__check {
  padding: 8px 14px;
}
.missing-trash__check {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 6px 10px;
  font-size: .8125rem;
  cursor: pointer;
}
.missing-trash__check input {
  flex: none;
  width: 16px;
  height: 16px;
  accent-color: rgb(var(--v-theme-primary));
}
.missing-trash__path {
  flex: 1 1 200px;
  min-width: 0;
  overflow-wrap: anywhere;
}
.missing-trash__offline {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  color: rgb(var(--v-theme-warning));
  font-size: .75rem;
}
.missing-trash__more {
  padding: 4px 14px;
}
</style>
