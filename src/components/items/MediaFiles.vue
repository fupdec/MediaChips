<!-- Files of the card in an editing form, together with the window for operations on them. -->
<template>
  <div>
    <DialogOriginalOperations v-model="operationsOpen" :media-ids="[Number(media.id)]" :copy-id="copyId" :initial-kind="kind" @changed="onChanged" />
    <MediaCopies ref="copies" :media="media" @operate="open" @path-change="reportPath($event.path)">
      <template #source><MediaCatalogSourceInfo :media="media" /></template>
    </MediaCopies>
  </div>
</template>

<script setup lang="ts">
import {defineAsyncComponent, ref} from 'vue'
import {parseMediaFilePath} from '@shared/mediaPath'
import type {OriginalOperation} from '@shared/originalOperations'
import MediaCopies from '@/components/items/MediaCopies.vue'
import MediaCatalogSourceInfo from '@/components/items/MediaCatalogSourceInfo.vue'
import type {MediaItem} from '@/types/stores'

const DialogOriginalOperations = defineAsyncComponent(() => import('@/components/dialogs/DialogOriginalOperations.vue'))
defineProps<{media: MediaItem}>()
/** The card's own file has another path now. */
const emit = defineEmits<{pathChange: [patch: Partial<MediaItem>]}>()
const copies = ref<InstanceType<typeof MediaCopies>>()
const operationsOpen = ref(false)
const copyId = ref<string>()
const kind = ref<OriginalOperation['kind']>()
function open(id?: string, operation?: OriginalOperation['kind']) {
  copyId.value = id
  kind.value = operation
  operationsOpen.value = true
}
/** The card's title does not follow the file name, so it is left out. */
function reportPath(value?: string) {
  if (!value) return
  const {path, basename, ext} = parseMediaFilePath(value)
  emit('pathChange', {path, basename, ext})
}
async function onChanged() {
  await copies.value?.refresh()
  reportPath(copies.value?.primaryPath())
}
defineExpose({open})
</script>
