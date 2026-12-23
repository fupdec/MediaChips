<template>
  <DialogConfirm
    v-if="modelValue"
    variant="warning"
    :dialog="modelValue"
    :text="t('editing.discard_unsaved_confirm')"
    :cancel-text="t('editing.keep_editing')"
    :confirm-text="t('editing.dont_save')"
    @confirm="emit('discard')"
    @close="emit('update:modelValue', false)"
  />
</template>

<script setup lang="ts">
import {useI18n} from 'vue-i18n'
import DialogConfirm from '@/components/dialogs/DialogConfirm.vue'

/** The one "you have unsaved changes" question for every form dialog. */
defineProps<{modelValue: boolean}>()

const emit = defineEmits<{
  'update:modelValue': [value: boolean]
  discard: []
}>()

const {t} = useI18n()
</script>
