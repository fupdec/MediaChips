<template>
  <div v-if="value && compact" class="text-caption openverse-credit text-medium-emphasis">
    <span :title="value.creator">{{ value.creator }}</span>
    · <a :href="value.sourceUrl" target="_blank" rel="noopener noreferrer">{{ t('openverse.source') }}</a>
    · <a :href="value.licenseUrl" target="_blank" rel="noopener noreferrer">{{ value.license }}</a>
  </div>

  <div v-else-if="value && inline" class="text-caption pa-2">
    <PhotoAttributionLines :value="value" />
  </div>

  <v-menu
    v-else-if="value"
    open-on-hover
    open-on-click
    :close-on-content-click="false"
    location="top end"
    :open-delay="150"
    :close-delay="250"
  >
    <template #activator="{props: menuProps}">
      <v-btn
        v-bind="menuProps"
        icon
        size="x-small"
        density="comfortable"
        variant="flat"
        class="photo-credit__button"
        :aria-label="t('openverse.credit')"
        @click.stop
        @dragstart.prevent
      >
        <v-icon size="16">mdi-copyright</v-icon>
      </v-btn>
    </template>
    <v-card rounded="lg" max-width="320" class="photo-credit__card text-caption pa-3">
      <PhotoAttributionLines :value="value" />
    </v-card>
  </v-menu>
</template>

<script setup lang="ts">
import {defineComponent, h} from 'vue'
import {useI18n} from 'vue-i18n'
import type {PhotoAttribution} from '@shared/tagPhotos'

/**
 * Credit of a photo imported from Openverse. By default a small © button over the picture keeps
 * it one hover or tap away (touch screens have no hover, so a tap opens it too); the links and the
 * "modified" note stay in the popup, as CC licences ask for the source, the licence and a note of
 * the changes. `compact` is a plain line for search results, `inline` the full credit as text.
 */
defineProps<{
  value?: PhotoAttribution | null
  /** One line without the "modified" note, for search results that are not imported yet. */
  compact?: boolean
  /** The full credit as text instead of the © button. */
  inline?: boolean
}>()
const {t} = useI18n()

const link = (href: string, text: string) =>
  h('a', {href, target: '_blank', rel: 'noopener noreferrer'}, text)

/** Creator, source and licence, then the note that the picture was cropped or resized. */
const PhotoAttributionLines = defineComponent({
  props: {value: {type: Object as () => PhotoAttribution, required: true}},
  setup(props) {
    return () => [
      h('div', {class: 'photo-credit__line'}, [
        props.value.creatorUrl ? link(props.value.creatorUrl, props.value.creator) : h('span', props.value.creator),
        ' · ',
        link(props.value.sourceUrl, t('openverse.source')),
        ' · ',
        link(props.value.licenseUrl, props.value.license),
      ]),
      h('div', {class: 'photo-credit__modified text-medium-emphasis'}, t('openverse.modified')),
    ]
  },
})
</script>

<style scoped>
.openverse-credit {
  margin-top: 4px;
  overflow-wrap: anywhere;
  line-height: 1.5;
}

.openverse-credit a,
:deep(.photo-credit__line a) {
  color: inherit;
  text-underline-offset: 2px;
}

:deep(.photo-credit__line) {
  overflow-wrap: anywhere;
  line-height: 1.5;
}

:deep(.photo-credit__modified) {
  margin-top: 4px;
}

.photo-credit__button {
  opacity: 0.85;
  box-shadow: 0 1px 4px rgb(0 0 0 / 28%);
}

.photo-credit__button:hover,
.photo-credit__button:focus-visible {
  opacity: 1;
}
</style>
