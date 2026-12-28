<template>
  <v-menu v-model="open" :close-on-content-click="false" max-height="420">
    <template #activator="{props: menu}">
      <v-btn v-bind="menu" class="align-self-start" size="small" variant="tonal" color="primary" rounded prepend-icon="mdi-plus">{{ label }}</v-btn>
    </template>
    <v-card min-width="320" rounded="lg">
      <v-text-field
        v-model="query" class="ma-2" :placeholder="t('common.search')" prepend-inner-icon="mdi-magnify"
        density="compact" variant="outlined" hide-details autofocus clearable
      />
      <v-list density="compact" max-height="340" class="overflow-auto">
        <v-list-item v-for="item in shown" :key="item.key" :title="item.label" :prepend-icon="item.icon" @click="pick(item)"/>
      </v-list>
    </v-card>
  </v-menu>
</template>

<script setup lang="ts" generic="T extends {key: string; label: string; icon: string}">
import {computed, ref} from 'vue'
import {useI18n} from 'vue-i18n'

const props = defineProps<{label: string; items: T[]}>()
const emit = defineEmits<{pick: [item: T]}>()
const {t} = useI18n()
const open = ref(false)
const query = ref<string | null>('')
const shown = computed(() => {
  const words = (query.value || '').toLowerCase().split(/\s+/).filter(Boolean)
  return props.items.filter((item) => words.every((word) => item.label.toLowerCase().includes(word)))
})

function pick(item: T) {
  open.value = false
  query.value = ''
  emit('pick', item)
}
</script>
