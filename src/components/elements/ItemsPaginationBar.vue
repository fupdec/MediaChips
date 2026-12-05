<template>
  <div v-if="pages > 1" class="items-pagination pagination-container">
    <div class="items-pagination__pill">
      <v-btn
        v-if="page > 1"
        icon="mdi-page-first"
        variant="text"
        size="x-small"
        :aria-label="t('items.pagination_first')"
        :title="t('items.pagination_first')"
        @click="go(1)"
      />
      <v-btn
        icon="mdi-chevron-left"
        variant="text"
        size="x-small"
        :disabled="page <= 1"
        :aria-label="t('items.pagination_prev')"
        :title="`${t('items.pagination_prev')} (PageUp, Shift: −10)`"
        @click="go(page - 1)"
      />

      <template v-for="n in visiblePages" :key="n">
        <form
          v-if="n === page"
          class="items-pagination__counter"
          @submit.prevent="submit"
          @click="inputRef?.focus()"
        >
          <input
            ref="inputRef"
            v-model="draft"
            class="items-pagination__input"
            type="text"
            inputmode="numeric"
            autocomplete="off"
            :style="{ width: inputWidth + 'ch' }"
            :aria-label="t('common.page_of', {page, total: pages})"
            @focus="onFocus"
            @blur="onBlur"
            @input="onInput"
            @keydown.up.prevent="step(1, $event)"
            @keydown.down.prevent="step(-1, $event)"
            @keydown.esc.prevent="inputRef?.blur()"
          />
          <v-icon
            v-if="!focused"
            class="items-pagination__edit-icon"
            icon="mdi-pencil-outline"
            size="12"
          />
          <button
            v-else
            type="submit"
            class="items-pagination__go"
            :aria-label="t('items.jump_to_page_hint')"
            @mousedown.prevent
          >
            <v-icon icon="mdi-keyboard-return" size="14" />
          </button>
          <v-tooltip activator="parent" location="top" :disabled="focused">
            {{ t('items.jump_to_page_hint') }}
          </v-tooltip>
        </form>
        <button
          v-else
          type="button"
          class="items-pagination__page"
          @click="go(n)"
        >
          {{ n }}
        </button>
      </template>

      <button
        v-if="!lastPageVisible"
        type="button"
        class="items-pagination__page items-pagination__last"
        :aria-label="t('items.pagination_page', {page: pages})"
        @click="go(pages)"
      >
        / {{ pages }}
      </button>

      <v-btn
        icon="mdi-chevron-right"
        variant="text"
        size="x-small"
        :disabled="page >= pages"
        :aria-label="t('items.pagination_next')"
        :title="`${t('items.pagination_next')} (PageDown, Shift: +10)`"
        @click="go(page + 1)"
      />
      <!-- No separate "last page" button: the last page is always reachable,
           either as a number in the window or through the "/ N" jump. -->
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { isBlockingOverlayOpen, isTypingTarget } from '@/utils/keyboardTarget'

const props = defineProps({
  page: { type: Number, required: true },
  jumpPage: { type: Number, default: null },
  pages: { type: Number, required: true },
  // how many page numbers to show around the current one (settings)
  totalVisible: { type: Number, default: 7 },
  // global hotkeys: PageUp / PageDown (Shift ±10). Enable on one instance only.
  keyboard: { type: Boolean, default: false },
})

const emit = defineEmits(['update:page', 'update:jumpPage', 'change', 'jump'])

const { t } = useI18n()
const inputRef = ref<HTMLInputElement | null>(null)
const draft = ref(String(props.page))
const digits = computed(() => Math.max(String(props.pages).length, 1))
// Grows with what is typed (and never narrower than the page count), so multi-digit jumps stay visible.
const inputWidth = computed(() => Math.max(digits.value, draft.value.length, 2) + 0.5)

// Window of nearest pages centered on the current one.
const visiblePages = computed(() => {
  const size = Math.min(Math.max(Math.trunc(props.totalVisible) || 1, 1), props.pages)
  const half = Math.floor((size - 1) / 2)
  const start = Math.min(Math.max(props.page - half, 1), props.pages - size + 1)
  return Array.from({ length: size }, (_, i) => start + i)
})

// The "/ N" jump is redundant once the last page is already among the numbers.
const lastPageVisible = computed(() => visiblePages.value.includes(props.pages))

const focused = ref(false)

const reset = () => {
  draft.value = String(props.page)
}

// Digits only; anything above the last page snaps to the last page right away.
const onInput = () => {
  const digitsOnly = draft.value.replace(/\D+/g, '')
  draft.value = digitsOnly && Number(digitsOnly) > props.pages ? String(props.pages) : digitsOnly
}

const onFocus = () => {
  focused.value = true
  inputRef.value?.select()
}

const onBlur = () => {
  focused.value = false
  reset()
}

watch(
  () => props.page,
  () => {
    if (document.activeElement !== inputRef.value) reset()
  },
)

const clamp = (value: number) => Math.min(Math.max(Math.trunc(value), 1), props.pages)

const go = (value: number) => {
  const target = clamp(value)
  if (target === props.page) return
  emit('update:page', target)
  emit('change', target)
}

// ↑/↓ in the input only change the draft; blur restores the current page, Enter commits.
const step = (dir: 1 | -1, e: KeyboardEvent) => {
  const base = draft.value ? Number(draft.value) : props.page
  draft.value = String(clamp(base + dir * (e.shiftKey ? 10 : 1)))
  inputRef.value?.select()
}

const submit = () => {
  if (!draft.value || Number(draft.value) < 1) return reset()
  const target = clamp(Number(draft.value))
  emit('update:jumpPage', target)
  emit('jump', target)
  draft.value = String(target)
  inputRef.value?.blur()
}

const onKeydown = (e: KeyboardEvent) => {
  if (e.defaultPrevented || e.ctrlKey || e.metaKey || e.altKey || props.pages <= 1) return
  if (e.code !== 'PageUp' && e.code !== 'PageDown') return
  if (isTypingTarget(e.target) || isBlockingOverlayOpen()) return

  e.preventDefault()
  go(props.page + (e.code === 'PageDown' ? 1 : -1) * (e.shiftKey ? 10 : 1))
}

onMounted(() => props.keyboard && window.addEventListener('keydown', onKeydown, true))
onBeforeUnmount(() => window.removeEventListener('keydown', onKeydown, true))
</script>

<style lang="scss" scoped>
.items-pagination {
  display: flex;
  justify-content: center;

  &__pill {
    display: inline-flex;
    align-items: center;
    max-width: 100%;
    gap: 2px;
    padding: 6px;
    border-radius: 999px;
    background: rgba(var(--v-theme-on-surface), 0.05);
    box-shadow: inset 0 0 0 1px rgba(var(--v-theme-on-surface), 0.07);
  }

  // Round icon buttons: same width and height regardless of global .v-btn rules.
  &__pill :deep(.v-btn--icon) {
    flex: 0 0 auto;
    width: 28px !important;
    height: 28px !important;
    min-width: 0;
    margin: 0;
    padding: 0;
    border-radius: 50%;
  }

  &__page {
    min-width: 28px;
    padding: 2px 6px;
    border: 0;
    border-radius: 999px;
    background: transparent;
    color: rgba(var(--v-theme-on-surface), 0.65);
    font-size: 0.85rem;
    font-weight: 500;
    font-variant-numeric: tabular-nums;
    cursor: pointer;
    transition: background 0.15s, color 0.15s;

    &:hover {
      background: rgba(var(--v-theme-primary), 0.12);
      color: rgb(var(--v-theme-primary));
    }
  }

  &__counter {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 2px 8px 2px 10px;
    border-radius: 999px;
    background: rgba(var(--v-theme-primary), 0.14);
    font-size: 0.95rem;
    font-weight: 700;
    font-variant-numeric: tabular-nums;
    cursor: text;
    // Visible field outline so the current page reads as an editable "go to page" box.
    box-shadow: inset 0 0 0 1px rgba(var(--v-theme-primary), 0.5);
    transition: box-shadow 0.15s, background 0.15s;

    &:hover {
      background: rgba(var(--v-theme-primary), 0.2);
    }

    &:focus-within {
      background: rgb(var(--v-theme-surface));
      box-shadow: 0 0 0 1.5px rgb(var(--v-theme-primary));
    }
  }

  &__edit-icon {
    color: rgb(var(--v-theme-primary));
    opacity: 0.7;
  }

  &__go {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 20px;
    height: 20px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: rgb(var(--v-theme-primary));
    color: rgb(var(--v-theme-on-primary));
    cursor: pointer;
  }

  &__input {
    padding: 0;
    border: 0;
    outline: 0;
    background: transparent;
    color: rgb(var(--v-theme-primary));
    font: inherit;
    text-align: center;
  }

  &__last {
    margin: 0 4px 0 2px;
    color: rgba(var(--v-theme-on-surface), 0.45);
  }
}
</style>
