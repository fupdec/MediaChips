<template>
  <AppDialog
    :model-value="Boolean(filter)"
    :title="t('filters.editing_filter_name')"
    icon="form-textbox"
    :buttons="buttons"
    :guard="guard"
  >
    <v-form
      ref="form"
      class="filter-rename"
      @submit.prevent="save"
    >
      <v-btn
        icon
        variant="tonal"
        color="primary"
        rounded="xl"
        size="48"
        :aria-label="t('meta.fields.select_icon')"
        :title="t('meta.fields.select_icon')"
        @click="showIconPicker = true"
      >
        <v-icon size="20">mdi-{{ icon || DEFAULT_ICON }}</v-icon>
      </v-btn>

      <v-text-field
        v-model="name"
        :label="t('filters.filter_name')"
        :rules="[nameRules]"
        autofocus
        variant="outlined"
        density="comfortable"
        rounded="lg"
        hide-details="auto"
      />
    </v-form>

    <DialogIcons
      v-model="showIconPicker"
      :icon="icon || DEFAULT_ICON"
      hide-activator
      @apply="icon = $event"
    />
  </AppDialog>
</template>

<script setup lang="ts">
import {computed, defineAsyncComponent, ref, watch} from 'vue'
import {useI18n} from 'vue-i18n'
import AppDialog from '@/components/elements/AppDialog.vue'
import {useUnsavedGuard} from '@/composable/useUnsavedGuard'
import {getSavedFilters} from '@/services/filterService'
import {validateName} from '@/services/formatUtils'
import {notifyRequestError} from '@/services/requestErrorNotice'
import {typedApi} from '@/services/typedApi'
import type {SavedFilter} from '@/types/stores'
import type {VFormInstance} from '@/types/vue'

const DialogIcons = defineAsyncComponent(() => import('@/components/dialogs/DialogIcons.vue'))

const DEFAULT_ICON = 'bookmark'

/** Name and icon of a saved filter. Open while `filter` is set. */
const props = defineProps<{filter: SavedFilter | null}>()
const emit = defineEmits<{close: []}>()

const {t} = useI18n()
const form = ref<VFormInstance>(null)
const name = ref('')
const icon = ref('')
const saving = ref(false)
const showIconPicker = ref(false)

const guard = useUnsavedGuard({
  snapshot: () => ({name: name.value || '', icon: icon.value}),
  close: () => emit('close'),
  busy: () => saving.value,
})

const buttons = computed(() => [{
  icon: 'content-save',
  text: t('common.save'),
  color: 'success',
  shortcut: 'mod+s',
  loading: saving.value,
  action: save,
}])

watch(() => props.filter, (filter) => {
  if (!filter) return
  name.value = filter.name || ''
  icon.value = String(filter.icon || '')
  guard.markClean()
}, {immediate: true})

function nameRules(value: string) {
  const result = validateName(value)
  return result === true ? true : t(result)
}

async function save() {
  const id = Number(props.filter?.id)
  if (!id || saving.value) return
  const validation = await form.value?.validate()
  if (!validation?.valid || saving.value) return

  saving.value = true
  try {
    await typedApi.updateSavedFilter(id, {name: name.value.trim(), icon: icon.value})
    emit('close')
    void getSavedFilters()
  } catch (error) {
    // Keep the dialog open with the user's edits.
    console.error(error)
    void notifyRequestError(error)
  } finally {
    saving.value = false
  }
}
</script>

<style scoped>
.filter-rename {
  display: grid;
  grid-template-columns: auto minmax(0, 1fr);
  gap: 10px;
  align-items: start;
}
</style>
