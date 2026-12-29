<template>
  <v-input
    v-model="kind"
    :rules="[value => !!value || t('validation.type_required')]"
    :disabled="disabled"
    hide-details="auto"
    class="media-kind"
  >
    <OptionCards v-model="kind" :label="t('media.type.opens_as')" :options="choices" :disabled="disabled"/>
  </v-input>
</template>

<script setup lang="ts">
import {computed} from 'vue'
import {useI18n} from 'vue-i18n'
import OptionCards from '@/components/ui/OptionCards.vue'
import {MEDIA_KIND_ICONS, mediaKinds, type MediaKind} from '@/utils/mediaType'

defineProps<{disabled?: boolean}>()
const kind = defineModel<MediaKind>()
const {t} = useI18n()
const choices = computed(() => mediaKinds.map(value => ({
  value,
  title: t(`media.type_names.${value}`),
  hint: t(value === 'file' ? 'media.type.system_hint' : `media.type.kind_hints.${value}`),
  icon: `mdi-${MEDIA_KIND_ICONS[value]}`,
})))
</script>

<style scoped>
.media-kind {
  margin-bottom: 20px;
}
</style>
