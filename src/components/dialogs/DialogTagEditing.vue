<template>
  <EditDialogShell
    :show="dialogsStore.tagEditing.show"
    :header="t('common.editing')"
    :subheader="tag?.name"
    :breadcrumbs="meta?.name ? [meta.name] : []"
    :dirty="formDirty"
    :loading="saving"
    :buttons="buttons"
    v-model:unsaved-confirm="unsavedConfirm"
    @visibility-change="onDialogVisibilityChange"
    @request-close="requestClose"
    @discard="forceClose"
  >
    <EditPinnedMetaValues
      v-if="tag && meta"
      :key="`${tag.id}-${editReloadKey}`"
      layout="hero"
      v-model:hide-media-panel="mediaPanelHidden"
      @close="requestClose"
      @dirty-change="formDirty = $event"
      :tag="tag"
      :meta="meta"
      ref="editingComponent"
    >
      <template v-if="images[currentIndex]" #rail-media>
        <EditDialogMediaPanel
          rail
          mode="tag"
          :suggest-query="suggestQuery"
          :images="images"
          :current-index="currentIndex"
          @edited="onImageEdited"
        />
      </template>
      <template #rail>
        <EditDialogHistoryAction entity-type="tag" :entity-id="Number(tag.id)" placement="rail" :disabled="formDirty" @restored="requestClose" />
      </template>
      <template #media>
        <div class="tag-edit-media">
          <TagImagesEditor
            :tag-id="Number(tag.id)"
            :suggest-query="suggestQuery"
            :images="images"
            :current-index="currentIndex"
            @update:current-index="currentIndex = $event"
            @edited="onImageEdited"
          />
          <TagEnrollmentQuality
            v-if="tag?.id && meta?.id"
            ref="enrollmentQualityRef"
            class="tag-edit-media__quality"
            :tag-id="Number(tag.id)"
            :meta-id="Number(meta.id)"
          />
        </div>
        <div class="edit-dialog-media-actions">
          <EditDialogHistoryAction entity-type="tag" :entity-id="Number(tag.id)" placement="media" :disabled="formDirty" @restored="requestClose" />
        </div>
      </template>
    </EditPinnedMetaValues>

    <template #dialogs>
      <DialogOpenverse
        v-if="tag?.id"
        v-model="openverseOpen"
        :tag-id="Number(tag.id)"
        :initial-query="suggestQuery"
        @imported="eventBus.emit('scraperGotImages')"
      />
      <DialogConfirm
        v-if="is_show_dialog_delete_confirm"
        variant="delete"
        :dialog="is_show_dialog_delete_confirm"
        :text="t('media.move_to_trash_confirm')"
        :check-box-text="t('actions.delete_permanently')"
        :check-box="deletePermanently"
        @update:check-box="deletePermanently = $event"
        @delete="deleteTag"
        @close="is_show_dialog_delete_confirm = false"
      />
    </template>
  </EditDialogShell>
</template>

<script setup lang="ts">
import {ref, computed, onMounted, onBeforeUnmount, shallowRef, nextTick, watch} from 'vue'
import {useRouter} from 'vue-router'
import {useI18n} from 'vue-i18n'
import {notifyRequestError} from '@/services/requestErrorNotice'
import {useDialogsStore} from '@/stores/dialogs'
import {useItemsStore} from '@/stores/items'
import {useAppStore} from '@/stores/app'
import {useScraperStore} from "@mediachips/plugin-adult/stores/scraper"
import {notifyPerformerAutoScrapeFailure} from '@mediachips/plugin-adult/services/performerScraperNotify'
import {autoScrapeStudioTag} from '@mediachips/plugin-adult/services/studioAutoScrape'
import {notifyStudioAutoScrapeFailure} from '@mediachips/plugin-adult/services/studioScraperNotify'
import {isStudioCategory} from '@mediachips/plugin-adult/utils/studioCategory'
import {useNotificationsStore} from "@/stores/notifications"
import {isAdultUiAvailable} from '@/services/adultFeatures'
import {isTmdbUiAvailable, isTmdbPersonCategory} from '@/services/tmdbFeatures'
import {autoScrapeTmdbPersonTag} from '@mediachips/plugin-tmdb/services/tmdbPersonAutoScrape'
import {typedApi} from '@/services/typedApi'
import {checkFileExists} from '@/services/fileService'
import {isThumbUnavailable, resolveTagThumbDisplayUrl} from '@/utils/thumbSource'
import {refreshTagThumbDisplay} from '@/utils/tagThumbRefresh'
import {checkCurrentPage, getUrlParam} from '@/services/routeService'
import path from 'path-browserify'
import EditDialogShell from '@/components/dialogs/editing/EditDialogShell.vue'
import EditDialogHistoryAction from '@/components/dialogs/editing/EditDialogHistoryAction.vue'
import {useEditDialogGuard, type EditDialogHeaderButton} from '@/composable/useEditDialog'
import EditPinnedMetaValues from '@/components/items/EditPinnedMetaValues.vue'
import EditDialogMediaPanel from '@/components/items/EditDialogMediaPanel.vue'
import TagImagesEditor from '@/components/tags/TagImagesEditor.vue'
import DialogOpenverse from '@/components/tags/DialogOpenverse.vue'
import TagEnrollmentQuality from '@/components/tags/TagEnrollmentQuality.vue'
import {useEventBus} from "@/utils/eventBus"
import {useItemsListSync} from '@/composable/itemsListSync'
import {reloadTagsCatalog} from '@/composable/appCatalogs'
import {refreshPageTag} from '@/composable/pageTagLayoutRemount'
import {invalidateTagHoverCache} from '@/services/tagHoverCache'
import DialogConfirm from "@/components/dialogs/DialogConfirm.vue"
import {buildSuggestionQuery} from '@/utils/tagImageSuggestions'
import type {ImageEditedPayload} from '@/components/dialogs/DialogImageEditing.vue'
import {
  TAG_AVATAR_SAVE_WIDTH,
  TAG_HEADER_SAVE_WIDTH,
  TAG_IMAGE_SAVE_WIDTH,
} from '@shared/tagImages'

interface TagImage {
  type: string
  path: string
  src: string
  aspectRatio: number
  width: number
  height: number
  key: string
  missing?: boolean
}

interface EditComponentInstance {
  save?: () => Promise<boolean>
  tryApplyAutoColorFromImage?: (color: string) => void
  reload?: () => Promise<void>
  isDirty?: () => boolean
}

const router = useRouter()
const dialogsStore = useDialogsStore()
const itemsStore = useItemsStore()
const store = useAppStore()
const scraperStore = useScraperStore()
const notificationsStore = useNotificationsStore()
const eventBus = useEventBus()
const listSync = useItemsListSync()
const {t} = useI18n()

const images = ref<TagImage[]>([])
const buttons = ref<EditDialogHeaderButton[]>([])
const openverseOpen = ref(false)
const debounceTimer = ref<ReturnType<typeof setTimeout> | null>(null)
const is_show_dialog_delete_confirm = ref(false)
const deletePermanently = ref(false)
const editingComponent = ref<EditComponentInstance | null>(null)
const enrollmentQualityRef = ref<{
  reload?: () => Promise<void>
  applyResult?: (data: Record<string, unknown> | null) => void
  beginRefresh?: () => void
} | null>(null)
const currentIndex = shallowRef(0)
const editReloadKey = ref(0)
const mediaPanelHidden = ref(false)
const {formDirty, unsavedConfirm, forceClose, requestClose, onVisibilityChange: onDialogVisibilityChange} = useEditDialogGuard({
  isOpen: () => dialogsStore.tagEditing.show,
  setOpen: (show) => { dialogsStore.tagEditing.show = show },
  editingComponent,
  save: () => save(),
})

const tag = computed(() => dialogsStore.tagEditing.tag)
const suggestQuery = computed(() => buildSuggestionQuery(tag.value?.name, tag.value?.synonyms))
const meta = computed(() => dialogsStore.tagEditing.meta)

const isTagPage = computed(() => checkCurrentPage(router.currentRoute.value, 'tag'))

const initButtons = () => {
  buttons.value = [
    {
      icon: 'delete',
      text: t('common.delete'),
      color: 'error',
      variant: 'flat',
      action: () => {
        deletePermanently.value = false
        is_show_dialog_delete_confirm.value = true
      }
    }
  ]

  if (isAdultUiAvailable() && meta.value?.scraper) {
    buttons.value.push({
      icon: 'search-web',
      text: t('actions.scrape_info'),
      color: 'info',
      variant: 'flat',
      group: 'tpdb',
      action: openScraper
    })
    buttons.value.push({
      icon: 'cloud-download',
      // Icon-only inside the TPDB group: the label would repeat "TPDB"; the tooltip keeps it.
      title: t('actions.auto_scrape_info'),
      color: 'info',
      variant: 'tonal',
      group: 'tpdb',
      action: autoScrape
    })
    buttons.value.push({
      icon: 'face-recognition',
      text: t('actions.camgirlfinder'),
      color: 'info',
      variant: 'tonal',
      action: openCamGirlFinder
    })
  }

  if (isAdultUiAvailable() && isStudioCategory(meta.value, itemsStore.sortedAssigned)) {
    buttons.value.push({
      icon: 'cloud-download',
      text: t('actions.auto_scrape_info'),
      color: 'info',
      variant: 'flat',
      group: 'tpdb',
      action: autoScrapeStudio,
    })
  }

  if (isTmdbUiAvailable() && isTmdbPersonCategory(meta.value)) {
    buttons.value.push({
      icon: 'movie-search-outline',
      text: t('actions.tmdb_person'),
      color: 'primary',
      variant: 'flat',
      group: 'tmdb',
      action: openTmdbPersonScraper,
    })
    buttons.value.push({
      icon: 'cloud-download',
      title: t('actions.tmdb_person_auto'),
      color: 'primary',
      variant: 'tonal',
      group: 'tmdb',
      action: autoScrapeTmdbPerson,
    })
  }

  buttons.value.push({
    icon: 'image-search-outline',
    text: t('openverse.title'),
    color: 'info',
    kind: 'tonal',
    action: () => { openverseOpen.value = true },
  })

  buttons.value.push({
    icon: 'content-save',
    text: t('common.save'),
    color: 'success',
    variant: 'flat',
    shortcut: 'mod+s',
    action: save,
  })
}

const getImages = async ({cacheBust = false}: {cacheBust?: boolean} = {}) => {
  images.value = []
  if (!tag.value || !meta.value) return

  const imageTypes = [
    {type: 'main', aspectRatio: meta.value.imageAspectRatio || 1, width: TAG_IMAGE_SAVE_WIDTH},
    {type: 'avatar', aspectRatio: 1, width: TAG_AVATAR_SAVE_WIDTH},
    {type: 'header', aspectRatio: 2.3, width: TAG_HEADER_SAVE_WIDTH},
  ]

  for (const imgType of imageTypes) {
    const fileName = `${tag.value.id}_${imgType.type}.jpg`
    const imgPath = path.join(
      store.dbPath,
      'meta',
      String(meta.value.id),
      fileName,
    )
    const exists = await checkFileExists(imgPath)
    const src = exists
      ? resolveTagThumbDisplayUrl({
          dbPath: store.dbPath,
          metaId: meta.value.id,
          tagId: tag.value.id,
          type: imgType.type,
          cacheBust,
        })
      : ''

    // Always expose every slot (including avatar/header) so Edit/Add stays available
    // even when the file was never created or was deleted.
    images.value.push({
      type: imgType.type,
      path: imgPath,
      src: src && !isThumbUnavailable(src) ? src : '',
      aspectRatio: imgType.aspectRatio,
      width: imgType.width,
      height: Math.floor(imgType.width / imgType.aspectRatio),
      key: `${imgType.type}-${tag.value.id}`,
      missing: !exists || !src || isThumbUnavailable(src),
    })
  }

  if (currentIndex.value >= images.value.length) {
    currentIndex.value = 0
  }
}

const onImageEdited = async (payload?: ImageEditedPayload) => {
  if (tag.value && meta.value) {
    refreshTagThumbDisplay(itemsStore, store.dbPath, meta.value.id, tag.value.id)
  }
  await getImages({cacheBust: true})

  // Rebuild face references in DB for this person, then refresh quality UI.
  if (tag.value?.id) {
    enrollmentQualityRef.value?.beginRefresh?.()
    try {
      const response = await typedApi.enrollTagFaces({
        tagId: Number(tag.value.id),
        force: true,
      })
      const data = response.data as {
        skipped?: boolean
        quality?: Record<string, unknown> | null
      } | undefined
      if (data?.quality) {
        enrollmentQualityRef.value?.applyResult?.(data.quality)
      } else if (!data?.skipped) {
        void enrollmentQualityRef.value?.reload?.()
      } else {
        enrollmentQualityRef.value?.applyResult?.(null)
      }
    } catch {
      void enrollmentQualityRef.value?.reload?.()
    }
  } else {
    void enrollmentQualityRef.value?.reload?.()
  }

  if (payload?.extractedColor) {
    editingComponent.value?.tryApplyAutoColorFromImage?.(payload.extractedColor)
  }
  if (!tag.value || !meta.value) return
  invalidateTagHoverCache(meta.value.id, tag.value.id)
  listSync.getItemsFromDb({
    ids: [tag.value.id],
    type: 'tag'
  })
}

const deleteTag = async () => {
  if (!tag.value || !meta.value) return

  const deletedTagId = tag.value.id
  const deletedMetaId = meta.value.id
  const deletedTagName = tag.value.name

  try {
    await typedApi.deleteEntityOne('tag', {
      metaId: deletedMetaId,
      id: deletedTagId,
      permanent: deletePermanently.value,
    })

    invalidateTagHoverCache(deletedMetaId, deletedTagId)

    if (itemsStore.type === 'media') {
      const visibleIds = itemsStore.itemsOnPage.map((item) => item.id)
      for (const itemId of visibleIds) {
        itemsStore.removeTagFromItem({itemId, tagId: deletedTagId})
      }
    }

    itemsStore.removeItem(deletedTagId)

    listSync.removeEntitiesFromState({
      ids: [deletedTagId],
      type: 'tag',
    })

    await reloadTagsCatalog()

    forceClose()

    notificationsStore.setNotification({
      context: [tag.value?.name, meta.value?.name],
      type: 'info',
      title: t('meta.dialogs.tag_deleted'),
      text: deletedTagName,
    })

    const routeTagId = getUrlParam(router.currentRoute.value, 'tagId')
    const isDeletingCurrentPageTag = isTagPage.value
      && routeTagId != null
      && Number(routeTagId) === Number(deletedTagId)

    if (isDeletingCurrentPageTag) {
      await router.push(`/meta?metaId=${deletedMetaId}`)
      await nextTick()
    }

    listSync.getItemsFromDb({type: 'tag'})
  } catch (error) {
    console.error('Error deleting tag:', error)
    void notifyRequestError(error)
  }
}

const saving = ref(false)

const save = async () => {
  if (!editingComponent.value?.save) {
    console.error('Component or method not available')
    return
  }

  saving.value = true
  const saved = await editingComponent.value.save().finally(() => { saving.value = false })
  if (!saved) return

  const savedTagId = tag.value?.id
  const savedMetaId = meta.value?.id

  if (savedMetaId != null && savedTagId != null) {
    invalidateTagHoverCache(savedMetaId, savedTagId)
  }

  if (isTagPage.value) {
    void refreshPageTag()
  }

  if (savedTagId != null) {
    listSync.getItemsFromDb({ids: [savedTagId], type: 'tag'})
  }

  // Nested tag links on media cards: save() already reloaded the tags catalog and
  // patched the edited tag card; refresh visible media so nested chips stay current.
  if (itemsStore.type === 'media') {
    const mediaIds = itemsStore.itemsOnPage.map((item) => item.id)
    if (mediaIds.length) {
      listSync.getItemsFromDb({ids: mediaIds, type: 'media'})
    }
  }

  forceClose()
}

const openScraper = () => {
  if (tag.value?.name) {
    scraperStore.query = tag.value.name
  }
  dialogsStore.scraper.show = true
}

const openCamGirlFinder = () => {
  if (!tag.value || !meta.value) return
  dialogsStore.openCamGirlFinder({
    query: tag.value.name || '',
    tag: tag.value,
    meta: meta.value,
  })
}

const openTmdbPersonScraper = () => {
  if (!tag.value || !meta.value) return
  dialogsStore.tmdbPersonScraper.tag = {...tag.value}
  dialogsStore.tmdbPersonScraper.meta = {...meta.value}
  dialogsStore.tmdbPersonScraper.show = true
}

const refreshTagAfterScrape = async () => {
  if (!tag.value || !meta.value) return
  refreshTagThumbDisplay(itemsStore, store.dbPath, meta.value.id, tag.value.id)
  invalidateTagHoverCache(meta.value.id, tag.value.id)
  try {
    const response = await typedApi.getTagById(tag.value.id)
    if (response.data) {
      dialogsStore.tagEditing.tag = response.data
    }
  } catch (error) {
    console.error('Error refreshing tag after scrape:', error)
  }
  listSync.getItemsFromDb({ids: [tag.value.id], type: 'tag'})
  if (isTagPage.value) {
    void refreshPageTag()
  }
  editReloadKey.value += 1
  getImages({cacheBust: true})
}

const autoScrape = async () => {
  if (!tag.value || !meta.value) return

  dialogsStore.process.show = true
  dialogsStore.process.text = t('scraper.auto_scrape_in_progress', { name: tag.value.name || '' })

  try {
    const result = await scraperStore.autoScrapeTag({
      tag: tag.value,
      meta: meta.value,
    })

    if (result.success) {
      notificationsStore.setNotification({
        context: [tag.value?.name, meta.value?.name],
        type: 'success',
        title: t('scraper.auto_scrape_done'),
        text: result.performerName || tag.value.name || '',
      })
      await refreshTagAfterScrape()
    } else {
      notifyPerformerAutoScrapeFailure({
        result,
        meta: meta.value,
        t: (key, params) => t(key, params || {}),
      })
    }
  } finally {
    dialogsStore.process.show = false
    dialogsStore.process.text = null
  }
}

const autoScrapeStudio = async () => {
  if (!tag.value || !meta.value) return

  dialogsStore.process.show = true
  dialogsStore.process.text = t('scraper.auto_scrape_in_progress', {name: tag.value.name || ''})

  try {
    const result = await autoScrapeStudioTag({
      tag: tag.value,
      meta: meta.value,
    })

    if (result.success) {
      notificationsStore.setNotification({
        context: [tag.value?.name, meta.value?.name],
        type: 'success',
        title: t('scraper.auto_scrape_done'),
        text: result.siteName || tag.value.name || '',
      })
      await refreshTagAfterScrape()
    } else {
      notifyStudioAutoScrapeFailure({
        result,
        t: (key, params) => t(key, params || {}),
      })
    }
  } finally {
    dialogsStore.process.show = false
    dialogsStore.process.text = null
  }
}

const autoScrapeTmdbPerson = async () => {
  if (!tag.value || !meta.value) return

  dialogsStore.process.show = true
  dialogsStore.process.text = t('tmdb.auto_scrape_in_progress', {name: tag.value.name || ''})

  try {
    const result = await autoScrapeTmdbPersonTag({
      tag: tag.value,
      meta: meta.value,
      dbPath: store.dbPath,
    })

    if (result.success) {
      notificationsStore.setNotification({
        context: [tag.value?.name, meta.value?.name],
        type: result.error === 'image_failed' ? 'warning' : 'success',
        title: result.error === 'image_failed'
          ? t('tmdb.auto_scrape_image_failed')
          : t('tmdb.auto_scrape_done'),
        text: result.personName || tag.value.name || '',
      })
      await refreshTagAfterScrape()
    } else {
      notificationsStore.setNotification({
        context: [tag.value?.name, meta.value?.name],
        type: result.error === 'not_found' ? 'warning' : 'error',
        title: t('tmdb.auto_scrape_failed'),
        text: tag.value.name || '',
      })
    }
  } finally {
    dialogsStore.process.show = false
    dialogsStore.process.text = null
  }
}

const handleScraperImages = () => {
  if (tag.value && meta.value) {
    refreshTagThumbDisplay(itemsStore, store.dbPath, meta.value.id, tag.value.id)
    invalidateTagHoverCache(meta.value.id, tag.value.id)
  }
  getImages({cacheBust: true})
  if (!tag.value) return
  listSync.getItemsFromDb({ids: [tag.value.id], type: 'tag'})
}

watch(
  () => dialogsStore.tmdbPersonScraper.show,
  async (show, wasShow) => {
    if (wasShow && !show && tag.value && meta.value) {
      invalidateTagHoverCache(meta.value.id, tag.value.id)
      try {
        const response = await typedApi.getTagById(tag.value.id)
        if (response.data) {
          dialogsStore.tagEditing.tag = response.data
        }
      } catch (error) {
        console.error('Error refreshing tag after TMDB person scrape:', error)
      }
      listSync.getItemsFromDb({ids: [tag.value.id], type: 'tag'})
      editReloadKey.value += 1
      getImages({cacheBust: true})
    }
  },
)

watch(() => meta.value?.id, () => {
  initButtons()
})

onMounted(() => {
  initButtons()
  getImages()

  eventBus.on('scraperGotImages', handleScraperImages)
})

onBeforeUnmount(() => {
  eventBus.off('scraperGotImages', handleScraperImages)
  if (debounceTimer.value) clearTimeout(debounceTimer.value)
})
</script>

<style scoped>
.tag-edit-media {
  position: relative;
}

.tag-edit-media__quality {
  position: absolute;
  right: 10px;
  top: 10px;
  z-index: 2;
  margin-top: 0;
}
</style>
