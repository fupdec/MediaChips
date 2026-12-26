<template>
  <div
    ref="rootEl"
    class="neighbor-preview"
    :class="[
      `neighbor-preview--${variant}`,
      {'neighbor-preview--clickable': clickable},
    ]"
    role="group"
    @click.stop="onClick"
  >
    <div v-if="hasThumb" class="neighbor-preview__media">
      <img
        :src="thumb!"
        :alt="title"
        class="neighbor-preview__thumb"
        loading="lazy"
        decoding="async"
        @error="thumbFailed = true"
      >

      <div class="neighbor-preview__shade"/>

      <div class="neighbor-preview__badge">
        <v-icon
          v-if="variant === 'up-next'"
          size="14"
          start
        >
          mdi-skip-next
        </v-icon>
        {{ label }}
        <span
          v-if="variant === 'up-next' && countdown != null"
          class="neighbor-preview__countdown"
        >
          {{ countdown }}
        </span>
      </div>

      <div
        v-if="durationLabel"
        class="neighbor-preview__duration"
      >
        {{ durationLabel }}
      </div>
    </div>

    <div class="neighbor-preview__meta">
      <div v-if="!hasThumb" class="neighbor-preview__head">
        <div class="neighbor-preview__badge neighbor-preview__badge--inline">
          <v-icon
            v-if="variant === 'up-next'"
            size="14"
            start
          >
            mdi-skip-next
          </v-icon>
          {{ label }}
          <span
            v-if="variant === 'up-next' && countdown != null"
            class="neighbor-preview__countdown"
          >
            {{ countdown }}
          </span>
        </div>
        <div
          v-if="durationLabel"
          class="neighbor-preview__duration neighbor-preview__duration--inline"
        >
          {{ durationLabel }}
        </div>
      </div>
      <div
        class="neighbor-preview__title"
        :title="title"
      >
        <span v-if="numberedTitle" class="numbered-title" :aria-label="title">
          <span>{{ numberedTitle.prefix }}</span>
          <span>{{ numberedTitle.number }}</span>
          <span>{{ numberedTitle.suffix }}</span>
        </span>
        <template v-else>{{ title }}</template>
      </div>
      <div
        v-if="variant === 'up-next'"
        class="neighbor-preview__hint"
      >
        {{ hint }}
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import {computed, nextTick, onMounted, ref, watch} from 'vue'
import {useI18n} from 'vue-i18n'
import {getReadableDuration} from '@/services/formatUtils'
import {getSegmentEnd, getSegmentStart} from '@/utils/mediaItem'
import type {MediaItem} from '@/types/stores'
import {applyPlayerEdgeShift} from '@/utils/playerEdgeClamp'
import {splitNumberedTitle} from '@/utils/numberedTitle'

const props = withDefaults(defineProps<{
  item: MediaItem
  thumb?: string | null
  label: string
  variant?: 'hover' | 'up-next'
  remainingSeconds?: number | null
  clickable?: boolean
}>(), {
  thumb: null,
  variant: 'hover',
  remainingSeconds: null,
  clickable: false,
})

const emit = defineEmits<{
  select: []
}>()

const {t} = useI18n()

const thumbFailed = ref(false)
watch(() => props.thumb, () => { thumbFailed.value = false })
const hasThumb = computed(() => !!props.thumb && !thumbFailed.value)

const title = computed(() => props.item.name || props.item.basename || '')
const numberedTitle = computed(() => splitNumberedTitle(title.value))

const durationLabel = computed(() => {
  const start = getSegmentStart(props.item)
  const end = getSegmentEnd(props.item)
  if (start != null && end != null) {
    return getReadableDuration(Math.max(0, end - start))
  }
  if (props.item.duration) return getReadableDuration(Number(props.item.duration))
  return ''
})

const countdown = computed(() => {
  if (props.remainingSeconds == null) return null
  return `${Math.max(1, Math.ceil(props.remainingSeconds))}s`
})

const hint = computed(() => t('player.controls.up_next_hint'))

const rootEl = ref<HTMLElement | null>(null)

onMounted(() => {
  if (props.variant !== 'hover') return
  void nextTick(() => applyPlayerEdgeShift(rootEl.value))
})

const onClick = () => {
  if (!props.clickable) return
  emit('select')
}
</script>
