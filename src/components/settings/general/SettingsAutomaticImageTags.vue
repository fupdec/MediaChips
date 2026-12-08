<template>
  <SettingsSection id="settings-automatic-image-tags">
    <div class="mx-4">
      <SettingsCategoryDivider :title="t('automatic_image_tags.title')" icon="tag-check-outline"/>
      <p class="text-body-2 text-medium-emphasis mb-4">{{ t('automatic_image_tags.hint') }}</p>
      <v-alert v-if="error" type="error" variant="tonal" class="mb-4">{{ error }}</v-alert>
      <v-autocomplete
        :model-value="config.metaIds"
        :items="categories"
        item-title="pickerTitle"
        item-value="id"
        :label="t('automatic_image_tags.categories')"
        :hint="t('automatic_image_tags.categories_hint')"
        persistent-hint
        multiple
        chips
        closable-chips
        variant="outlined"
        :disabled="busy || loading"
        @update:model-value="save({enabled: config.enabled, metaIds: $event})"
      />
      <v-switch
        :model-value="config.enabled"
        :label="t('automatic_image_tags.enable')"
        :disabled="busy || loading || (!config.enabled && !config.metaIds.length)"
        :loading="busy"
        color="primary"
        inset
        @update:model-value="save({...config, enabled: Boolean($event)})"
      />
      <v-alert v-if="modelMissing" type="info" variant="tonal" class="mb-4">
        {{ t('automatic_image_tags.model_hint') }}
      </v-alert>
      <p v-if="config.enabled" class="text-caption mb-4">{{ t('automatic_image_tags.running') }}</p>
      <p class="text-caption text-medium-emphasis mb-3">{{ t('automatic_image_tags.undo_hint') }}</p>
      <div class="d-flex flex-wrap ga-2">
        <v-btn variant="tonal" size="small" :to="{path: '/settings', query: {section: 'clip_embedding_backfill'}}">
          {{ t('settings_labels.database.clip_embedding_backfill') }}
        </v-btn>
        <v-btn variant="text" size="small" :to="{path: '/settings', query: {section: 'change_history'}}">
          {{ t('change_history.title') }}
        </v-btn>
      </div>
    </div>
  </SettingsSection>
</template>

<script setup lang="ts">
import {computed, onMounted, ref} from 'vue'
import {useI18n} from 'vue-i18n'
import {useAppStore} from '@/stores/app'
import {typedApi} from '@/services/typedApi'
import {leafCategoryOptions} from '@/utils/tagCategoryTree'
import SettingsSection from '@/components/ui/SettingsSection.vue'
import SettingsCategoryDivider from '@/components/ui/SettingsCategoryDivider.vue'

const {t} = useI18n()
const app = useAppStore()
const config = ref({enabled: false, metaIds: [] as number[]})
const loading = ref(true)
const busy = ref(false)
const error = ref('')
const modelMissing = ref(false)
const categories = computed(() => leafCategoryOptions((app.meta || []).filter(meta => meta.categoryKind !== 'person')))

async function save(next: {enabled: boolean; metaIds: number[]}) {
  if (busy.value || loading.value) return
  busy.value = true
  error.value = ''
  const value = {...next, enabled: next.enabled && next.metaIds.length > 0}
  const previous = config.value
  config.value = value
  try {
    await typedApi.putSetting('automaticImageTags', JSON.stringify(value))
  } catch (err) {
    config.value = previous
    error.value = err instanceof Error ? err.message : String(err)
  } finally { busy.value = false }
}

onMounted(async () => {
  try {
    const [settings, model] = await Promise.all([typedApi.getSettings(), typedApi.getClipModelStatus()])
    const stored = settings.data.find(row => row.option === 'automaticImageTags')?.value
    if (stored) {
      try {
        const parsed = JSON.parse(String(stored))
        const allowed = new Set(categories.value.map(meta => Number(meta.id)))
        config.value = {enabled: parsed?.enabled === true, metaIds: Array.isArray(parsed?.metaIds) ? parsed.metaIds.filter((id: number) => allowed.has(id)) : []}
      } catch { /* A malformed stored setting remains disabled. */ }
    }
    modelMissing.value = !['loaded', 'downloaded'].includes(model.data.status || '')
  } catch (err) {
    error.value = err instanceof Error ? err.message : String(err)
  } finally { loading.value = false }
})
</script>
