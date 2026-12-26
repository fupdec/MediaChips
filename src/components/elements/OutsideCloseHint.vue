<template>
  <!-- On body: the dialog content clips its overflow, and the hint belongs to the scrim around it. -->
  <Teleport to="body">
    <Transition name="outside-close-hint">
      <div v-if="visible" class="outside-close-hint" role="status">
        {{ t('common.double_click_outside_to_close') }}
      </div>
    </Transition>
  </Teleport>
</template>

<script setup lang="ts">
import {useI18n} from 'vue-i18n'

/** Tells on the dialog scrim that a double-click there closes the dialog. */
defineProps<{visible: boolean}>()

const {t} = useI18n()
</script>

<style scoped>
.outside-close-hint {
  position: fixed;
  bottom: 10px;
  left: 50%;
  /* Above dialog overlays (Vuetify starts at 2400). */
  z-index: 3000;
  width: max-content;
  max-width: calc(100vw - 32px);
  padding: 4px 14px;
  border-radius: 14px;
  background: rgba(0, 0, 0, 0.78);
  color: #fff;
  font-size: 13px;
  line-height: 20px;
  text-align: center;
  /* The second click has to reach the scrim. */
  pointer-events: none;
  transform: translateX(-50%);
}

.outside-close-hint-enter-active,
.outside-close-hint-leave-active {
  transition: opacity 0.2s ease;
}

.outside-close-hint-enter-from,
.outside-close-hint-leave-to {
  opacity: 0;
}
</style>
