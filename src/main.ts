import { createApp } from 'vue'
import { createPinia } from 'pinia'
import App from '@/App.vue'
import router from '@/router'
import { i18n, registerVuetifyForLocales, loadLocale } from '@/i18n/loadLocale'

// Windows native player window: the OS draws the frame (title bar, borders) around the page.
if (new URLSearchParams(window.location.search).get('frame') === 'native') {
  document.documentElement.classList.add('native-frame')
}

// ============ VUETIFY SETUP ============
import '@mdi/font/css/materialdesignicons.min.css'
import 'vuetify/styles'
import { createVuetify } from 'vuetify'
import { createVueI18nAdapter } from 'vuetify/locale/adapters/vue-i18n'
import { useI18n } from 'vue-i18n'

const vuetify = createVuetify({
  locale: {
    // Vue-i18n locale union widens beyond the adapter's literal `"en"` default.
    adapter: createVueI18nAdapter({ i18n: i18n as never, useI18n }),
    messages: {
      en: i18n.global.getLocaleMessage('en'),
    },
  },

  defaults: {
    VProgress: {
      color: 'primary',
    },
    VCheckbox: {
      color: 'primary',
    },
    VSwitch: {
      color: 'primary',
    },
    VTextField: {
      color: 'primary',
    },
    VSelect: {
      color: 'primary',
    },
    VAutocomplete: {
      color: 'primary',
    },
    VSlider: {
      color: 'primary',
    },
  },

  theme: {
    defaultTheme: 'light',
    options: {
      customProperties: true,
    },
    icons: {
      iconfont: 'mdi',
    },
    themes: {
      light: {
        colors: {
          error: '#f24343',
        }
      },
      dark: {
        colors: {
          error: '#f24343',
        }
      },
    },
  },
} as Parameters<typeof createVuetify>[0])

registerVuetifyForLocales(vuetify)

// ============ GLOBAL EVENTS ============
import eventBus from '@/utils/eventBus'
import { openOnboarding } from '@/composable/useOnboarding'

// ============ PINIA STORE ============
import { useAppStore } from '@/stores/app'
import { useItemsStore } from '@/stores/items'

// ============ PLUGINS ============
import operable from '@/plugins/operable'
import readable from '@/plugins/readable'

// ============ WEBSITE DEMO ============
import {startDemoMode} from '@/demo/startDemoMode'
import {installTauriWindowDrag} from '@/services/tauriShell'
import {installTauriMpvApi} from '@/services/tauriMpv'

// MEDIA_CHIPS_DEMO=1 builds answer the API from recorded data, so nothing may call it before this runs.
const demoReady = import.meta.env.MEDIA_CHIPS_DEMO ? startDemoMode() : null

// ============ CREATE APP ============
const app = createApp(App)
const pinia = createPinia()

app.use(pinia)
app.use(router)
app.use(i18n)
app.use(vuetify)

app.provide('eventBus', eventBus)

const store = useAppStore()
const itemsStore = useItemsStore()

router.beforeEach((to, from, next) => {
  if (to.name !== from.name) {
    itemsStore.isSelect = false
    itemsStore.selection = []
    itemsStore.selected_last = null
    itemsStore.type = ''
    itemsStore.find_duplicates = false
    itemsStore.duplicates_by = null
  }
  next()
})

app.use(operable, { router, store })
app.use(readable, { router, store, i18n })

router.isReady().then(async () => {
  const locale = await loadLocale(String(i18n.global.locale.value))
  i18n.global.locale.value = locale as typeof i18n.global.locale.value

  if (import.meta.env.DEV) {
    document.documentElement.classList.add('dev-text-selection')
  }

  if (demoReady) await demoReady

  app.mount('#app')
  // Frameless Windows Tauri window: drag regions move it (no-op elsewhere).
  installTauriWindowDrag()
  // Native mpv bridge for Tauri (no-op outside the shell); then detect playerWindowOnly.
  installTauriMpvApi()
  void import('@/services/nativePlayer').then(({detectNativePlayerMode}) => detectNativePlayerMode())

  // Console helper (all builds): window.__openOnboarding() reopens the welcome dialog.
  ;(window as Window & {__openOnboarding?: () => void}).__openOnboarding = openOnboarding

  // The demo has its own service worker (demo-sw.js) and no app-shell cache.
  if (!import.meta.env.MEDIA_CHIPS_DEMO) {
    void import('@/services/registerPwa').then(({registerPwa}) => {
      void registerPwa()
    })
  }

  if (import.meta.env.DEV) {
    import('@/utils/devTestNotifications').then(({fireTestNotifications}) => {
      ;(window as Window & {__testToasts?: () => void}).__testToasts = fireTestNotifications
    })
    import('@/utils/galleryPerfCounters').then(({getGalleryPerfSnapshot}) => {
      ;(window as Window & {__galleryPerf?: () => ReturnType<typeof getGalleryPerfSnapshot>}).__galleryPerf = getGalleryPerfSnapshot
    })
  }
})
