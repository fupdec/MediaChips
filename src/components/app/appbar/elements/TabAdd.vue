<template>
  <AppBarButton
    :action="add"
    :text="t('appbar.buttons.create_tab')"
    :disabled="route.path === '/tag'"
    icon="tab"
  />
</template>

<script setup lang="ts">
import { useRouter, useRoute } from 'vue-router'
import { useI18n } from 'vue-i18n'
import { getApiErrorMessage } from '@/types/vue'
import { useNotificationsStore } from '@/stores/notifications'

import { useItemsStore } from '@/stores/items'

import AppBarButton from '@/components/app/appbar/AppBarButton.vue'
import {typedApi} from '@/services/typedApi'
import {getTabUrl} from '@/services/routeService'
import {reloadTabsCatalog} from '@/composable/appCatalogs'
import {copyCurrentPageSettingsToTab} from '@/utils/tabPageSettings'
import type { TabLike } from '@/types/common'

/* ---------------- STORES ---------------- */

const items = useItemsStore()

/* ---------------- UTILS ---------------- */

const router = useRouter()
const route = useRoute()
const { t } = useI18n()
const notifyRequestError = (error: unknown) => {
  useNotificationsStore().setNotification({type: 'error', text: getApiErrorMessage(error, t('common.error'))})
}

const ENV = items.environment

/* ---------------- METHODS ---------------- */

async function add() {
  try {
    const { data } = await typedApi.createTab({
      name: items.name,
      icon: items.icon,
      url: route.path,
      tagId: ENV.tag_id,
      mediaTypeId: ENV.media_type_id,
      metaId: ENV.meta_id,
    })

    const tabId = Number((data as TabLike)?.id)
    if (Number.isFinite(tabId) && tabId > 0) {
      await copyCurrentPageSettingsToTab(tabId)
    }

    // заменяет Vue.prototype.$getTabUrl
    const url = getTabUrl(data as TabLike)

    router.push(url)

    // заменяет $root.$emit("getTabs")
    void reloadTabsCatalog()

  } catch (e) {
    console.error(e)
    notifyRequestError(e)
  }
}
</script>
