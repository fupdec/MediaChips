<template>
  <v-tooltip location="bottom">
    <template #activator="{ props }">
      <v-btn
        :aria-label="t('appbar.buttons.help')"
        v-bind="props"
        icon
        @click="dialogsStore.documentation = true"
      >
        <v-icon>mdi-help-circle-outline</v-icon>
      </v-btn>
    </template>
    <span>{{ t("appbar.buttons.help") }}</span>
  </v-tooltip>
</template>

<script setup lang="ts">
import {useI18n} from "vue-i18n"
import {useDialogsStore} from "@/stores/dialogs"

const dialogsStore = useDialogsStore()
const {t} = useI18n()
</script>
