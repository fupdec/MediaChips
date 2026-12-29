<template>
  <div class="d-flex flex-wrap ga-1">
    <v-chip v-for="token in tokens" :key="token" size="x-small" label color="primary" variant="tonal" @click="emit('pick', token)">{{ token }}</v-chip>
  </div>
</template>

<script setup lang="ts">
import {computed} from 'vue'
import {LIBRARY_ACTION_TOKENS} from '@shared/libraryActions'

const props = defineProps<{categories: string[]}>()
const emit = defineEmits<{pick: [token: string]}>()
const tokens = computed(() => [...LIBRARY_ACTION_TOKENS.map((token) => `{${token}}`), ...props.categories.map((name) => `{tags:${name}}`)])
</script>
