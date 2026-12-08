<template>
  <section class="widget-random-markers mb-6">
    <div class="d-flex align-center justify-space-between mb-3">
      <div class="d-flex align-center text-h6">
        <v-icon class="mr-2" size="24">mdi-tooltip-outline</v-icon>
        <span>{{ t('home.widgets.random_markers') }}</span>
      </div>

      <div class="d-flex align-center ga-1">
        <v-btn
          v-tooltip:top="t('home.widgets.random_markers_refresh')"
          @click="loadMarks"
          :loading="loading"
          color="primary"
          icon
          size="small"
          variant="text"
          :aria-label="t('home.widgets.random_markers_refresh')"
        >
          <v-icon>mdi-shuffle</v-icon>
        </v-btn>

        <v-btn
          v-if="marks.length"
          to="/markers"
          color="primary"
          variant="text"
          rounded
          size="small"
        >
          {{ t('home.widgets.view_all') }}
          <v-icon end size="18">mdi-chevron-right</v-icon>
        </v-btn>
      </div>
    </div>

    <div
      v-if="marks.length"
      class="widget-random-markers__scroll"
    >
      <div
        v-for="mark in marks"
        :key="mark.id"
        class="widget-random-markers__item"
      >
        <ItemMarker :mark="mark" plain-card/>
      </div>
    </div>

    <div
      v-else-if="loading"
      class="widget-random-markers__scroll"
      aria-hidden="true"
    >
      <HomeCardSkeleton
        v-for="index in 4"
        :key="index"
        variant="marker"
      />
    </div>

    <div
      v-else
      class="widget-random-markers__empty text-caption text-medium-emphasis"
    >
      {{ t('empty_states.no_items_title') }}
    </div>
  </section>
</template>

<script setup lang="ts">
import {onMounted, ref, watch} from 'vue'
import {useI18n} from 'vue-i18n'
import {typedApi} from '@/services/typedApi'
import ItemMarker from '@/components/items/ItemMarker.vue'
import HomeCardSkeleton from '@/components/widgets/HomeCardSkeleton.vue'
import type { MarkItem } from '@/types/stores'

const props = withDefaults(defineProps<{
  limit?: number
}>(), {
  limit: 8,
})

const {t} = useI18n()

const marks = ref<MarkItem[]>([])
const loading = ref(true)

async function loadMarks() {
  loading.value = true

  try {
    const response = await typedApi.getHomeMarkers({limit: props.limit})
    marks.value = response.data?.marks || []
  } catch (error) {
    console.error(error)
    marks.value = []
  } finally {
    loading.value = false
  }
}

onMounted(() => {
  loadMarks()
})

watch(() => props.limit, () => loadMarks())
</script>

<style lang="scss" scoped>
.widget-random-markers {
  &__empty {
    min-height: 28px;
    display: flex;
    align-items: center;
    padding: 2px 2px 4px;
  }

  &__scroll {
    display: flex;
    align-items: stretch;
    gap: 12px;
    overflow-x: auto;
    overflow-y: hidden;
    padding-bottom: 4px;
    scroll-snap-type: x proximity;
    -webkit-overflow-scrolling: touch;
  }

  &__item {
    width: 168px;
    flex: 0 0 168px;
    align-self: stretch;
    scroll-snap-align: start;

    :deep(.item--plain-card) {
      height: 100%;
    }

    :deep(.item--plain-card > .v-card.item-mark) {
      height: 100%;
      display: flex;
      flex-direction: column;
      box-shadow: none !important;
      border: 1px solid rgba(var(--v-theme-on-surface), 0.12) !important;
      overflow: hidden;
      transition: border-color 180ms ease;
    }

    :deep(.item--plain-card > .v-card.item-mark:hover) {
      border-color: rgb(var(--v-theme-primary)) !important;
    }

    :deep(.item-mark) {
      .item-mark__preview {
        border-radius: 0;
      }

      // One 10px gutter for title and chip, so both start on the same line as the card edge.
      .v-card-subtitle {
        margin-top: 0 !important;
        padding: 10px 10px 0;
        font-size: 0.75rem;
        line-height: 16px;
      }

      .v-card-text {
        flex: 1 1 auto;
        padding: 8px 10px 10px;
      }

      .time {
        font-size: 11px;
        padding: 0 6px;
      }
    }
  }
}
</style>
