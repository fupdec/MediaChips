import { defineStore } from 'pinia'
import type { AppLogEntry, AppState } from '@/types/stores'
import type { Meta, Tag } from '@shared/entities/meta'

export const useAppStore = defineStore('app', {
  state: (): AppState => ({
    is_app_ready: false,
    localhost: '',
    appVersion: '0.1.0',
    app_title: 'MediaChips',
    dbPath: '',
    mediaPath: '',
    databases: [],
    isElectron: null,
    isLocked: false,
    hover: {
      show: false,
      tagId: null,
      metaId: null,
      data_type: null,
      label: null,
      imageAspectRatio: null,
      mediaWidth: null,
      mediaHeight: null,
      isVideo: false,
      timeout: 0,
      delay: 0,
      anchorMode: 'cursor',
      anchorRect: null,
      anchorX: 0,
      anchorY: 0,
      x: 0,
      y: 0,
      previewWidth: 160,
      previewHeight: 160,
      maxHeight: 0,
    },
    media: [],
    mediaTypes: [],
    meta: [],
    tags: [],
    playlists: [],
    tabs: [],
    filters: {
      visible: false,
    },
    syncDarkModeOs: {
      matchMedia: false,
      func: null,
    },
    config: {},
    window: { focused: true },
    log: [],
  }),
  getters: {
    // Indexes over the catalogs, rebuilt only when the arrays (or ids) change.
    // Every card resolves its chips and the sidebar groups every category
    // through these, so a linear `find`/`filter` per lookup multiplied into
    // cards x chips x tags proxy reads on each page load.
    tagsById(state): Map<number, Tag> {
      const map = new Map<number, Tag>()
      for (const tag of state.tags) map.set(tag.id, tag)
      return map
    },
    metaById(state): Map<number, Meta> {
      const map = new Map<number, Meta>()
      for (const meta of state.meta) map.set(meta.id, meta)
      return map
    },
    /** Tags of each category in catalog order. Shared arrays: copy before sorting. */
    tagsGroupedByMetaId(state): Map<number, readonly Tag[]> {
      const map = new Map<number, Tag[]>()
      for (const tag of state.tags) {
        if (tag.metaId == null) continue
        const list = map.get(tag.metaId)
        if (list) list.push(tag)
        else map.set(tag.metaId, [tag])
      }
      return map
    },
  },
  actions: {
    updateState<K extends keyof AppState>(key: K, value: AppState[K]) {
      this.$patch({ [key]: value } as Pick<AppState, K>)
    },
    addLog({ text, type, color }: Omit<AppLogEntry, 'time'>) {
      this.log.push({ type, text, color, time: Date.now() })
    },

    getTagById(id: number) {
      return this.tagsById.get(id)
    },
    getMetaById(id: number) {
      return this.metaById.get(id)
    },
    getTagsByMetaId(id: number) {
      return [...(this.tagsGroupedByMetaId.get(id) ?? [])]
    },
  },
})

export default useAppStore
