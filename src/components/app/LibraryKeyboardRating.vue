<template>
  <Teleport to="body">
    <Transition name="library-rating-hint">
      <div v-if="hint" class="library-rating-hint" role="status" aria-live="polite">
        {{ hint }}
      </div>
    </Transition>
  </Teleport>
</template>

<script setup lang="ts">
import {useLibraryKeyboardRating} from '@/composable/useLibraryKeyboardRating'

const {hint} = useLibraryKeyboardRating()
</script>

<style scoped>
.library-rating-hint {
  position: fixed;
  left: 50%;
  bottom: calc(var(--floating-bottom-dock-reserve, 0px) + 32px);
  transform: translateX(-50%);
  max-width: calc(100vw - 32px);
  padding: 10px 18px;
  border-radius: 999px;
  background: rgba(0, 0, 0, 0.82);
  color: #fff;
  font-size: 0.95rem;
  text-align: center;
  white-space: pre-wrap;
  pointer-events: none;
  z-index: 10004;
}

.library-rating-hint-enter-active,
.library-rating-hint-leave-active {
  transition: opacity 0.15s ease;
}

.library-rating-hint-enter-from,
.library-rating-hint-leave-to {
  opacity: 0;
}

@media (prefers-reduced-motion: reduce) {
  .library-rating-hint-enter-active,
  .library-rating-hint-leave-active {
    transition: none;
  }
}
</style>
