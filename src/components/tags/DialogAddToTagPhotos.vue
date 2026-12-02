<template>
  <v-dialog model-value :fullscreen="smAndDown" scrollable width="520" @update:model-value="emit('close')">
    <v-card rounded="xl">
      <DialogHeader
        icon="account-box-outline"
        :header="t('tags.photos_add_to_tag')"
        :subheader="t('galleries.selected_count', {count: mediaIds.length}, mediaIds.length)"
        :buttons="buttons"
        closable
        @close="emit('close')"
      />
      <v-card-text class="pa-4">
        <div class="text-body-2 text-medium-emphasis mb-3">{{ t('tags.photos_add_to_tag_hint') }}</div>
        <v-autocomplete
          v-model="tagId"
          :items="performerOptions"
          item-title="name"
          item-value="id"
          :label="t('tags.photos_choose_tag')"
          variant="outlined"
          density="comfortable"
          rounded="lg"
          hide-details
          autofocus
        />
      </v-card-text>
    </v-card>
  </v-dialog>
</template>

<script setup lang="ts">
import {computed, ref} from 'vue'
import {useI18n} from 'vue-i18n'
import {useDisplay} from 'vuetify'
import {useAppStore} from '@/stores/app'
import DialogHeader from '@/components/elements/DialogHeader.vue'
import {typedApi} from '@/services/typedApi'
import {setNotification} from '@/services/notificationService'

const props = defineProps<{
  mediaIds: number[]
}>()

const emit = defineEmits<{
  close: []
}>()

const {t} = useI18n()
const appStore = useAppStore()
const {smAndDown} = useDisplay()

const tagId = ref<number | null>(null)
const busy = ref(false)
const buttons = computed(() => [{
  icon: 'plus',
  text: t('common.add'),
  color: 'success',
  variant: 'flat',
  disabled: tagId.value == null,
  loading: busy.value,
  action: add,
}])

const performerOptions = computed(() => {
  const personMetaIds = new Set(
    appStore.meta.filter((meta) => meta.categoryKind === 'person').map((meta) => meta.id),
  )
  return appStore.tags
    .filter((tag) => tag.metaId != null && personMetaIds.has(tag.metaId))
    .map((tag) => ({id: Number(tag.id), name: String(tag.name ?? '')}))
})

async function add() {
  if (tagId.value == null || busy.value) return
  busy.value = true
  try {
    const res = await typedApi.addTagPhotosFromLibrary(tagId.value, props.mediaIds)
    const {added, duplicates, skipped, limitReached} = res.data
    if (added.length) {
      setNotification({
        type: 'success',
        text: t('tags.photos_from_library_done', {count: added.length}, added.length),
      })
    } else {
      const reason = limitReached
        ? t('tags.photos_limit_reached')
        : duplicates ? t('tags.photos_already_added') : t('tags.photos_from_library_skipped', {count: skipped}, skipped)
      setNotification({type: 'info', text: reason})
    }
    emit('close')
  } catch (error) {
    setNotification({
      type: 'error',
      title: t('common.error'),
      text: error instanceof Error ? error.message : t('common.unknown'),
    })
  } finally {
    busy.value = false
  }
}
</script>
