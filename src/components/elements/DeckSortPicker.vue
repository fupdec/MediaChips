<template>
  <!-- Narrow screens: one icon button with the options in a menu, like the other deck buttons. -->
  <v-menu
    v-if="smAndDown || compact"
    v-model="menuOpen"
    :close-on-content-click="false"
    location="bottom"
    :transition="false"
    :content-class="panelMode ? 'filters-picker-menu' : undefined"
  >
    <template #activator="{ props: activatorProps }">
      <v-btn
        v-bind="activatorProps"
        v-tooltip:top="selectionLabel"
        :aria-label="selectionLabel"
        class="items-control-deck__sort-icon"
        :color="labeled ? undefined : 'primary'"
        :variant="labeled ? 'text' : 'tonal'"
        :size="labeled ? undefined : 'small'"
        :icon="!labeled"
        :rounded="labeled ? 'xl' : undefined"
        :disabled="disabled"
      >
        <v-icon size="18" :start="labeled">{{ directionIcon }}</v-icon>
        <span v-if="labeled" class="deck-sort-picker__label">{{ selectionLabel }}</span>
      </v-btn>
    </template>

    <PickerPanel
      v-if="panelMode"
      show-search
      :items="items"
      :model-value="modelValue ?? ''"
      :direction="direction && hasDirection ? direction : undefined"
      @select="select"
    >
      <template v-if="direction" #search-append>
        <!-- mousedown.prevent keeps the focus in the search box. -->
        <v-btn
          v-tooltip:top="t('filters.change_direction')"
          :aria-label="t('filters.change_direction')"
          class="deck-sort-picker__direction"
          color="primary"
          variant="tonal"
          rounded="lg"
          icon
          :disabled="!hasDirection"
          @mousedown.prevent
          @click="emit('toggleDirection')"
        >
          <v-icon size="20">{{ directionIcon }}</v-icon>
        </v-btn>
      </template>
    </PickerPanel>

    <v-list
      v-else
      density="compact"
      class="deck-sort-picker__menu"
      max-height="360"
    >
      <template v-if="direction">
        <v-list-item
          color="primary"
          density="compact"
          :disabled="!hasDirection"
          @click="emit('toggleDirection')"
        >
          <template #prepend>
            <v-icon size="small">{{ directionIcon }}</v-icon>
          </template>
          <v-list-item-title>{{ t('filters.change_direction') }}</v-list-item-title>
        </v-list-item>
        <v-divider class="my-1"/>
      </template>

      <template v-for="entry in items" :key="`${entry.kind}:${entry.value}`">
        <v-list-subheader v-if="entry.kind === 'header'">{{ entry.title }}</v-list-subheader>
        <v-divider v-else-if="entry.kind === 'divider'"/>
        <v-list-item
          v-else
          :active="entry.value === modelValue"
          color="primary"
          density="compact"
          @click="select(entry.value)"
        >
          <template #title>
            <div class="text-body-2 py-1">
              <v-icon v-if="entry.icon" :icon="`mdi-${entry.icon}`" size="small"/>
              <span :class="{'pl-4': entry.icon}">{{ entry.title }}</span>
            </div>
          </template>
          <template v-if="direction && entry.value === modelValue" #append>
            <v-icon size="small">{{ directionIcon }}</v-icon>
          </template>
        </v-list-item>
      </template>
    </v-list>
  </v-menu>

  <PagePickerField
    v-else
    :model-value="modelValue"
    :items="items"
    :direction="direction"
    :has-direction="hasDirection"
    :placeholder="placeholder || t('filters.sort_by')"
    :disabled="disabled"
    class="items-control-deck__field items-control-deck__sort"
    @update:model-value="emit('update:modelValue', $event)"
    @toggle-direction="emit('toggleDirection')"
  />
</template>

<script setup lang="ts">
import {computed} from 'vue'
import {useI18n} from 'vue-i18n'
import {useDisplay} from 'vuetify'
import {useDeckMenu} from '@/composable/useDeckControlsInAppBar'
import PagePickerField from '@/components/elements/PagePickerField.vue'
import PickerPanel from '@/components/elements/PickerPanel.vue'
import {PICKER_PANEL_THRESHOLD, type PickerEntry} from '@/utils/pagePickerField'

/**
 * The sort control of a page control deck (media/tags, folders, markers, galleries):
 * a picker field with the direction inside on wide screens, an icon button with a menu on narrow ones.
 */
const props = withDefaults(defineProps<{
  modelValue: string | null | undefined
  items: PickerEntry[]
  /** Omit when the list has no direction at all. */
  direction?: 'asc' | 'desc'
  /** False when the current option has a fixed order (the direction control is disabled). */
  hasDirection?: boolean
  placeholder?: string
  compact?: boolean
  /** The compact button shows the current option next to its icon (wide app bar). */
  labeled?: boolean
  disabled?: boolean
}>(), {
  direction: undefined,
  hasDirection: true,
  placeholder: '',
  disabled: false,
})

const emit = defineEmits<{
  'update:modelValue': [value: string]
  toggleDirection: []
}>()

const {t} = useI18n()
const {smAndDown} = useDisplay()
const menuOpen = useDeckMenu()

const options = computed(() => props.items.filter((entry) => entry.kind === 'option'))
const panelMode = computed(() => options.value.length >= PICKER_PANEL_THRESHOLD)

const selectionLabel = computed(() =>
  options.value.find((entry) => entry.value === props.modelValue)?.title
  || props.placeholder
  || t('filters.sort_by'))

const directionIcon = computed(() => (props.direction === 'asc' ? 'mdi-sort-ascending' : 'mdi-sort-descending'))

function select(value: string) {
  if (!options.value.some((entry) => entry.value === value)) return
  emit('update:modelValue', value)
  menuOpen.value = false
}
</script>

<style scoped lang="scss">
.deck-sort-picker__direction {
  flex: none;
  width: 40px;
  height: 40px;
}

.deck-sort-picker__label {
  max-width: 180px;
  overflow: hidden;
  text-overflow: ellipsis;
}

.deck-sort-picker__menu {
  min-width: 220px;
}
</style>
