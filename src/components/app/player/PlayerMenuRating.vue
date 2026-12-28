<template>
  <div
    class="player-menu-rating"
    :class="{'player-menu-rating--disabled': disabled}"
    data-ignore-player-hotkeys
    @click.stop
    @dblclick.stop
  >
    <div
      class="player-menu-rating__stars"
      role="slider"
      :tabindex="disabled ? -1 : 0"
      :aria-label="t('meta.default_names.rating')"
      :aria-valuenow="rating"
      aria-valuemin="0"
      aria-valuemax="5"
      :aria-valuetext="`${rating} / 5`"
      :aria-disabled="disabled"
      @keydown="onKeyDown"
      @mouseleave="hoverRating = null"
    >
      <span
        v-for="star in 5"
        :key="star"
        aria-hidden="true"
        class="player-menu-rating__star"
        :class="{'player-menu-rating__star--filled': displayedRating > star - 1}"
        @mousemove="onStarMove($event, star)"
        @click="onStarClick($event, star)"
      >
        <v-icon
          size="22"
          :icon="displayedRating >= star ? 'mdi-star' : displayedRating >= star - 0.5 ? 'mdi-star-half-full' : 'mdi-star-outline'"
        />
      </span>
    </div>

    <button
      type="button"
      class="player-menu-rating__favorite"
      :class="{'player-menu-rating__favorite--on': favorite}"
      :aria-label="t('meta.default_names.favorite')"
      :title="t('meta.default_names.favorite')"
      :aria-pressed="favorite"
      :aria-disabled="disabled"
      @click="!disabled && emit('toggleFavorite')"
      @keydown.space.stop
      @keydown.enter.stop
    >
      <v-icon size="22" :icon="favorite ? 'mdi-heart' : 'mdi-heart-outline'" aria-hidden="true"/>
    </button>
  </div>
</template>

<script setup lang="ts">
import {computed, ref} from 'vue'
import {useI18n} from 'vue-i18n'

const props = defineProps<{
  rating: number
  favorite: boolean
  disabled?: boolean
}>()

const emit = defineEmits<{
  rating: [value: number]
  toggleFavorite: []
}>()

const {t} = useI18n()
const hoverRating = ref<number | null>(null)
const displayedRating = computed(() => hoverRating.value ?? props.rating)

function starValue(event: MouseEvent, star: number): number {
  const rect = (event.currentTarget as HTMLElement).getBoundingClientRect()
  return event.clientX - rect.left < rect.width / 2 ? star - 0.5 : star
}

function onStarMove(event: MouseEvent, star: number) {
  if (!props.disabled) hoverRating.value = starValue(event, star)
}

function onStarClick(event: MouseEvent, star: number) {
  if (props.disabled) return
  const target = event.currentTarget as HTMLElement
  target.parentElement?.focus({preventScroll: true})
  const next = starValue(event, star)
  emit('rating', props.rating === next ? 0 : next)
  hoverRating.value = null
}

function onKeyDown(event: KeyboardEvent) {
  let next: number
  switch (event.key) {
    case 'ArrowRight': case 'ArrowUp': next = props.rating + 0.5; break
    case 'ArrowLeft': case 'ArrowDown': next = props.rating - 0.5; break
    case 'Home': case 'Delete': case 'Backspace': next = 0; break
    case 'End': next = 5; break
    default: return
  }
  event.preventDefault()
  event.stopPropagation()
  if (!props.disabled) emit('rating', Math.min(5, Math.max(0, next)))
}
</script>

<style scoped>
.player-menu-rating {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
  min-height: 40px;
  padding: 0 8px 0 12px;
  color: rgba(255, 255, 255, 0.7);
}
.player-menu-rating__stars {
  display: inline-flex;
  align-items: center;
  gap: 2px;
  border-radius: 6px;
}
.player-menu-rating__star,
.player-menu-rating__favorite {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 28px;
  height: 32px;
  padding: 0;
  border: 0;
  border-radius: 8px;
  background: transparent;
  color: inherit;
  cursor: pointer;
}
.player-menu-rating__favorite {
  width: 32px;
}
.player-menu-rating__favorite:hover {
  background: rgba(255, 255, 255, 0.09);
}
.player-menu-rating__star--filled,
.player-menu-rating__star--filled .v-icon {
  color: #fbc02d;
}
.player-menu-rating__favorite--on,
.player-menu-rating__favorite--on .v-icon {
  color: #e91e63;
}
.player-menu-rating__stars:focus-visible,
.player-menu-rating__favorite:focus-visible {
  outline: 2px solid rgba(255, 255, 255, 0.6);
  outline-offset: 1px;
}
.player-menu-rating--disabled .player-menu-rating__star,
.player-menu-rating--disabled .player-menu-rating__favorite {
  cursor: default;
}
</style>
