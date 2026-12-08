<template>
  <v-dialog
    :model-value="visible"
    :fullscreen="xs"
    :width="560"
    scrollable
    persistent
  >
    <v-card
      class="process-dialog"
      rounded="xl"
    >
      <v-card-text class="process-dialog__body pa-5 pa-sm-6">
        <v-alert
          type="info"
          density="compact"
          variant="tonal"
          rounded="xl"
          class="text-body-2 mb-4"
        >
          {{ displayText }}
        </v-alert>

        <div class="process-dialog__loader">
          <Loading />
        </div>
      </v-card-text>
      <v-card-actions class="process-dialog__actions px-5 px-sm-6 pb-5">
        <v-spacer />
        <v-btn
          color="primary"
          variant="tonal"
          rounded="lg"
          prepend-icon="mdi-dock-window"
          @click="collapseToTasks"
        >
          {{ t('process.collapse_to_tasks') }}
        </v-btn>
      </v-card-actions>
    </v-card>
  </v-dialog>
</template>

<script setup lang="ts">
import {computed, defineAsyncComponent, onBeforeUnmount, ref, watch} from 'vue'
import {useDisplay} from 'vuetify'
import {useI18n} from 'vue-i18n'
import {useNotificationsStore} from '@/stores/notifications'
import {useTasksStore} from '@/stores/tasks'

const props = defineProps({
  dialog: {
    type: Boolean,
    required: true,
  },
  text: {
    type: String,
    default: undefined,
  },
})

const {t} = useI18n()
const {xs} = useDisplay()
const notificationsStore = useNotificationsStore()
const tasksStore = useTasksStore()

const minimized = ref(false)
const taskId = ref<string | null>(null)
const displayText = computed(() => props.text ?? t('process.wait_until_end'))
const visible = computed(() => props.dialog && !minimized.value)

const Loading = defineAsyncComponent(() =>
  import('@/components/elements/Loading.vue'),
)

function clearTask() {
  if (!taskId.value) return
  tasksStore.removeTask(taskId.value)
  taskId.value = null
}

function collapseToTasks() {
  if (!taskId.value) {
    taskId.value = tasksStore.setTask({
      title: displayText.value,
      icon: 'progress-clock',
    })
  }
  minimized.value = true
  notificationsStore.show = true
}

watch(() => props.dialog, show => {
  if (show) {
    minimized.value = false
    return
  }
  minimized.value = false
  clearTask()
})

watch(displayText, text => {
  if (taskId.value) tasksStore.updateTask(taskId.value, {title: text})
})

onBeforeUnmount(clearTask)
</script>

<style scoped>
.process-dialog__loader {
  display: flex;
  justify-content: center;
  padding-block: 8px 4px;
}
.process-dialog__actions {
  padding-top: 0;
}
</style>
