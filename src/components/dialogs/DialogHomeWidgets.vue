<template>
  <v-dialog
    :model-value="modelValue"
    width="760"
    max-width="95vw"
    scrollable
    @update:model-value="emit('update:modelValue', $event)"
  >
    <v-card rounded="xl">
      <DialogHeader
        icon="view-dashboard-outline"
        :header="t('settings_labels.general.home_widgets')"
        closable
        @close="emit('update:modelValue', false)"
      />

      <v-card-text class="pa-4 pa-sm-6">
        <v-alert
          type="info"
          variant="tonal"
          density="compact"
          rounded="xl"
          class="mb-4"
        >
          <span class="text-caption">{{ t('settings_labels.general.home_widgets_hint') }}</span>
        </v-alert>

        <v-switch
          :model-value="tonal"
          @update:model-value="setTonal(!!$event)"
          color="primary"
          density="compact"
          hide-details
          inset
          class="mb-3"
          :label="t('settings_labels.general.home_widgets_tonal')"
        />
        <div class="text-caption text-medium-emphasis mb-4">
          {{ t('settings_labels.general.home_widgets_tonal_hint') }}
        </div>

        <HomeWidgetsEditor/>
      </v-card-text>
    </v-card>
  </v-dialog>
</template>

<script setup lang="ts">
import {useI18n} from 'vue-i18n'
import DialogHeader from '@/components/elements/DialogHeader.vue'
import HomeWidgetsEditor from '@/components/widgets/HomeWidgetsEditor.vue'
import {useHomeWidgets} from '@/composable/useHomeWidgets'
import {useSettingsStore} from '@/stores/settings'
import {serializeHomeWidgetsConfig} from '@/utils/homeWidgets'
import {setOption} from '@/services/settingsService'

defineProps({
  modelValue: {
    type: Boolean,
    default: false,
  },
})

const emit = defineEmits(['update:modelValue'])

const {t} = useI18n()
const settingsStore = useSettingsStore()
const {config, tonal} = useHomeWidgets()

async function setTonal(value: boolean) {
  const serialized = serializeHomeWidgetsConfig({...config.value, tonal: value})
  settingsStore.home_widgets_config = serialized
  await setOption(serialized, 'home_widgets_config')
}
</script>
