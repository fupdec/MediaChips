<template>
  <div
    v-if="kinds.some(kind => kind !== 'local')"
    class="media-catalog-source-info"
    :class="{'media-catalog-source-info--compact': compact}"
  >
    <div class="media-catalog-source-info__summary">
      <v-chip class="media-catalog-source-info__name" size="x-small" :prepend-icon="kinds.length === 1 ? sourceIcon(kinds[0]) : 'mdi-cloud-outline'" variant="tonal">
        {{ media.sourceNames || kinds.map(kind => t(`sources.catalog.kinds.${kind}`)).join(', ') }}
      </v-chip>
      <!-- The full variant sits under the list of copies, where every copy shows its own availability. -->
      <v-chip v-if="compact" size="x-small" variant="tonal" :color="media.availability === 'available' ? 'success' : media.availability === 'unavailable' ? 'warning' : undefined" :title="t('sources.catalog.observation_hint')">
        {{ t('sources.catalog.states.' + (media.availability || 'unknown')) }}
      </v-chip>
    </div>
    <MediaOfflineCopy v-if="!compact && kinds.some(kind => ['nas', 'gdrive', 'onedrive', 'dropbox'].includes(kind))" :media-id="media.id" />
    <v-tooltip location="top" max-width="360" open-on-focus>
      <template #activator="{props: tooltipProps}">
        <v-btn v-bind="tooltipProps" class="media-catalog-source-info__hint" icon="mdi-information-outline"
          variant="text" size="x-small" :aria-label="hintLabel" />
      </template>
      {{ hintLabel }}
    </v-tooltip>
  </div>
</template>

<script setup lang="ts">
import MediaOfflineCopy from './MediaOfflineCopy.vue'
import {computed} from 'vue'
import {useI18n} from 'vue-i18n'
import type {MediaItem} from '@shared/entities/media'
const props = withDefaults(defineProps<{media: MediaItem; compact?: boolean}>(), {
  compact: false,
})
const {t} = useI18n()
const sourceIcon = (kind: string) => kind === 'gdrive' ? 'mdi-google-drive' : kind === 'dropbox' ? 'mdi-dropbox' : kind === 'onedrive' ? 'mdi-microsoft-onedrive' : 'mdi-server-network'
const kinds = computed((): string[] => {
  try {
    const tokens = JSON.parse(props.media.sourceTokens || '[]')
    return Array.isArray(tokens) ? tokens.filter(token => ['local', 'nas', 'gdrive', 'onedrive', 'dropbox', 'web'].includes(token)) : []
  } catch { return [] }
})
const hintLabel = computed(() => (
  props.compact
    ? t('media.preview.hover_remote_unavailable')
    : t('sources.catalog.offline_editing')
))
</script>

<style scoped>
.media-catalog-source-info { display: flex; flex-wrap: wrap; align-items: center; gap: 4px 8px; padding: 8px 0 2px; }
.media-catalog-source-info:not(.media-catalog-source-info--compact) { align-items: flex-start; padding: 0 2px; }
.media-catalog-source-info:not(.media-catalog-source-info--compact) .media-catalog-source-info__summary { min-height: 26px; }
.media-catalog-source-info--compact {
  padding: 4px 0 0;
  gap: 4px;
}
.media-catalog-source-info__name { height: auto; min-height: 22px; padding-block: 2px; }
.media-catalog-source-info__name :deep(.v-chip__content) { white-space: normal; overflow-wrap: anywhere; }
.media-catalog-source-info__summary { display: flex; flex-wrap: wrap; align-items: center; gap: 4px; max-width: 100%; }
.media-catalog-source-info__hint { color: rgba(var(--v-theme-on-surface), .55); }
</style>
