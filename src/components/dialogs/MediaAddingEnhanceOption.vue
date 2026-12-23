<template>
  <div class="media-adding-enhance-option">
    <v-checkbox v-model="checked" density="compact" hide-details color="primary" :disabled="disabled">
      <template #label>
        <span class="media-adding-enhance-option__label">
          <span class="text-body-2">{{ label }}</span>
          <span class="text-caption text-medium-emphasis">{{ hint }}</span>
        </span>
      </template>
    </v-checkbox>
    <ButtonDocumentation :id="documentation" dense />
    <!-- Outside the label: a disabled checkbox dims it, and this is what tells the reason. -->
    <div v-if="note" class="media-adding-enhance-option__note text-caption">
      <v-icon icon="mdi-information-outline" size="14" /> {{ note }}
    </div>
  </div>
</template>

<script setup lang="ts">
import ButtonDocumentation from '@/components/ui/ButtonDocumentation.vue'

defineProps<{label: string, hint: string, note?: string, documentation: string, disabled?: boolean}>()
const checked = defineModel<boolean>({required: true})
</script>

<style scoped>
.media-adding-enhance-option {
  display: grid;
  grid-template-columns: minmax(0, 1fr) auto;
  align-items: center;
  padding-block: 4px;
}

.media-adding-enhance-option :deep(.v-label) {
  white-space: normal;
}

.media-adding-enhance-option__label {
  display: flex;
  flex-direction: column;
  padding-block: 4px;
  line-height: 1.35;
}

.media-adding-enhance-option__note {
  grid-column: 1 / -1;
  padding-inline-start: 40px;
}
</style>
