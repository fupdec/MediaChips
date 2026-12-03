<template>
  <div
    :class="[
      'tag-page',
      `tag-page--${tagPageDesign}`,
    ]"
  >
    <v-container v-if="loadError" class="py-4">
      <v-alert type="error" rounded="xl" variant="tonal">
        {{ loadError }}
      </v-alert>
    </v-container>

    <template v-else>
    <v-container
      v-if="tagPageDesign === 'minimal'"
      class="tag-header-minimal py-4"
    >
      <v-row align="center">
        <v-col cols="12">
          <TagPageHierarchy
            :tag="tag"
            :meta="meta"
            @open-meta="openMetaPage"
          />
        </v-col>
      </v-row>

      <v-row align="center" class="mt-2">
        <v-col cols="auto">
          <v-avatar
            v-if="avatarDisplaySrc"
            :size="avatarSize"
            class="tag-profile-heading__avatar"
          >
            <v-img :src="avatarDisplaySrc" cover />
          </v-avatar>
          <v-icon v-else class="tag-profile-heading__icon" size="40">mdi-{{ meta.icon }}</v-icon>
        </v-col>
        <v-col>
          <div class="tag-profile-heading__name-row d-inline-flex align-center">
            <span class="tag-profile-heading__name text-h4">{{ tag.name }}</span>
            <v-btn
              @click="copyTagName"
              variant="flat"
              icon
              :size="32"
              class="tag-profile-heading__copy ml-2"
              :class="{'tag-profile-heading__copy--done': nameCopied}"
              :title="t('common.copy_name')"
              :aria-label="t('common.copy_name')"
            >
              <v-icon :icon="nameCopied ? 'mdi-check' : 'mdi-content-copy'" size="16" />
            </v-btn>
          </div>
        </v-col>
        <v-col cols="auto" class="d-flex ga-2">
          <v-btn
            :color="isSessionFocused ? 'success' : undefined"
            :variant="isSessionFocused ? 'tonal' : 'tonal'"
            rounded
            @click="toggleSessionFocus"
          >
            <v-icon start>{{ isSessionFocused ? 'mdi-bullseye-arrow' : 'mdi-bullseye' }}</v-icon>
            {{ isSessionFocused ? t('session_focus.remove_from_tray') : t('session_focus.add_to_tray') }}
          </v-btn>
          <v-btn @click="editMetaTag" color="primary" rounded variant="flat">
            <v-icon start>mdi-pencil</v-icon>
            {{ t('common.edit') }}
          </v-btn>
        </v-col>
      </v-row>

      <v-card class="tag-panel tag-panel--flat mt-4" rounded="xl" variant="outlined">
        <v-card-title class="d-flex align-center justify-space-between">
          <span class="tag-metadata-heading d-inline-flex align-center ga-2">
            <v-icon size="20" aria-hidden="true">mdi-card-text-outline</v-icon>
            <span>{{ t('meta.fields.metadata') }}</span>
          </span>
          <v-progress-linear
            :model-value="completionStatus"
            height="4"
            color="primary"
            class="tag-panel__progress ml-4"
            rounded
          />
        </v-card-title>
        <v-card-text>
          <ItemPinnedMeta
            :item="tag"
            :tags="tag.tags"
            :values="tag.values"
            :assignment="pinnedMeta"
            :is-show-all="true"
            type="tag"
            tag-page
          />
        </v-card-text>
      </v-card>

      <v-card v-if="hasClipActions || showMarkerDiscovery" class="tag-panel tag-clips-panel mt-4" rounded="xl" variant="flat">
        <v-card-title class="tag-clips-panel__title d-flex align-center flex-nowrap ga-2">
          <v-icon size="20" aria-hidden="true">mdi-movie-open-play-outline</v-icon>
          <v-tooltip location="top" :text="clipsDisabledReason" :disabled="!hasClipActions || !clipsDisabledReason">
            <template #activator="{ props: hintProps }">
              <h2 v-bind="hintProps" :tabindex="hasClipActions && clipsDisabledReason ? 0 : undefined">
                {{ t(showMarkerDiscovery ? 'marker_moments.clips_title' : 'tags.clips') }}<span v-if="clipCount > 1"> ({{ clipCount }})</span>
              </h2>
            </template>
          </v-tooltip>
        </v-card-title>
        <v-card-text class="tag-play-clips d-flex align-center ga-2 flex-wrap">
          <div v-if="hasClipActions" class="tag-play-clips__group" role="group" :aria-label="t('tags.play_clips_label')">
            <span
              class="tag-play-clips__action"
              :class="{ 'tag-play-clips__action--disabled': Boolean(clipsDisabledReason) }"
            >
              <v-btn
                color="primary"
                variant="flat"
                size="small"
                :loading="playingClips"
                :disabled="Boolean(clipsDisabledReason)"
                @click="playClips('time')"
              >
                <v-icon start>mdi-playlist-play</v-icon>
                {{ t('tags.play_clips_label') }}
              </v-btn>
            </span>
            <v-menu>
              <template #activator="{ props: menuProps }">
                <span
                  class="tag-play-clips__action"
                  :class="{ 'tag-play-clips__action--disabled': Boolean(clipsDisabledReason) }"
                >
                  <v-btn
                    v-bind="menuProps"
                    color="primary"
                    variant="flat"
                    size="small"
                    icon
                    :disabled="Boolean(clipsDisabledReason)"
                  >
                    <v-icon>mdi-menu-down</v-icon>
                  </v-btn>
                </span>
              </template>
              <v-list density="compact" class="tag-clips-menu">
                <v-list-item
                  :title="t('tags.play_clips_in_order')"
                  prepend-icon="mdi-sort-clock-ascending-outline"
                  @click="playClips('time')"
                />
                <v-list-item
                  :title="t('tags.play_clips_shuffle')"
                  prepend-icon="mdi-shuffle-variant"
                  @click="playClips('shuffle')"
                />
              </v-list>
            </v-menu>
          </div>
          <div v-if="hasClipActions" class="tag-play-clips__group" role="group" :aria-label="t('tags.export_clips_label')">
            <span
              class="tag-play-clips__action"
              :class="{ 'tag-play-clips__action--disabled': Boolean(clipsDisabledReason) }"
            >
              <v-btn
                color="secondary"
                variant="flat"
                size="small"
                :loading="exportingClips"
                :disabled="Boolean(clipsDisabledReason)"
                @click="exportClips('time')"
              >
                <v-icon start>mdi-export</v-icon>
                {{ t('tags.export_clips_label') }}
              </v-btn>
            </span>
            <v-menu>
              <template #activator="{ props: menuProps }">
                <span
                  class="tag-play-clips__action"
                  :class="{ 'tag-play-clips__action--disabled': Boolean(clipsDisabledReason) }"
                >
                  <v-btn
                    v-bind="menuProps"
                    color="secondary"
                    variant="flat"
                    size="small"
                    icon
                    :disabled="Boolean(clipsDisabledReason)"
                  >
                    <v-icon>mdi-menu-down</v-icon>
                  </v-btn>
                </span>
              </template>
              <v-list density="compact" class="tag-clips-menu">
                <v-list-item
                  :title="t('tags.play_clips_in_order')"
                  prepend-icon="mdi-sort-clock-ascending-outline"
                  @click="exportClips('time')"
                />
                <v-list-item
                  :title="t('tags.play_clips_shuffle')"
                  prepend-icon="mdi-shuffle-variant"
                  @click="exportClips('shuffle')"
                />
                <v-list-item
                  :title="t('markers.export_mode_folder')"
                  prepend-icon="mdi-folder-multiple-outline"
                  @click="exportClips('time', 'folder')"
                />
              </v-list>
            </v-menu>
          </div>
          <TagSimilarMoments
            v-if="showMarkerDiscovery"
            :key="tag.id"
            :tag-id="Number(tag.id)"
          />
        </v-card-text>
      </v-card>
    </v-container>

    <v-responsive
      v-else
      :aspect-ratio="hasGalleryImages ? headerAspectRatio : undefined"
      class="tag-header"
      :class="{
        'no-header-image': !is_header_exists && !headerUsesColorBg,
        'tag-header--has-bg': Boolean(headerBackgroundSrc),
        'tag-header--color-bg': headerUsesColorBg,
        'tag-header--no-gallery': !hasGalleryImages,
      }"
      :style="headerBackgroundStyle"
    >
      <div
        v-if="headerBackgroundSrc"
        ref="headerBgClip"
        class="tag-header__bg"
        aria-hidden="true"
      >
        <div
          :class="['bg-image', {'bg-header': is_header_exists, 'bg-image--parallax': headerParallaxActive}]"
          :style="headerParallaxStyle"
        >
          <v-img
            v-if="is_header_exists"
            :key="`fill-${upd}`"
            class="bg-image__fill"
            :src="headerBackgroundSrc"
            cover
          />
          <v-img :key="upd" :src="headerBackgroundSrc" :cover="!is_header_exists" />
        </div>
      </div>

      <v-container
        class="profile-container"
        :class="hasGalleryImages ? 'my-6' : 'mt-6 mb-0'"
      >
        <v-row align="center">
          <v-col cols="12">
            <TagPageHierarchy
              :tag="tag"
              :meta="meta"
              @open-meta="openMetaPage"
            />
          </v-col>
        </v-row>

        <v-row style="position: relative;">
          <v-col cols="12">
            <v-card
              class="tag-profile-heading text-h4 text-md-h3 text-xl-h2"
              variant="text"
            >
              <v-avatar
                v-if="avatarDisplaySrc"
                :size="avatarSize"
                class="tag-profile-heading__avatar mr-4 mr-md-8"
              >
                <v-img :src="avatarDisplaySrc" cover />
              </v-avatar>
              <v-icon v-else class="tag-profile-heading__icon" start>mdi-{{ meta.icon }}</v-icon>
              <span class="tag-profile-heading__name-row d-inline-flex align-center">
                <span class="tag-profile-heading__name">{{ tag.name }}</span>
                <v-btn
                  @click="copyTagName"
                  variant="flat"
                  icon
                  :size="32"
                  class="tag-profile-heading__copy ml-2"
                  :class="{'tag-profile-heading__copy--done': nameCopied}"
                  :title="t('common.copy_name')"
                  :aria-label="t('common.copy_name')"
                >
                  <v-icon :icon="nameCopied ? 'mdi-check' : 'mdi-content-copy'" size="16" />
                </v-btn>
              </span>
            </v-card>
          </v-col>
        </v-row>

        <v-row align="start">
          <v-col
            v-if="galleryImages.length > 0"
            cols="12"
            md="3"
            class="d-flex align-self-start"
          >
            <TagPageGallery
              :images="galleryImages"
              :aspect-ratio="meta?.imageAspectRatio"
              :hover-reveal="is_header_exists"
            />
          </v-col>
          <v-col
            cols="12"
            :md="hasGalleryImages ? 9 : 12"
            style="position:relative;"
          >
            <v-expansion-panels v-model="panel" multiple focusable>
              <v-expansion-panel class="rounded-xl tag-panel" :key="0">
                <v-expansion-panel-title class="tag-panel__title" ripple hide-actions style="position: relative">
                  <div class="buttons-right d-flex ga-2">
                    <v-btn @click.stop="editMetaTag" color="primary" class="pr-4" rounded size="small" variant="flat">
                      <v-icon start>mdi-pencil</v-icon>
                      {{ t('common.edit') }}
                    </v-btn>
                  </div>

                  <div class="meta-card-name tag-metadata-heading d-inline-flex align-center ga-2">
                    <v-icon size="20" aria-hidden="true">mdi-card-text-outline</v-icon>
                    <span>{{ t('meta.fields.metadata') }}</span>
                  </div>
                  <v-progress-linear
                    :model-value="completionStatus"
                    height="2"
                    color="primary"
                    class="profile-complete-progress-linear"
                  />
                </v-expansion-panel-title>
                <v-expansion-panel-text>
                  <ItemPinnedMeta
                    :item="tag"
                    :tags="tag.tags"
                    :values="tag.values"
                    :assignment="pinnedMeta"
                    :is-show-all="true"
                    type="tag"
                    tag-page
                  />
                </v-expansion-panel-text>
                <div class="profile-hover-btn show">
                  <v-icon>mdi-chevron-down</v-icon>
                </div>
                <div class="profile-hover-btn hide">
                  <v-icon>mdi-chevron-up</v-icon>
                </div>
              </v-expansion-panel>
            </v-expansion-panels>

            <v-card v-if="hasClipActions || showMarkerDiscovery" class="tag-panel tag-clips-panel mt-4" rounded="xl" variant="flat">
              <v-card-title class="tag-clips-panel__title d-flex align-center flex-nowrap ga-2">
                <v-icon size="20" aria-hidden="true">mdi-movie-open-play-outline</v-icon>
                <v-tooltip location="top" :text="clipsDisabledReason" :disabled="!hasClipActions || !clipsDisabledReason">
                  <template #activator="{ props: hintProps }">
                    <h2 v-bind="hintProps" :tabindex="hasClipActions && clipsDisabledReason ? 0 : undefined">
                      {{ t(showMarkerDiscovery ? 'marker_moments.clips_title' : 'tags.clips') }}<span v-if="clipCount > 1"> ({{ clipCount }})</span>
                    </h2>
                  </template>
                </v-tooltip>
              </v-card-title>
              <v-card-text class="tag-play-clips d-flex align-center ga-2 flex-wrap">
                <div v-if="hasClipActions" class="tag-play-clips__group" role="group" :aria-label="t('tags.play_clips_label')">
                  <span
                    class="tag-play-clips__action"
                    :class="{ 'tag-play-clips__action--disabled': Boolean(clipsDisabledReason) }"
                  >
                    <v-btn
                      color="primary"
                      variant="flat"
                      size="small"
                      :loading="playingClips"
                      :disabled="Boolean(clipsDisabledReason)"
                      @click="playClips('time')"
                    >
                      <v-icon start>mdi-playlist-play</v-icon>
                      {{ t('tags.play_clips_label') }}
                    </v-btn>
                  </span>
                  <v-menu>
                    <template #activator="{ props: menuProps }">
                      <span
                        class="tag-play-clips__action"
                        :class="{ 'tag-play-clips__action--disabled': Boolean(clipsDisabledReason) }"
                      >
                        <v-btn
                          v-bind="menuProps"
                          color="primary"
                          variant="flat"
                          size="small"
                          icon
                          :disabled="Boolean(clipsDisabledReason)"
                        >
                          <v-icon>mdi-menu-down</v-icon>
                        </v-btn>
                      </span>
                    </template>
                    <v-list density="compact" class="tag-clips-menu">
                      <v-list-item
                        :title="t('tags.play_clips_in_order')"
                        prepend-icon="mdi-sort-clock-ascending-outline"
                        @click="playClips('time')"
                      />
                      <v-list-item
                        :title="t('tags.play_clips_shuffle')"
                        prepend-icon="mdi-shuffle-variant"
                        @click="playClips('shuffle')"
                      />
                    </v-list>
                  </v-menu>
                </div>
                <div v-if="hasClipActions" class="tag-play-clips__group" role="group" :aria-label="t('tags.export_clips_label')">
                  <span
                    class="tag-play-clips__action"
                    :class="{ 'tag-play-clips__action--disabled': Boolean(clipsDisabledReason) }"
                  >
                    <v-btn
                      color="secondary"
                      variant="flat"
                      size="small"
                      :loading="exportingClips"
                      :disabled="Boolean(clipsDisabledReason)"
                      @click="exportClips('time')"
                    >
                      <v-icon start>mdi-export</v-icon>
                      {{ t('tags.export_clips_label') }}
                    </v-btn>
                  </span>
                  <v-menu>
                    <template #activator="{ props: menuProps }">
                      <span
                        class="tag-play-clips__action"
                        :class="{ 'tag-play-clips__action--disabled': Boolean(clipsDisabledReason) }"
                      >
                        <v-btn
                          v-bind="menuProps"
                          color="secondary"
                          variant="flat"
                          size="small"
                          icon
                          :disabled="Boolean(clipsDisabledReason)"
                        >
                          <v-icon>mdi-menu-down</v-icon>
                        </v-btn>
                      </span>
                    </template>
                    <v-list density="compact" class="tag-clips-menu">
                      <v-list-item
                        :title="t('tags.play_clips_in_order')"
                        prepend-icon="mdi-sort-clock-ascending-outline"
                        @click="exportClips('time')"
                      />
                      <v-list-item
                        :title="t('tags.play_clips_shuffle')"
                        prepend-icon="mdi-shuffle-variant"
                        @click="exportClips('shuffle')"
                      />
                      <v-list-item
                        :title="t('markers.export_mode_folder')"
                        prepend-icon="mdi-folder-multiple-outline"
                        @click="exportClips('time', 'folder')"
                      />
                    </v-list>
                  </v-menu>
                </div>
                <TagSimilarMoments
                  v-if="showMarkerDiscovery"
                  :key="tag.id"
                  :tag-id="Number(tag.id)"
                />
              </v-card-text>
            </v-card>
          </v-col>
        </v-row>
      </v-container>
    </v-responsive>

    <div v-if="pinnedMedia.length > 0 || pinnedParentMeta.length > 0 || showPhotosTab || showGalleriesTab">
      <div v-show="pinnedMedia.length + pinnedParentMeta.length + (showPhotosTab ? 1 : 0) + (showGalleriesTab ? 1 : 0) > 1">
        <v-tabs
          v-if="is_init"
          :model-value="tab"
          @update:model-value="changeTab"
          class="fullwidth-tabs mx-auto"
          slider-size="3"
          color="primary"
          icons-and-text
          show-arrows
          fixed-tabs
        >
          <v-tab
            v-for="i in pinnedMedia"
            :key="'media_type_tab'+i.mediaType.id"
            :value="`media_${i.mediaType.id}`"
          >
            <v-icon start>mdi-{{ i.mediaType.icon }}</v-icon>
            {{ getMediaTypeName(i.mediaType, t) }}
            <span
              class="tag-tab-count"
              :title="String(mediaCountsByType[i.mediaType.id] ?? 0)"
            >{{ (mediaCountsByType[i.mediaType.id] ?? 0).toLocaleString() }}</span>
          </v-tab>
          <v-tab v-for="i in pinnedParentMeta" :key="'meta_tab'+i.id" :value="`tag_${i.id}`">
            <v-icon start>mdi-{{ i.icon }}</v-icon>
            {{ i.name }}
          </v-tab>
          <v-tab v-if="showGalleriesTab" :value="GALLERIES_TAB">
            <v-icon start>mdi-image-album</v-icon>
            {{ t('galleries.tab') }}
            <span class="tag-tab-count" :title="String(galleryCount)">{{ galleryCount.toLocaleString() }}</span>
          </v-tab>
          <v-tab v-if="showPhotosTab" :value="PHOTOS_TAB">
            <v-icon start>mdi-image-multiple</v-icon>
            {{ t('tags.photos_tab') }}
            <span class="tag-tab-count" :title="String(photoCount)">{{ photoCount.toLocaleString() }}</span>
          </v-tab>
        </v-tabs>
      </div>

      <v-container
        v-if="is_init && activeMediaTypeId != null && tag.id"
        class="tag-quick-filters-container py-0"
      >
        <TagPageQuickFilters
          :tag-id="Number(tag.id)"
          :media-type-id="activeMediaTypeId"
          :page-tag-id="Number(tag.id)"
        />
      </v-container>

      <v-window v-if="is_init" v-model="tab" class="fullwidth-tabs transparent-tabs-only">
        <template v-for="i in pinnedMedia" :key="'media_type_tab_item'+i.mediaType.id">
          <v-window-item :value="`media_${i.mediaType.id}`">
            <LayoutItems
              v-if="tab === `media_${i.mediaType.id}`"
              :key="'media_type_' + upd + '_' + i.mediaType.id"
              :items_type="'media'"
              :mediaTypeId="i.mediaType.id"
              :metaId="ENV.meta_id ?? undefined"
              :tagId="ENV.tag_id ?? undefined"
              :tabId="ENV.tab_id ?? undefined"
            ></LayoutItems>
          </v-window-item>
        </template>

        <template v-for="i in pinnedParentMeta" :key="'meta_tab_item'+i.id">
          <v-window-item :value="`tag_${i.id}`">
            <LayoutItems
              v-if="tab === `tag_${i.id}`"
              :key="'meta_' + upd + '_' + i.id"
              :items_type="'tag'"
              :mediaTypeId="ENV.media_type_id ?? undefined"
              :metaId="i.id"
              :tagId="ENV.tag_id ?? undefined"
              :tabId="ENV.tab_id ?? undefined"
            ></LayoutItems>
          </v-window-item>
        </template>

        <v-window-item v-if="showGalleriesTab" :value="GALLERIES_TAB">
          <TagGalleries
            v-if="tab === GALLERIES_TAB && tag.id"
            :tag-id="Number(tag.id)"
            @count="galleryCount = $event"
          />
        </v-window-item>

        <v-window-item v-if="showPhotosTab" :value="PHOTOS_TAB">
          <TagPhotos
            :tag-name="tag.name || ''"
            v-if="tab === PHOTOS_TAB && tag.id"
            :tag-id="Number(tag.id)"
            :meta-id="Number(meta.id)"
            :card-aspect-ratio="meta?.imageAspectRatio"
            @count="onPhotoCountChanged"
            @cover-changed="onCoverChanged"
          />
        </v-window-item>
      </v-window>
    </div>

    <v-container v-else>
      <v-alert type="warning" rounded="xl" variant="tonal">
        {{ t('items.no_media_or_meta_with_tag') }}
      </v-alert>
    </v-container>

    </template>
  </div>
</template>

<script setup lang="ts">
import {ref, computed, onMounted, onBeforeUnmount, watch} from 'vue'
import {useI18n} from 'vue-i18n'
import {useRoute, useRouter} from 'vue-router'
import {useDisplay} from 'vuetify'
import {useAppStore} from '@/stores/app'
import {useItemsStore} from '@/stores/items'
import {usePlayerStore} from '@/stores/player'
import {useDialogsStore} from '@/stores/dialogs'
import {useSessionFocusStore} from '@/stores/sessionFocus'
import {useSessionFocusActions} from '@/composable/useSessionFocusActions'
import {typedApi} from '@/services/typedApi'
import {loadTagClipsForPlayback} from '@/services/tagClipsPlayback'
import {runMarkClipsExport} from '@/services/exportMarkClipsUi'
import {resolveTagPhotoUrl, resolveTagThumbDisplayUrl} from '@/utils/thumbSource'
import {checkFileExists} from '@/services/fileService'
import {refreshTagThumbDisplay} from '@/utils/tagThumbRefresh'
import ItemPinnedMeta from '@/components/items/ItemPinnedMeta.vue'
import TagPageGallery, {type TagPageGalleryImage} from '@/components/tags/TagPageGallery.vue'
import TagPhotos from '@/components/tags/TagPhotos.vue'
import TagGalleries from '@/components/galleries/TagGalleries.vue'
import TagSimilarMoments from '@/components/tags/TagSimilarMoments.vue'
import {markerMomentsEnabled} from '@/services/markerMomentPreferences'
import TagPageQuickFilters from '@/components/tags/TagPageQuickFilters.vue'
import TagPageHierarchy from '@/components/tags/TagPageHierarchy.vue'
import {registerPageTagLayoutRemount, registerPageTagRefresh} from '@/composable/pageTagLayoutRemount'
import {onMetaCatalogChanged} from '@/composable/metaCatalog'
import path from 'path-browserify';
import LayoutItems from "@/layouts/LayoutItems.vue";
import {getMediaTypeName} from '@/utils/mediaTypeI18n'
import {sortByMenuMediaTypeOrder} from '@/utils/mediaType'
import {getUrlParam} from '@/services/routeService'
import {setNotification} from '@/services/notificationService'
import {copyToClipboard} from '@/utils/copyToClipboard'
import {
  getTagPageHeaderAspectRatio,
  resolveAutoTagPageDesign,
  type TagPageDesign,
} from '@/utils/tagPageDesign'
import { DEFAULT_TAG_COLOR, isDefaultTagColor } from '@/utils/colorFromImage'
import { hexToRgba } from '@/services/formatUtils'
import {getMainScrollEl} from '@/utils/mainScroll'
import {
  TAG_HEADER_PARALLAX_OVERSCAN,
  TAG_HEADER_PARALLAX_RATE,
  tagHeaderParallaxOffset,
} from '@/utils/tagHeaderParallax'
import type { Meta, Tag, AssignedMeta } from '@/types/stores'
import type { MediaType } from '@/types/media'
import type { MetaInMediaTypeAssignment } from '@/types/metaAssignment'
import type { TagInTagEntry, ValueInTagEntry } from '@shared/api/responses'
import {favoritesFirst, withoutCoverPhoto, type TagPhoto} from '@shared/tagPhotos'

type PinnedMediaTab = MetaInMediaTypeAssignment & { mediaType: MediaType }

type TagGalleryImageType = 'main'

const TAG_HEADER_FALLBACK_COLOR_OPACITY = 20

const TAG_GALLERY_IMAGE_TYPES: TagGalleryImageType[] = ['main']

interface TagImages {
  main: string | null
  header: string | null
  avatar: string | null
}
const route = useRoute()
const router = useRouter()
const {lg, md, sm, xs} = useDisplay()
const appStore = useAppStore()
const itemsStore = useItemsStore()
const playerStore = usePlayerStore()
const dialogsStore = useDialogsStore()
const sessionFocusStore = useSessionFocusStore()
const {toggleInTray} = useSessionFocusActions()
const {t} = useI18n()

// Refs
const upd = ref(0)
const upd_tag = ref<string | number>(0)
const PHOTOS_TAB = 'photos'
const tab = ref<string | null>(null)
const photoCount = ref(0)
/** The tag's photos, shown in the header carousel after the main image. */
const headerPhotos = ref<TagPhoto[]>([])
/** Photo the main image was made from: the carousel already shows it as the main image. */
const mainImagePhotoId = ref<number | null>(null)
const GALLERIES_TAB = 'galleries'
const galleryCount = ref(0)
const is_init = ref(false)
const meta = ref<Meta>({ id: 0 })
const tag = ref<Tag>({ id: 0, tags: [], values: [] })
const images = ref<TagImages>({
  main: null,
  header: null,
  avatar: null,
})
const panel = ref<number[]>([])
const pinnedParentMeta = ref<Meta[]>([])
const pinnedMeta = ref<AssignedMeta[]>([])
const pinnedMedia = ref<PinnedMediaTab[]>([])
const completionStatus = ref(0)
const loadError = ref<string | null>(null)
const headerFileExists = ref(false)
const avatarFileExists = ref(false)
const mainFileExists = ref(false)
const galleryFileExists = ref<Record<TagGalleryImageType, boolean>>({
  main: false,
})
const clipCount = ref(0)
const playingClips = ref(false)
const exportingClips = ref(false)
const clipsDisabledReason = computed(() => {
  if (exportingClips.value) return t('tags.clips_disabled_exporting')
  if (playingClips.value) return t('tags.clips_disabled_playing')
  if (clipCount.value === 0) return t('tags.play_clips_empty_text')
  return ''
})

function prefersReducedMotion(): boolean {
  return typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches
}

function getErrorText(error: unknown): string {
  return error instanceof Error ? error.message : String(error)
}

function notifyLoadError(error: unknown): void {
  const text = getErrorText(error)
  setNotification({
    type: 'error',
    title: t('common.error'),
    text: text || t('common.unknown'),
  })
}

// Computed
const ENV = computed(() => itemsStore.environment)
const tagPageDesign = computed((): TagPageDesign =>
  resolveAutoTagPageDesign({
    hasHeader: headerFileExists.value,
    hasMain: mainFileExists.value,
    hasAlt: photoCount.value > 0,
  }),
)
const activeMediaTypeId = computed((): number | null => {
  if (!tab.value || !tab.value.startsWith('media_')) return null
  const id = Number(tab.value.replace('media_', ''))
  return Number.isFinite(id) ? id : null
})
const headerAspectRatio = computed(() => getTagPageHeaderAspectRatio(tagPageDesign.value))
const avatarSize = computed(() => {
  if (tagPageDesign.value === 'minimal') {
    return 48
  }
  return lg.value ? 104 : md.value ? 80 : sm.value ? 60 : xs.value ? 48 : 128
})
const is_header_exists = computed(() => headerFileExists.value)
const avatarDisplaySrc = computed(() => {
  if (!avatarFileExists.value || !images.value.avatar) {
    return null
  }
  return images.value.avatar
})
const headerBackgroundSrc = computed(() => {
  if (headerFileExists.value && images.value.header) {
    return images.value.header
  }
  if (mainFileExists.value && images.value.main) {
    return images.value.main
  }
  return null
})
const headerFallbackColor = computed(() => {
  if (headerBackgroundSrc.value) return null

  if (meta.value?.color && tag.value.color && !isDefaultTagColor(tag.value.color)) {
    return tag.value.color
  }

  return DEFAULT_TAG_COLOR
})
const headerUsesColorBg = computed(() => Boolean(headerFallbackColor.value))
const headerBgClip = ref<HTMLElement | null>(null)
const nativeHeaderParallax = typeof CSS !== 'undefined'
  && CSS.supports('animation-timeline', '--tag-header')
  && CSS.supports('view-timeline-name', '--tag-header')
  && CSS.supports('animation-range', 'exit-crossing 0% exit-crossing 100%')
const headerParallaxActive = computed(() => Boolean(headerBackgroundSrc.value) && !prefersReducedMotion())
const headerParallaxStyle = computed(() => {
  if (!headerParallaxActive.value) return undefined

  return {
    inset: `-${TAG_HEADER_PARALLAX_OVERSCAN * 100}% ${is_header_exists.value ? '0' : '-12%'}`,
    '--tag-header-image-height': `${100 / (1 + 2 * TAG_HEADER_PARALLAX_OVERSCAN)}%`,
    '--tag-header-parallax-end': `${Math.min(TAG_HEADER_PARALLAX_RATE, TAG_HEADER_PARALLAX_OVERSCAN) / (1 + 2 * TAG_HEADER_PARALLAX_OVERSCAN) * 100}%`,
    transform: 'translate3d(0, var(--tag-header-parallax-offset, 0px), 0)',
  }
})
const headerBackgroundStyle = computed(() => {
  if (!headerFallbackColor.value) return undefined

  return {
    backgroundColor: hexToRgba(headerFallbackColor.value, TAG_HEADER_FALLBACK_COLOR_OPACITY),
  }
})
const galleryImages = computed((): TagPageGalleryImage[] => {
  const covers = TAG_GALLERY_IMAGE_TYPES.flatMap((type) => {
    if (!galleryFileExists.value[type] || !images.value[type]) {
      return []
    }

    return [{
      type,
      src: images.value[type]!,
    }]
  })
  const coverPhotoId = covers.some((cover) => cover.type === 'main') ? mainImagePhotoId.value : null
  const photos = favoritesFirst(withoutCoverPhoto(headerPhotos.value, coverPhotoId))
    .map((photo) => ({
      type: `photo-${photo.id}`,
      src: resolveTagPhotoUrl(appStore.dbPath, photo.id),
    }))
  return [...covers, ...photos]
})
const hasGalleryImages = computed(() => galleryImages.value.length > 0)
/** Performer-style categories always get the Photos tab; other tags only once they have photos. */
const showPhotosTab = computed(() =>
  is_init.value && Boolean(tag.value?.id) && (meta.value?.categoryKind === 'person' || photoCount.value > 0),
)
const showGalleriesTab = computed(() =>
  is_init.value && Boolean(tag.value?.id) && (meta.value?.categoryKind === 'person' || galleryCount.value > 0),
)
const showPlayClips = computed(() => String(meta.value?.type || '').toLowerCase() === 'array')
const hasClipActions = computed(() => showPlayClips.value && clipCount.value > 0)
const showMarkerDiscovery = computed(() => is_init.value && Boolean(tag.value?.id) && markerMomentsEnabled.value)
const resolveInitialTab = () => {
  const urlMediaTypeId = getUrlParam(route, 'mediaTypeId')

  if (urlMediaTypeId) {
    const mediaEntry = pinnedMedia.value.find(
      entry => Number(entry.mediaType?.id) === urlMediaTypeId,
    )
    if (mediaEntry) {
      itemsStore.type = 'media'
      itemsStore.environment.media_type_id = mediaEntry.mediaType.id
      return `media_${mediaEntry.mediaType.id}`
    }
  }

  if (pinnedMedia.value.length > 0) {
    const mediaEntry = pinnedMedia.value[0]
    itemsStore.type = 'media'
    itemsStore.environment.media_type_id = mediaEntry.mediaType.id
    return `media_${mediaEntry.mediaType.id}`
  }

  if (pinnedParentMeta.value.length > 0) {
    const childMeta = pinnedParentMeta.value[0]
    itemsStore.type = 'tag'
    itemsStore.environment.meta_id = childMeta.id
    return `tag_${childMeta.id}`
  }

  if (showGalleriesTab.value) return GALLERIES_TAB
  if (showPhotosTab.value) return PHOTOS_TAB

  return null
}

// Methods
const init = async () => {
  loadError.value = null

  try {
    await getMeta()
    await getTag()
    await Promise.all([
      getImages(),
      getPinnedMedia(),
      getMediaCounts(),
      getPinnedParentMeta(),
      getCompletionStatus(),
      refreshClipCount(),
      loadPhotoCount(),
      loadGalleryCount(),
    ])
    is_init.value = true
    tab.value = resolveInitialTab()

    await itemsStore.countViewNumber(tag.value, 'tag')
  } catch (error) {
    loadError.value = getErrorText(error) || t('items.tag_load_failed')
  }
}

const refreshClipCount = async () => {
  clipCount.value = 0
  if (String(meta.value?.type || '').toLowerCase() !== 'array' || !tag.value?.id) return

  try {
    const res = await typedApi.getMarkClips({
      tagId: Number(tag.value.id),
      countOnly: true,
    })
    clipCount.value = Number(res.data?.count ?? 0)
  } catch (error) {
    console.warn('Failed to load clip count:', error)
  }
}

const playClips = async (sort: 'time' | 'shuffle' = 'time') => {
  if (!tag.value?.id || playingClips.value || exportingClips.value) return

  playingClips.value = true
  const tagId = Number(tag.value.id)
  try {
    const loaded = await loadTagClipsForPlayback(async (body) => {
      const res = await typedApi.getMarkClips(body)
      return {
        items: res.data?.items || [],
        count: Number(res.data?.count ?? 0),
      }
    }, tagId, sort)

    clipCount.value = loaded.count

    if (loaded.empty || !loaded.first) {
      setNotification({
        type: 'warning',
        title: t('tags.play_clips_empty_title'),
        text: t('tags.play_clips_empty_text'),
      })
      return
    }

    await itemsStore.playVideo({
      video: loaded.first,
      videos: loaded.playlist.length ? loaded.playlist : [loaded.first],
      time: loaded.first.segmentStart,
      trustPath: true,
    })

    if (loaded.playlist.length > 1) {
      playerStore.setPlaylistItems(loaded.playlist)
    }
  } catch (error) {
    notifyLoadError(error)
  } finally {
    playingClips.value = false
  }
}

const exportClips = async (
  sort: 'time' | 'shuffle' = 'time',
  mode: 'concat' | 'folder' = 'concat',
) => {
  if (!tag.value?.id || exportingClips.value || playingClips.value || clipCount.value <= 0) return
  exportingClips.value = true
  try {
    await runMarkClipsExport({
      scope: {tagId: Number(tag.value.id)},
      sort,
      mode,
      countHint: clipCount.value,
      t: (key, params) => (params == null ? t(key) : t(key, params)),
    })
  } finally {
    exportingClips.value = false
  }
}

const getMeta = async () => {
  try {
    const res = await typedApi.getMetaById(Number(ENV.value.meta_id))
    meta.value = res.data
  } catch (error) {
    notifyLoadError(error)
    throw error
  }
}

const getTag = async () => {
  const tagId = ENV.value.tag_id
  if (tagId == null) {
    const error = new Error(t('items.tag_not_found'))
    notifyLoadError(error)
    throw error
  }

  const query = {
    metaId: meta.value.id,
    filters: [],
    sortBy: 'name',
    sortDir: 'asc',
    ids: [tagId],
  }

  try {
    const res = await typedApi.postTagItems(query)
    tag.value = res.data.items[0] || { id: 0, tags: [], values: [] }
    if (!tag.value.id) {
      throw new Error(t('items.tag_not_found'))
    }
  } catch (error) {
    notifyLoadError(error)
    throw error
  }
}

const resolveTagImage = (type: keyof TagImages, cacheBust: boolean | number = false): string =>
  resolveTagThumbDisplayUrl({
    dbPath: appStore.dbPath,
    metaId: meta.value.id,
    tagId: tag.value.id,
    type,
    cacheBust,
  })

const getImages = async ({cacheBust = false}: {cacheBust?: boolean | number} = {}) => {
  if (!appStore.dbPath || !meta.value.id || !tag.value.id) return

  for (const type of ['main', 'header', 'avatar'] as const) {
    images.value[type] = resolveTagImage(type, cacheBust)
  }

  const metaDir = path.join(appStore.dbPath, 'meta', String(meta.value.id))
  const tagId = tag.value.id

  headerFileExists.value = await checkFileExists(path.join(metaDir, `${tagId}_header.jpg`))
  avatarFileExists.value = await checkFileExists(path.join(metaDir, `${tagId}_avatar.jpg`))
  mainFileExists.value = await checkFileExists(path.join(metaDir, `${tagId}_main.jpg`))

  for (const type of TAG_GALLERY_IMAGE_TYPES) {
    galleryFileExists.value[type] = await checkFileExists(path.join(metaDir, `${tagId}_${type}.jpg`))
  }
  await loadMainImagePhotoId()

  upd.value = Date.now()
}

const loadMainImagePhotoId = async () => {
  if (!tag.value.id) return
  try {
    const res = await typedApi.listTagImageSlots(Number(tag.value.id))
    mainImagePhotoId.value = res.data.slots?.find((slot) => slot.slot === 'main')?.photoId ?? null
  } catch {
    mainImagePhotoId.value = null
  }
}

const loadGalleryCount = async () => {
  if (!tag.value.id) return
  try {
    const res = await typedApi.listGalleries({tagId: Number(tag.value.id), limit: 1})
    galleryCount.value = res.data.total
  } catch {
    galleryCount.value = 0
  }
}

const loadPhotoCount = async () => {
  if (!tag.value.id) return
  try {
    const res = await typedApi.listTagPhotos(Number(tag.value.id))
    headerPhotos.value = res.data.photos ?? []
    photoCount.value = headerPhotos.value.length
  } catch {
    headerPhotos.value = []
    photoCount.value = 0
  }
}

/** Photos were added or removed on the Photos tab: refresh the header carousel too. */
const onPhotoCountChanged = (count: number) => {
  if (count === photoCount.value) return
  photoCount.value = count
  void loadPhotoCount()
}

/** The main image, avatar or header was just made from a photo: show the new file. */
const onCoverChanged = async () => {
  if (!appStore.dbPath || !meta.value.id || !tag.value.id) return
  refreshTagThumbDisplay(itemsStore, appStore.dbPath, meta.value.id, tag.value.id)
  await getImages({cacheBust: true})
  setNotification({type: 'success', title: t('tags.photos_set_main_done')})
}

const getPinnedMedia = async () => {
  try {
    const res = await typedApi.getAssignedMetaForMeta(Number(ENV.value.meta_id))
    pinnedMedia.value = sortByMenuMediaTypeOrder(
      (res.data || []).filter((item): item is PinnedMediaTab => Boolean(item.mediaType)),
      appStore.mediaTypes,
    )
  } catch (error) {
    notifyLoadError(error)
  }
}

/** Media count of this tag per media type, shown on the tabs (absent type = 0). */
const mediaCountsByType = ref<Record<number, number>>({})

const getMediaCounts = async () => {
  const tagId = Number(ENV.value.tag_id ?? tag.value?.id ?? 0)
  if (!tagId) return
  try {
    const res = await typedApi.getMediaCountWithTag(tagId)
    mediaCountsByType.value = Object.fromEntries(
      Object.entries(res.data.byMediaType ?? {}).map(([id, count]) => [Number(id), Number(count)]),
    )
  } catch {
    mediaCountsByType.value = {}
  }
}

const getPinnedParentMeta = async () => {
  try {
    const res = await typedApi.getPinnedParentMeta(Number(ENV.value.meta_id))
    const childMetas = res.data || []
    const metas = []

    for (const cm of childMetas) {
      const found = appStore.meta.find(i => i.id === cm.metaId)
      if (found) {
        metas.push(found)
      }
    }
    pinnedParentMeta.value = metas
  } catch (error) {
    notifyLoadError(error)
  }
}

const getCompletionStatus = async () => {
  let tags: TagInTagEntry[] = []
  let values: ValueInTagEntry[] = []
  let pinned: AssignedMeta[] = []

  try {
    const tagsRes = await typedApi.getTagsInTag(tag.value.id)
    tags = tagsRes.data || []
  } catch (error) {
    notifyLoadError(error)
  }

  try {
    const valuesRes = await typedApi.getValuesInTag(tag.value.id)
    values = valuesRes.data || []
  } catch (error) {
    notifyLoadError(error)
  }

  try {
    const pinnedRes = await typedApi.getPinnedChildMeta(meta.value.id)
    pinned = pinnedRes.data || []
    pinnedMeta.value = pinned
  } catch (error) {
    notifyLoadError(error)
  }

  const vals: Record<string | number, unknown> = {}
  const setValByKey = (val: unknown, key: string | number) => {
    vals[key] = val
  }

  for (const i of pinned) setValByKey(null, i.pinnedMetaId as number)

  // parsing values and place their value into meta values
  for (const i of values) {
    let v = i.value
    const x = pinned.findIndex((j) => j.pinnedMetaId == i.metaId)
    if (x > -1) {
      const type = pinned[x].meta?.type
      if (type === "rating") {
        v = Number(v)
        if (isNaN(v as number)) v = 0
      } else if (type === "number") {
        // оставляем как есть
      }
    }
    setValByKey(v, i.metaId)
  }

  // parsing tags. creating array and place it into meta values
  const pi: Record<string | number, number[]> = {}
  for (const i of tags) {
    if (!pi[i.metaId]) pi[i.metaId] = [i.tagId]
    else pi[i.metaId].push(i.tagId)
  }
  for (const i in pi) setValByKey(pi[i], i)

  const completed: number[] = []
  for (const m of pinned) {
    const val = vals[m.pinnedMetaId as number]
    if (val === undefined || val === null) completed.push(0)
    else if (typeof val == "boolean") completed.push(1)
    else if (typeof val == "number")
      (val as number) > 0 ? completed.push(1) : completed.push(0)
    else (val as unknown[]).length > 0 ? completed.push(1) : completed.push(0)
  }
  let completedValue = 0
  for (const i of completed) {
    completedValue = completedValue + i
  }
  completionStatus.value = Math.ceil((completedValue / completed.length) * 100)
}

// const setVal = async (val, key) => {
//   try {
//     await axios({
//       method: "put",
//       url: apiUrl.value + "/api/tag/" + tag.value.id,
//       data: {
//         [key]: val,
//       },
//     })
//   } catch (e) {
//     console.log(e)
//   }
// }

const isSessionFocused = computed(() =>
  sessionFocusStore.hasTag(Number(tag.value.id)) && Number(tag.value.id) > 0,
)

function toggleSessionFocus() {
  toggleInTray({
    tagId: Number(tag.value.id),
    metaId: Number(meta.value.id),
    name: String(tag.value.name || ''),
    icon: meta.value.icon ? String(meta.value.icon) : null,
    color: tag.value.color ? String(tag.value.color) : null,
  })
}

const editMetaTag = async () => {
  // Open with current in-memory tag/meta first so the opening click cannot race
  // a late @click:outside / overlay dismiss after await.
  dialogsStore.tagEditing.meta = meta.value
  dialogsStore.tagEditing.tag = tag.value
  dialogsStore.tagEditing.show = true

  try {
    await getTag()
    if (dialogsStore.tagEditing.show) {
      dialogsStore.tagEditing.meta = meta.value
      dialogsStore.tagEditing.tag = tag.value
    }
  } catch (error) {
    console.error('Failed to refresh tag before editing:', error)
  }
}

const changeTab = async (tab_value: string | null) => {
  if (!tab_value) return
  itemsStore.clearSelection()
  // Photos are not an item list, so there is no filter context or page setting to save.
  if (tab_value === PHOTOS_TAB || tab_value === GALLERIES_TAB) {
    tab.value = tab_value
    return
  }
  const item_types = ['tag', 'media']
  for (const item_type of item_types) {
    if (tab_value.includes(item_type)) {
      itemsStore.type = item_type
    }
  }

  const id = Number(tab_value.match(/\d+/g)) || null
  const metaId = itemsStore.type === 'tag' ? id : null
  const mediaTypeId = itemsStore.type === 'media' ? id : null

  itemsStore.environment.media_type_id = mediaTypeId
  itemsStore.environment.meta_id = metaId

  try {
    const filter = await typedApi.postSavedFilterContext({
      name: null,
      tagId: ENV.value.tag_id,
      mediaTypeId: mediaTypeId,
      metaId: metaId,
    })

    await typedApi.savePageSetting({
      filterId: Number(filter.data[0]?.id),
      tagId: ENV.value.tag_id,
      mediaTypeId: mediaTypeId,
      metaId: metaId,
    })
  } catch (error) {
    notifyLoadError(error)
  }

  upd.value = Date.now()
  tab.value = tab_value
}

const openMetaPage = () => {
  router.push("/meta?metaId=" + String(meta.value.id))
}

/** Briefly turns the copy button into a check mark after the name was copied. */
const nameCopied = ref(false)
let nameCopiedTimer: ReturnType<typeof setTimeout> | null = null

const copyTagName = async () => {
  const name = tag.value?.name
  if (!name) return
  const copied = await copyToClipboard(name, {
    successText: t('common.copied'),
  })
  if (!copied) return
  nameCopied.value = true
  if (nameCopiedTimer) clearTimeout(nameCopiedTimer)
  nameCopiedTimer = setTimeout(() => {
    nameCopied.value = false
    nameCopiedTimer = null
  }, 1600)
}

const syncMetaInStore = (patch: Partial<Meta>) => {
  meta.value = {
    ...meta.value,
    ...patch,
  }

  const storeIndex = appStore.meta.findIndex((entry) => entry.id === meta.value.id)
  if (storeIndex > -1) {
    appStore.meta[storeIndex] = {
      ...appStore.meta[storeIndex],
      ...patch,
    }
  }
}

const handleGetTag = async () => {
  await getTag()
  await getImages()
  setTimeout(() => {
    upd_tag.value = Date.now() + '_tag'
  }, 1000)
}

const handleUpdateLayoutItems = () => {
  upd.value = Date.now()
}

let unregisterLayoutRemount: (() => void) | null = null
let unregisterPageTagRefresh: (() => void) | null = null
let unsubscribeMetaCatalog: (() => void) | null = null
let headerScrollEl: HTMLElement | null = null
let headerParallaxFrame = 0

function updateHeaderParallax(): void {
  headerParallaxFrame = 0
  if (!headerParallaxActive.value) {
    headerBgClip.value?.style.removeProperty('--tag-header-parallax-offset')
    return
  }

  const clip = headerBgClip.value
  const scroller = headerScrollEl
  if (!clip || !scroller) return

  const scrollRect = scroller.getBoundingClientRect()
  const clipRect = clip.getBoundingClientRect()
  const headerTop = clipRect.top - scrollRect.top + scroller.scrollTop
  const traveled = scroller.scrollTop - headerTop
  const next = tagHeaderParallaxOffset(traveled, clip.offsetHeight)
  // Apply in this animation frame, without waiting for a Vue render on scroll.
  clip.style.setProperty('--tag-header-parallax-offset', `${next}px`)
}

function scheduleHeaderParallax(): void {
  if (nativeHeaderParallax) return
  if (headerParallaxFrame) return
  headerParallaxFrame = requestAnimationFrame(updateHeaderParallax)
}

function bindHeaderParallaxScroll(): void {
  if (nativeHeaderParallax) return
  const next = getMainScrollEl()
  if (!(next instanceof HTMLElement) || next === headerScrollEl) return
  headerScrollEl?.removeEventListener('scroll', scheduleHeaderParallax)
  headerScrollEl = next
  headerScrollEl.addEventListener('scroll', scheduleHeaderParallax, {passive: true})
}

const handleGetMeta = async () => {
  if (!is_init.value || !meta.value.id) return

  try {
    await getMeta()
    syncMetaInStore(meta.value)
    await getPinnedMedia()
    await getMediaCounts()
    await getPinnedParentMeta()
    await getCompletionStatus()
    upd.value = Date.now()
  } catch (error) {
    notifyLoadError(error)
  }
}

const applyRouteContext = () => {
  itemsStore.environment.media_type_id = getUrlParam(route, "mediaTypeId")
  itemsStore.environment.meta_id = getUrlParam(route, "metaId")
  itemsStore.environment.tag_id = getUrlParam(route, "tagId")
  itemsStore.environment.tab_id = getUrlParam(route, "tabId")
}

const reloadTagPage = async () => {
  is_init.value = false
  applyRouteContext()
  await init()
  scheduleHeaderParallax()
}

// Lifecycle
onMounted(async () => {
  applyRouteContext()
  await init()

  unregisterLayoutRemount = registerPageTagLayoutRemount(handleUpdateLayoutItems)
  unregisterPageTagRefresh = registerPageTagRefresh(handleGetTag)
  unsubscribeMetaCatalog = onMetaCatalogChanged(() => {
    void handleGetMeta()
  })

  panel.value = [0]
  bindHeaderParallaxScroll()
  scheduleHeaderParallax()
  window.addEventListener('resize', scheduleHeaderParallax, {passive: true})
})

onBeforeUnmount(() => {
  if (nameCopiedTimer) clearTimeout(nameCopiedTimer)
  unregisterLayoutRemount?.()
  unregisterLayoutRemount = null
  unregisterPageTagRefresh?.()
  unregisterPageTagRefresh = null
  unsubscribeMetaCatalog?.()
  unsubscribeMetaCatalog = null
  headerScrollEl?.removeEventListener('scroll', scheduleHeaderParallax)
  headerScrollEl = null
  window.removeEventListener('resize', scheduleHeaderParallax)
  if (headerParallaxFrame) cancelAnimationFrame(headerParallaxFrame)
})

watch(headerBgClip, (clip) => {
  if (!clip) {
    return
  }
  bindHeaderParallaxScroll()
  scheduleHeaderParallax()
})

watch(headerParallaxActive, (active) => {
  if (!active) {
    headerBgClip.value?.style.removeProperty('--tag-header-parallax-offset')
    return
  }
  bindHeaderParallaxScroll()
  scheduleHeaderParallax()
})

watch(
  () => appStore.dbPath,
  (dbPath) => {
    if (!dbPath || !tag.value.id) return
    void getImages()
  },
)

watch(
  () => itemsStore.thumbRefreshKeys[Number(tag.value.id)],
  (version, prev) => {
    if (version == null || version === prev || !tag.value.id) return
    void getImages({cacheBust: true})
  },
)

watch(
  () => [
    route.query.tagId,
    route.query.metaId,
    route.query.mediaTypeId,
    route.query.tabId,
  ],
  async (newParams, oldParams) => {
    if (!oldParams || route.path !== '/tag') return

    const hasChanged = newParams.some((value, index) => value !== oldParams[index])
    if (!hasChanged) return

    await reloadTagPage()
  },
)
</script>
