<template>
  <v-dialog
    v-model="operationsStore.create_folder_move_media.dialog"
    :fullscreen="smAndDown"
    scrollable
    width="760"
  >
    <v-card rounded="xl">
      <DialogHeader
        icon="folder-move-outline"
        @close="operationsStore.create_folder_move_media.dialog =false"
        :header="t('media.organize.title')"
        :buttons="buttons"
        closable
      />

      <v-card-subtitle class="mt-4 pb-2">
        {{ t('media.organize.root_folder') }}
      </v-card-subtitle>

      <v-card-text>
        <div class="d-flex flex-wrap ga-2 mb-4">
          <v-btn
            v-if="isElectron"
            @click="chooseDirNative"
            color="primary"
            rounded="pill"
            variant="flat"
          >
            <v-icon start>mdi-folder-open</v-icon>
            {{ t('settings_labels.database.select_folder') }}
          </v-btn>
          <v-btn
            @click="showBrowseDialog = true"
            color="primary"
            rounded="pill"
            :variant="isElectron ? 'tonal' : 'flat'"
          >
            <v-icon start>mdi-folder-search-outline</v-icon>
            {{ t('media.adding.browse_folders') }}
          </v-btn>
          <TagMoveHistory :disabled="busy" />
        </div>
        <p class="text-caption mb-3">{{ t('originals.errors.same_volume_required') }}</p>

        <v-text-field
          :model-value="root_folder"
          @update:model-value="onRootFolderInput"
          :label="t('settings_labels.database.path_to_folder')"
          variant="outlined"
          rounded="pill"
          density="compact"
          hide-details
        ></v-text-field>

        <div class="mt-4 mb-2 text-subtitle-2">
          {{ t('widgets.stats.tags') }}
        </div>
        <v-chip-group v-if="meta_list.length" column>
          <v-chip
            v-for="i in meta_list"
            :key="i.id"
            @click="addTag(i)"
            variant="outlined"
          >
            <v-icon start>mdi-{{ i.icon }}</v-icon>
            {{ i.name }}
          </v-chip>
        </v-chip-group>

        <v-alert
          v-else-if="metas.length === 0"
          type="info"
          class="text-caption"
          variant="tonal"
          rounded="xl"
          density="compact"
        >
          {{ t('media.organize.no_pinned_tag_meta') }}
        </v-alert>

        <div v-else>{{ t('media.organize.no_more_tags') }}</div>

        <div class="mt-4 mb-2 text-subtitle-2">
          {{ t('media.organize.folder_structure') }}
        </div>
        <v-chip-group v-if="structure.length" column>
          <draggable
            v-model="structure"
            v-bind="dragOptions"
            item-key="id"
            class="d-flex flex-wrap"
          >
            <template #item="{element, index}">
              <div class="d-flex align-center">
                <v-icon v-if="index > 0" size="small">mdi-slash-forward</v-icon>
                <v-chip
                  @click="remove(element, index)"
                  variant="outlined"
                  class="ml-1"
                >
                  <v-icon start>mdi-{{ element.icon }}</v-icon>
                  {{ element.name }}
                </v-chip>
              </div>
            </template>
          </draggable>
        </v-chip-group>

        <v-alert
          v-else
          type="info"
          class="text-caption"
          variant="tonal"
          density="compact"
          rounded="xl"
        >
          {{ t('media.organize.click_tag_to_add') }}
        </v-alert>

        <div v-if="structure.length && root_folder" class="mt-4">
          <strong>{{ t('media.organize.summary', {count: moves.length, skipped: plan.length - moves.length}) }}</strong>
          <v-virtual-scroll :items="plan" max-height="260" class="my-2">
            <template #default="{item}">
              <div class="d-flex align-center py-2 border-b text-caption" style="overflow-wrap: anywhere">
                <v-checkbox-btn
                  v-if="item.move"
                  class="flex-grow-0"
                  :aria-label="item.source"
                  :model-value="!excluded.has(item.id)"
                  @update:model-value="toggle(item.id)"
                />
                <v-icon v-else class="mx-3">mdi-minus-circle-outline</v-icon>
                <div>
                  <div>{{ item.source || '#' + item.id }}</div>
                  <div v-if="item.reason" class="text-medium-emphasis">{{ t('media.organize.' + item.reason) }}</div>
                  <div v-else class="text-primary">→ {{ item.target }}</div>
                </div>
              </div>
            </template>
          </v-virtual-scroll>
          <v-checkbox v-model="confirmed" :disabled="!moves.length || busy" hide-details
            :label="t('media.organize.confirm')" />
        </div>
      </v-card-text>
    </v-card>
  </v-dialog>

  <DialogBrowseFolder
    v-model="showBrowseDialog"
    :initial-path="root_folder || ''"
    @confirm="onBrowseConfirm"
  />
</template>

<script setup lang="ts">
import {ref, computed, onMounted, watch} from 'vue'
import {useDisplay} from 'vuetify'
import {useI18n} from 'vue-i18n'
import {storeToRefs} from 'pinia'
import draggable from 'vuedraggable'
import {useAppStore} from '@/stores/app'
import {useItemsStore} from '@/stores/items'
import {useOperationsStore} from '@/stores/operations'
import TagMoveHistory from './TagMoveHistory.vue'
import DialogHeader from '@/components/elements/DialogHeader.vue'
import DialogBrowseFolder from '@/components/dialogs/DialogBrowseFolder.vue'
import {checkFileExists} from '@/services/fileService'
import {setNotification} from '@/services/notificationService'
import {
  planTagMoves,
  loadOrganizeByTagPrefs,
  saveOrganizeByTagPrefs,
} from '@/services/organizeMediaByTag'
import {useItemsListSync} from '@/composable/itemsListSync'
import {normalizePastedFilePath} from '@/utils/filePathInput'
import type {Meta} from '@/types/stores'

interface DialogHeaderButton {
  icon?: string
  text?: string
  color?: string
  variant?: string
  disabled?: boolean
  function?: () => void | Promise<void>
}

const {smAndDown} = useDisplay()
const {t} = useI18n()
const mainStore = useAppStore()
const itemsStore = useItemsStore()
const operationsStore = useOperationsStore()
const listSync = useItemsListSync()
const {
  isElectron,
  tags: allTags,
} = storeToRefs(mainStore)


const meta_list = ref<Meta[]>([])
const structure = ref<Meta[]>([])
const root_folder = ref<string | null>(null)

const showBrowseDialog = ref(false)

const onRootFolderInput = (value: string) => {
  root_folder.value = String(normalizePastedFilePath(value) ?? '')
}

const dragOptions = {
  animation: 200,
  group: "description",
  disabled: false,
  ghostClass: "ghost",
}

const ITEMS = computed(() => itemsStore)

const metas = computed((): Meta[] => {
  return ITEMS.value?.assigned?.map(i => i.meta)?.filter((i): i is Meta => Boolean(i?.type === "array")) || []
})

const getMetaList = () => {
  meta_list.value = [...metas.value]
}

const initFolder = () => {
  const prefs = loadOrganizeByTagPrefs()
  if (prefs?.root) {
    root_folder.value = prefs.root
    return
  }
  const ids = operationsStore.create_folder_move_media?.ids || []
  const item = ITEMS.value?.entities?.find(i => i.id === ids[0])
  if (item?.path) {
    const end = Math.max(item.path.lastIndexOf('/'), item.path.lastIndexOf('\\'))
    if (end >= 0) root_folder.value = item.path.slice(0, end === 0 || (end === 2 && item.path[1] === ':') ? end + 1 : end)
  }
}

const applyRememberedStructure = () => {
  const prefs = loadOrganizeByTagPrefs()
  if (!prefs?.metaIds?.length) return
  const byId = new Map(metas.value.map((meta) => [Number(meta.id), meta]))
  const next: Meta[] = []
  for (const metaId of prefs.metaIds) {
    const meta = byId.get(Number(metaId))
    if (!meta) continue
    next.push(meta)
    byId.delete(Number(metaId))
  }
  if (!next.length) return
  structure.value = next
  meta_list.value = [...byId.values()]
}

const addTag = (tag: Meta) => {
  meta_list.value = meta_list.value.filter(i => i.id !== tag.id)
  structure.value.push(tag)
}

const remove = (meta: Meta, index: number) => {
  structure.value.splice(index, 1)
  meta_list.value.push(meta)
}

const onBrowseConfirm = (paths: string[]) => {
  const next = paths[0]
  if (!next) return
  root_folder.value = next
}

const chooseDirNative = async () => {
  try {
    const result = await window.electronAPI?.invoke?.('showOpenDialog', ['openDirectory']) as {
      filePaths?: string[]
    } | undefined
    if (result?.filePaths?.length) {
      root_folder.value = result.filePaths[0] ?? null
    }
  } catch (error) {
    console.error('Error choosing directory:', error)
  }
}

const excluded = ref(new Set<number>())
const confirmed = ref(false)
const busy = ref(false)
const plan = computed(() => planTagMoves({
  ids: operationsStore.create_folder_move_media.ids || [],
  root: root_folder.value || '',
  metaIds: structure.value.map(meta => Number(meta.id)),
  mediaById: new Map(itemsStore.entities.map(item => [Number(item.id), item])),
  tagsById: new Map((allTags.value || []).map(tag => [Number(tag.id), tag])),
}))
const moves = computed(() => plan.value.flatMap(row => row.move && !excluded.value.has(row.id) ? [row.move] : []))
watch(moves, () => { confirmed.value = false })

function toggle(id: number) {
  if (excluded.value.has(id)) excluded.value.delete(id)
  else excluded.value.add(id)
}

const organizeFiles = async () => {
  const selected = moves.value
  if (!confirmed.value || !selected.length || busy.value) return
  if (!root_folder.value) {
    await setNotification({
      type: "error",
      text: t('media.organize.select_root_folder'),
    })
    return
  }

  try {
    busy.value = true
    const exists = await checkFileExists(root_folder.value)
    if (!exists) {
      await setNotification({
        type: "error",
        title: t('media.organize.root_folder_missing'),
        text: root_folder.value,
      })
      return
    }

    if (selected !== moves.value || !confirmed.value) return
    const moveItems = selected
    const metaIds = structure.value.map(meta => Number(meta.id))
    if (moveItems.length > 0) {
      saveOrganizeByTagPrefs({root: root_folder.value, metaIds})
      operationsStore.moving.items = moveItems
      operationsStore.moving.ids = []
      operationsStore.moving.callback = (movedIds) => {
        listSync.getItemsFromDb({ids: movedIds, type: 'media'})
      }
      if (!await operationsStore.moveFiles()) return
    }

    if (ITEMS.value) {
      ITEMS.value.selection = []
    }

    operationsStore.create_folder_move_media.dialog = false
  } catch (error) {
    console.error('Error organizing files:', error)
    await setNotification({
      type: "error",
      text: t('media.organize.error', {message: error instanceof Error ? error.message : String(error)}),
    })
  } finally {
    busy.value = false
  }
}

const buttons = computed<DialogHeaderButton[]>(() => [{
  icon: 'folder-move-outline',
  text: t('common.move'),
  color: 'primary',
  variant: 'flat',
  disabled: !confirmed.value || !moves.value.length || busy.value,
  function: organizeFiles,
}])

onMounted(() => {
  getMetaList()
  initFolder()
  applyRememberedStructure()
})
</script>