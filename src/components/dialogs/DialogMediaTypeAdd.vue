<template>
  <AppDialog
    v-if="dialog"
    :model-value="dialog"
    :title="t('media.type.adding_media_type')"
    icon="shape-plus-outline"
    :buttons="buttons"
    :guard="guard"
  >
    <v-form
      v-model="valid"
      ref="form"
      @submit.prevent="addMeta"
    >
      <!-- Browsers submit a form with several fields on Enter only if it has a submit button. -->
      <button type="submit" hidden />
      <v-text-field
        v-model="name"
        autofocus
        :rules="[nameRules]"
        :label="t('common.name')"
        variant="outlined"
        density="comfortable"
        rounded="lg"
        class="mb-3"
        hide-details="auto"
      />

      <v-combobox
        v-model="extensions"
        :hide-no-data="!search"
        :items="[]"
        :rules="[v => v.length > 0 || t('validation.extension_required')]"
        v-model:search="search"
        hide-selected
        :label="t('media.type.extensions')"
        :hint="t('media.type.file_extensions_hint')"
        multiple
        chips
        closable-chips
        variant="outlined"
        density="comfortable"
        rounded="lg"
        class="mb-3"
        hide-details="auto"
        persistent-hint
      >
        <template #no-data>
          <v-list-item @click="addExt">
            <span class="mr-2 text-subtitle-2">{{ t('common.add') }}</span>
            <v-chip size="small">
              {{ search }}
            </v-chip>
          </v-list-item>
        </template>
      </v-combobox>

      <DialogIcons
        :icon="icon"
        @apply="changeIcon"
      />
    </v-form>
  </AppDialog>
</template>

<script setup lang="ts">
import {ref, computed, defineAsyncComponent} from 'vue'
import {useI18n} from 'vue-i18n'
import type {VFormInstance} from '@/types/vue'
import {notifyRequestError} from '@/services/requestErrorNotice'
import {typedApi} from '@/services/typedApi'
import {validateName} from '@/services/formatUtils'
import AppDialog from '@/components/elements/AppDialog.vue'
import {useUnsavedGuard} from '@/composable/useUnsavedGuard'

const DialogIcons = defineAsyncComponent(() => import('@/components/dialogs/DialogIcons.vue'))

defineProps({
  dialog: Boolean,
})

const emit = defineEmits(['close', 'added'])

const {t} = useI18n()
const form = ref<VFormInstance>(null)

const valid = ref(false)
const saving = ref(false)
const name = ref('')
const extensions = ref<string[]>([])
const search = ref('')
const icon = ref('shape')

const buttons = computed(() => [
  {
    icon: 'plus',
    text: t('common.add'),
    color: 'success',
    shortcut: 'mod+s',
    loading: saving.value,
    function: () => {
      void addMeta()
    },
  },
])

function addExt() {
  if (search.value && !extensions.value.includes(search.value)) {
    extensions.value.push(search.value)
    search.value = ''
  }
}

function changeIcon(selectedIcon: string) {
  icon.value = selectedIcon
}

function nameRules(string: string) {
  const result = validateName(string)
  return result === true ? true : t(result)
}

async function addMeta() {
  if (saving.value) return
  if (form.value) {
    const {valid: isValid} = await form.value.validate()
    if (!isValid || saving.value) return
  }

  saving.value = true
  try {
    await typedApi.createMediaType({
      name: name.value,
      extensions: [...extensions.value].sort().join(','),
      icon: icon.value,
    })

    emit('added')
    close()
  } catch (error) {
    console.error('Error adding media type:', error)
    void notifyRequestError(error)
  } finally {
    saving.value = false
  }
}

function close() {
  if (form.value) {
    form.value.reset()
  }
  name.value = ''
  extensions.value = []
  search.value = ''
  icon.value = 'shape'

  emit('close')
}

const guard = useUnsavedGuard({
  snapshot: () => ({name: name.value || '', extensions: extensions.value || [], icon: icon.value}),
  close,
  busy: () => saving.value,
})
</script>
