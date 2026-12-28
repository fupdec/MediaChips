<template>
  <v-container class="all-tags-page items-layout-container">
    <PageControlDeck
      icon="tag-multiple-outline"
      :title="t('navigation.all_tags')"
    >
      <template v-if="appStore.tags.length" #badges>
        <span class="items-page-header__meta">
          <AnimatedNumber :value="appStore.tags.length"/>
        </span>
      </template>

      <template v-if="tagCategories.length >= 2" #controls="{inAppBar, labels}">
        <AppBarButton
          v-if="labels"
          :action="openCategoryMerge"
          :text="t('meta.dialogs.merge_categories_title')"
          icon="set-merge"
        />
        <v-btn
          v-else-if="smAndDown || inAppBar"
          v-tooltip:top="t('meta.dialogs.merge_categories_title')"
          :aria-label="t('meta.dialogs.merge_categories_title')"
          color="primary"
          variant="tonal"
          size="small"
          icon
          @click="openCategoryMerge"
        >
          <v-icon size="18">mdi-set-merge</v-icon>
        </v-btn>
        <v-btn
          v-else
          color="primary"
          variant="tonal"
          size="small"
          rounded="xl"
          @click="openCategoryMerge"
        >
          <v-icon size="18" start>mdi-set-merge</v-icon>
          {{ t('meta.dialogs.merge_categories_title') }}
        </v-btn>
      </template>
    </PageControlDeck>

    <AllTagsBoard />
  </v-container>
</template>

<script setup lang="ts">
import {computed} from 'vue'
import {useI18n} from 'vue-i18n'
import {useDisplay} from 'vuetify'
import AppBarButton from '@/components/app/appbar/AppBarButton.vue'
import PageControlDeck from '@/components/elements/PageControlDeck.vue'
import AnimatedNumber from '@/components/elements/AnimatedNumber.vue'
import AllTagsBoard from '@/components/tags/AllTagsBoard.vue'
import {useAppStore} from '@/stores/app'
import {useDialogsStore} from '@/stores/dialogs'

const {t} = useI18n()
const appStore = useAppStore()
const dialogsStore = useDialogsStore()
const {smAndDown} = useDisplay()

const tagCategories = computed(() =>
  appStore.meta.filter((item) => item.type === 'array'),
)

const openCategoryMerge = () => {
  if (tagCategories.value.length < 2) return
  dialogsStore.openTagCategoryMerge(tagCategories.value)
}
</script>

<style scoped lang="scss">
.all-tags-page {
  max-width: 1600px;
}
</style>
