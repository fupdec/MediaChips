<template>
  <DialogOriginalOperations v-if="action.kind === 'originals'" v-model="visible" :media-ids="action.mediaIds" :copy-id="action.copyId" :initial-kind="operationKind" @changed="refresh" />
  <DialogRelinkMedia v-else-if="action.kind === 'relink' && action.media" v-model="visible" :media="action.media" @applied="onRelinked" />
  <DialogChangeHistory v-else-if="action.kind === 'history' && action.media" v-model="visible" entity-type="media" :entity-id="action.media.id">
    <template #activator />
  </DialogChangeHistory>
  <DialogMetadataTransfer v-else-if="action.kind === 'metadata'" v-model="visible" :media-ids="action.mediaIds" />
  <v-dialog v-else-if="action.kind === 'copies' && action.media" v-model="visible" max-width="960" scrollable>
    <v-card rounded="xl">
      <DialogHeader :header="t('copies.title')" icon="file-multiple-outline" closable @close="visible = false" />
      <v-card-text class="pa-4">
        <MediaCopies :media="action.media" standalone @operate="operate" @path-change="refresh" />
      </v-card-text>
    </v-card>
  </v-dialog>
</template>

<script setup lang="ts">
import {computed, defineAsyncComponent, ref, watch} from 'vue'
import {useI18n} from 'vue-i18n'
import type {OriginalOperation} from '@shared/originalOperations'
import {useDialogsStore} from '@/stores/dialogs'
import {useItemsStore} from '@/stores/items'
import {invalidateFileExistsCache} from '@/services/fileService'
import {parseMediaFilePath} from '@shared/mediaPath'
import type {MediaRelinkCandidate} from '@shared/mediaRelink'
import {useItemsListSync} from '@/composable/itemsListSync'
import DialogHeader from '@/components/elements/DialogHeader.vue'
import MediaCopies from '@/components/items/MediaCopies.vue'

const DialogOriginalOperations = defineAsyncComponent(() => import('./DialogOriginalOperations.vue'))
const DialogRelinkMedia = defineAsyncComponent(() => import('./DialogRelinkMedia.vue'))
const DialogChangeHistory = defineAsyncComponent(() => import('./DialogChangeHistory.vue'))
const DialogMetadataTransfer = defineAsyncComponent(() => import('./DialogMetadataTransfer.vue'))
const dialogs = useDialogsStore()
const {t} = useI18n()
const sync = useItemsListSync()
const action = computed(() => dialogs.mediaCardAction)
const visible = computed({
  get: () => action.value.kind !== null,
  set: (value: boolean) => { if (!value) dialogs.mediaCardAction.kind = null },
})
const operationKind = ref<OriginalOperation['kind']>()
watch(visible, open => { if (!open) operationKind.value = undefined })
/** Replaces the list of copies with the operations window for the chosen one. */
function operate(copyId: string, kind: OriginalOperation['kind']) {
  operationKind.value = kind
  dialogs.mediaCardAction = {...action.value, kind: 'originals', copyId}
}
function refresh() {
  sync.getItemsFromDb({ids: [...action.value.mediaIds], type: 'media'})
}
function onRelinked(matches: MediaRelinkCandidate[]) {
  const items = useItemsStore()
  for (const match of matches) {
    const {path, basename, ext} = parseMediaFilePath(match.newPath)
    invalidateFileExistsCache(match.oldPath)
    invalidateFileExistsCache(match.newPath)
    items.updateItem({id: match.id, item: {path, basename, ext}})
  }
  refresh()
  action.value.onRelinked?.()
}
</script>
