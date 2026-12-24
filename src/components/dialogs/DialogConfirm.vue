<template>
  <v-dialog
    v-model="model"
    :persistent="isPersistent"
    :width="DIALOG_WIDTHS.sm"
    scrollable
    :aria-labelledby="textId"
  >
    <v-card
      class="confirm-dialog"
      rounded="xl"
    >
      <v-card-text
        ref="body"
        class="confirm-dialog__body text-center px-6"
        :class="(variant === 'delete' || variant === 'warning') ? 'pt-6' : 'pt-8'"
      >
        <div
          v-if="variant === 'delete' || variant === 'warning'"
          class="confirm-dialog__icon mb-4"
          :class="variant === 'delete' ? 'confirm-dialog__icon--error' : 'confirm-dialog__icon--warning'"
          aria-hidden="true"
        >
          <v-icon
            icon="mdi-alert-outline"
            size="28"
            :color="variant === 'delete' ? 'error' : 'warning'"
          />
        </div>

        <div
          :id="textId"
          class="confirm-dialog__text text-body-1"
          :class="variant === 'delete' ? 'error-text' : undefined"
        >
          <slot><span v-html="sanitizeInlineHtml(checkBox && permanentText ? permanentText : text)" /></slot>
        </div>

        <v-alert
          v-if="notice"
          type="warning"
          variant="tonal"
          density="compact"
          class="mt-4 text-left text-body-2"
        >
          {{ notice }}
          <div
            v-if="noticeActionText"
            class="mt-2"
          >
            <v-btn
              size="small"
              variant="tonal"
              color="warning"
              rounded="pill"
              prepend-icon="mdi-link-variant-off"
              @click="emit('noticeAction')"
            >
              {{ noticeActionText }}
            </v-btn>
          </div>
        </v-alert>

        <v-checkbox
          v-if="checkBoxText"
          :model-value="checkBox"
          :label="checkBoxText"
          color="error"
          hide-details
          density="compact"
          class="mt-4 text-left"
          @update:model-value="onPrimaryCheck(Boolean($event))"
        />
        <v-checkbox
          v-if="checkBox2Text"
          :model-value="checkBox2"
          :label="checkBox2Text"
          :disabled="checkBox2RequiresPrimary && !checkBox"
          color="error"
          hide-details
          density="compact"
          class="mt-1 text-left"
          @update:model-value="onSecondaryCheck(Boolean($event))"
        />

        <v-alert
          v-if="warnOriginalDeletion && checkBox && checkBox2"
          role="alert"
          type="error"
          variant="tonal"
          class="mt-4 text-left"
        >
          {{ t('media.delete_originals_warning') }}
        </v-alert>

        <v-text-field
          v-if="confirmPhrase"
          v-model="typedPhrase"
          :label="confirmPhraseLabel || t('common.type_to_confirm', {phrase: confirmPhrase})"
          :placeholder="confirmPhrase"
          variant="outlined"
          density="compact"
          hide-details
          class="mt-4 text-left"
          autocomplete="off"
          spellcheck="false"
          @keydown.enter.prevent="confirm"
        />
      </v-card-text>

      <v-card-actions class="confirm-dialog__actions px-5 pb-5 pt-1">
        <v-btn
          v-if="closable"
          variant="text"
          rounded="pill"
          class="px-4"
          :disabled="loading"
          @click="close"
        >
          <v-icon
            v-if="!cancelText"
            icon="mdi-close"
            start
          />
          {{ cancelLabel }}
        </v-btn>

        <v-spacer />

        <v-btn
          :color="confirmColor"
          variant="flat"
          rounded="pill"
          class="px-5"
          :disabled="!phraseMatches || loading"
          :loading="loading"
          @click="confirm"
        >
          <v-icon
            v-if="!confirmText"
            icon="mdi-check"
            start
          />
          {{ confirmLabel }}
        </v-btn>

        <v-spacer v-if="!closable" />
      </v-card-actions>
    </v-card>
  </v-dialog>
</template>

<script setup lang="ts">
import {sanitizeInlineHtml} from '@/utils/sanitizeHtml'
import {computed, ref, useId, watch} from 'vue'
import type {ComponentPublicInstance} from 'vue'
import {useI18n} from 'vue-i18n'
import {useDialogHotkeys} from '@/composable/useDialogHotkeys'
import {DIALOG_WIDTHS} from '@/utils/dialogSizes'

const {t} = useI18n()

const emit = defineEmits<{
  'update:dialog': [value: boolean]
  'update:checkBox': [value: boolean]
  'update:checkBox2': [value: boolean]
  close: []
  confirm: []
  delete: []
  remove: []
  noticeAction: []
}>()

const props = withDefaults(defineProps<{
  dialog: boolean
  text?: string
  /** Replaces the Trash explanation when permanent deletion is selected. */
  permanentText?: string
  /** Warn about deleting original media when both deletion options are selected. */
  warnOriginalDeletion?: boolean
  persistent?: boolean
  closable?: boolean
  variant?: 'confirm' | 'delete' | 'warning'
  /** Name of the action on the confirm button, e.g. "Update paths"; the default is generic. */
  confirmText?: string
  cancelText?: string
  checkBoxText?: string
  checkBox?: boolean
  checkBox2Text?: string
  checkBox2?: boolean
  /** When true, secondary checkbox is disabled until primary is checked. */
  checkBox2RequiresPrimary?: boolean
  /** When set, confirm stays disabled until this phrase is typed. */
  confirmPhrase?: string
  confirmPhraseLabel?: string
  /** Warning shown under the text, with an optional alternative action button. */
  notice?: string
  noticeActionText?: string
  /** Disables actions and keeps the dialog open while an async confirm runs. */
  loading?: boolean
  /** When false, the parent closes the dialog after awaiting the confirm action. */
  autoClose?: boolean
}>(), {
  text: '',
  permanentText: '',
  warnOriginalDeletion: false,
  persistent: false,
  closable: true,
  variant: 'confirm',
  confirmText: '',
  cancelText: '',
  checkBoxText: '',
  checkBox: false,
  checkBox2Text: '',
  checkBox2: false,
  checkBox2RequiresPrimary: false,
  confirmPhrase: '',
  confirmPhraseLabel: '',
  loading: false,
  autoClose: true,
})

const textId = useId()
const typedPhrase = ref('')

watch(() => props.dialog, (open) => {
  if (open) typedPhrase.value = ''
})

const phraseMatches = computed(() => {
  const expected = props.confirmPhrase.trim()
  if (!expected) return true
  return typedPhrase.value.trim().toLocaleLowerCase() === expected.toLocaleLowerCase()
})

const isPersistent = computed(() =>
  props.persistent || props.variant === 'delete' || props.variant === 'warning' || props.loading,
)

const cancelLabel = computed(() => props.cancelText || t('common.cancel'))

const confirmLabel = computed(() => {
  if (props.confirmText) return props.confirmText
  return props.variant === 'delete' ? t('common.delete') : t('common.confirm')
})

const confirmColor = computed(() => {
  if (props.variant === 'delete') return 'error'
  if (props.variant === 'warning') return 'warning'
  return 'success'
})

const model = computed({
  get: () => props.dialog,
  set: (val) => {
    if (!val && props.loading) return
    emit('update:dialog', val)
    if (!val) emit('close')
  },
})

function onPrimaryCheck(value: boolean) {
  emit('update:checkBox', value)
  if (!value && props.checkBox2RequiresPrimary && props.checkBox2) {
    emit('update:checkBox2', false)
  }
}

function onSecondaryCheck(value: boolean) {
  emit('update:checkBox2', value)
  if (value && props.checkBox2RequiresPrimary && !props.checkBox) {
    emit('update:checkBox', true)
  }
}

function close() {
  if (props.loading) return
  model.value = false
}

// Risky confirms ignore outside clicks, but Esc still means "Cancel".
const body = ref<ComponentPublicInstance | null>(null)
useDialogHotkeys({
  element: () => body.value?.$el,
  canEscape: () => isPersistent.value && props.closable && !props.loading,
  onEscape: close,
})

function confirm() {
  if (!phraseMatches.value || props.loading) return
  emit('confirm')
  if (props.variant === 'delete') {
    emit('delete')
    emit('remove')
  }
  if (props.autoClose) {
    model.value = false
  }
}
</script>

<style scoped>
pre {
  white-space: pre-wrap;
  word-break: break-word;
  margin: 0;
}

.error-text {
  color: rgb(var(--v-theme-error));
}

.text-left {
  text-align: left;
}

.confirm-dialog__icon {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 56px;
  height: 56px;
  border-radius: 18px;
}

.confirm-dialog__icon--error {
  color: rgb(var(--v-theme-error));
  background: rgba(var(--v-theme-error), 0.12);
}

.confirm-dialog__icon--warning {
  color: rgb(var(--v-theme-warning));
  background: rgba(var(--v-theme-warning), 0.12);
}

.confirm-dialog__text {
  line-height: 1.45;
  white-space: pre-wrap;
  word-break: break-word;
}

.confirm-dialog__actions {
  flex-wrap: wrap;
  gap: 8px;
}
</style>
