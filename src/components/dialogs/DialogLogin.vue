<template>
  <v-dialog
    :model-value="modelValue"
    @update:model-value="$emit('update:modelValue', $event)"
    width="500"
    opacity="1"
    persistent
  >
    <v-card rounded="xl">
      <DialogHeader
        icon="account-circle-outline"
        @close="close"
        :header="setupRequired ? t('login.create_password') : t('login.welcome')"
        :buttons="buttons"
      />

      <v-card-text>
        <v-text-field
          v-model="password"
          @keyup.enter="logIn"
          :type="showPassword ? 'text' : 'password'"
          :hint="setupRequired ? t('login.create_password_hint') : settingsStore.passwordHint"
          :label="setupRequired ? t('login.new_password') : t('settings_labels.security.password')"
          class="mt-6"
          variant="outlined"
          density="comfortable"
          rounded="lg"
          persistent-hint
        >
          <template #append-inner>
            <v-btn v-tooltip:top="showPassword ? t('nas.hide_password') : t('nas.show_password')" :aria-label="showPassword ? t('nas.hide_password') : t('nas.show_password')" @click="showPassword = !showPassword" variant="text" icon>
              <v-icon v-if="showPassword">mdi-eye</v-icon>
              <v-icon v-else>mdi-eye-off</v-icon>
            </v-btn>
          </template>
        </v-text-field>

        <v-alert
          type="warning"
          variant="tonal"
          density="compact"
          rounded="xl"
          class="mt-4 text-caption"
        >
          {{ setupRequired ? t('login.create_password_hint') : t('login.password_required') }}
        </v-alert>

        <v-alert
          v-model="error"
          type="error"
          icon="mdi-alert"
          class="mt-4 text-caption"
          variant="tonal"
          density="compact"
          rounded="xl"
        >
          {{ t(throttled ? 'login.too_many_attempts' : 'login.wrong_password') }}
        </v-alert>

        <div v-if="!setupRequired" class="mt-4">
          <v-btn
            @click="toggleForgot"
            variant="text"
            size="small"
            prepend-icon="mdi-help-circle-outline"
          >
            {{ t('login.forgot_password') }}
          </v-btn>

          <v-expand-transition>
            <div v-if="showForgot" class="text-caption mt-2">
              <div>{{ t('login.forgot_password_steps') }}</div>
              <div v-if="resetPath" class="mt-2">
                <div class="text-medium-emphasis">{{ t('login.forgot_password_file') }}</div>
                <code class="d-block text-break user-select-all">{{ resetPath }}</code>
              </div>
            </div>
          </v-expand-transition>
        </div>
      </v-card-text>
    </v-card>
  </v-dialog>
</template>

<script setup lang="ts">
import {ref, computed, watch} from 'vue';
import {useI18n} from 'vue-i18n'
import DialogHeader from "@/components/elements/DialogHeader.vue";
import {useSettingsStore} from '@/stores/settings';
import {typedApi} from '@/services/typedApi';
import {setAuthToken} from '@/services/authSession';
import {useEventBus} from '@/utils/eventBus';

// Props
const props = defineProps({
  modelValue: {
    type: Boolean,
    required: true
  }
});

// Emits
const emit = defineEmits(['update:modelValue', 'success']);

// Pinia store
const settingsStore = useSettingsStore();
const {t} = useI18n()
const eventBus = useEventBus()

// Reactive data
const password = ref('');
const showPassword = ref(false);
const error = ref(false);
const throttled = ref(false);
const loading = ref(false);
const showForgot = ref(false);
const resetPath = ref('');
const setupRequired = ref(false);
const buttons = computed(() => [
  {
    icon: "close",
    text: t('common.exit'),
    variant: "outlined",
    function: () => {
      close();
    },
  },
  {
    icon: setupRequired.value ? "content-save" : "login",
    text: setupRequired.value ? t('login.save_password') : t('login.log_in'),
    color: "success",
    variant: "flat",
    function: () => {
      logIn();
    },
  }
]);

// The dialog component is reused for every lock, so wipe what was typed before.
function resetForm() {
  password.value = ''
  showPassword.value = false
  error.value = false
  throttled.value = false
  showForgot.value = false
}

async function refreshAuthMode() {
  try {
    const res = await typedApi.getAuthStatus()
    setupRequired.value = res.data.setupRequired === true
  } catch {
    setupRequired.value = false
  }
}

watch(() => props.modelValue, (open) => {
  if (!open) return
  resetForm()
  void refreshAuthMode()
}, {immediate: true})

// Methods
const logIn = async () => {
  loading.value = true
  error.value = false

  try {
    const res = setupRequired.value
      ? await typedApi.setup(password.value)
      : await typedApi.login(password.value)
    setAuthToken(res.data.token, res.data.mediaToken)
    resetForm()
    emit('success')
    eventBus.emit('app:authenticated')
  } catch (err: unknown) {
    throttled.value = (err as {response?: {status?: number}})?.response?.status === 429
    error.value = true
  } finally {
    loading.value = false
  }
};

const toggleForgot = async () => {
  showForgot.value = !showForgot.value
  if (!showForgot.value || resetPath.value) return
  try {
    const res = await typedApi.getAuthStatus()
    resetPath.value = res.data.resetPath ?? ''
  } catch {
    // The generic steps are still shown without the exact path.
  }
}

const close = () => {
  emit('update:modelValue', false);
};

</script>
