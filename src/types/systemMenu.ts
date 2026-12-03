import {recommendedThemePalettes, type RecommendedPaletteId} from '@shared/recommendedThemePalettes'
import {LOCAL_AI_UI_ENABLED} from '@shared/features'
import {
  APP_MENU_LOCALE_NATIVE_NAMES,
  APP_MENU_LOCALES,
} from '@shared/electron/appMenuI18n'
import {
  APP_MENU_THEMES,
  type AppMenuSettingAction,
} from '@shared/electron/appMenuState'

export type SystemMenuAction =
  | 'addMedia'
  | 'importBackup'
  | 'exportBackup'
  | 'openDataFolder'
  | 'undo'
  | 'redo'
  | 'cut'
  | 'copy'
  | 'paste'
  | 'selectAll'
  | 'globalSearch'
  | 'commandPalette'
  | 'toggleTheme'
  | `setPalette:${RecommendedPaletteId}`
  | 'zoomIn'
  | 'zoomOut'
  | 'resetZoom'
  | 'toggleFullscreen'
  | 'settings'
  | 'lock'
  | 'restart'
  | 'exit'
  | 'minimizeWindow'
  | 'toggleMaximize'
  | 'closeWindow'
  | 'documentation'
  | 'localAi'
  | 'gettingStarted'
  | 'sendFeedback'
  | 'keyboardShortcuts'
  | 'checkUpdates'
  | 'versionHistory'
  | 'website'
  | 'toggleDevTools'
  | 'about'
  | AppMenuSettingAction

export interface SystemMenuItemConfig {
  action?: SystemMenuAction
  divider?: boolean
  icon?: string
  hotkey?: string
  labelKey?: string
  label?: string
  checkable?: boolean
  /** Greyed out regardless of the action state (Restore/Maximize in the window menu). */
  disabled?: boolean
  /** Colour dot drawn in the icon slot instead of an icon (palette items). */
  swatch?: string
  submenu?: SystemMenuItemConfig[]
}

export interface SystemMenuConfig {
  icon?: string
  id: 'file' | 'edit' | 'view' | 'app' | 'window' | 'help'
  labelKey: string
  items: SystemMenuItemConfig[]
}

const LANGUAGE_ITEMS: SystemMenuItemConfig[] = APP_MENU_LOCALES.map((code) => ({
  action: `setLocale:${code}`,
  label: APP_MENU_LOCALE_NATIVE_NAMES[code],
  checkable: true,
}))

const THEME_ITEMS: SystemMenuItemConfig[] = APP_MENU_THEMES.map((mode) => ({
  action: `setTheme:${mode}`,
  icon: mode === 'system'
    ? 'mdi-theme-light-dark'
    : mode === 'dark'
      ? 'mdi-weather-night'
      : 'mdi-weather-sunny',
  labelKey: `systemBar.theme_${mode}`,
  checkable: true,
}))

/**
 * Windows-style window menu behind the app icon at the left of the system bar. Like the native
 * one, Restore is only enabled while the window is maximized and Maximize only while it is not.
 */
export function buildWindowMenu(maximized: boolean): SystemMenuConfig {
  return {
    id: 'window',
    labelKey: 'systemBar.menu_window',
    items: [
      {
        action: 'toggleMaximize',
        icon: 'mdi-window-restore',
        labelKey: 'systemBar.restore_window',
        disabled: !maximized,
      },
      {action: 'minimizeWindow', icon: 'mdi-window-minimize', labelKey: 'systemBar.minimize'},
      {
        action: 'toggleMaximize',
        icon: 'mdi-window-maximize',
        labelKey: 'systemBar.maximize',
        disabled: maximized,
      },
      {divider: true},
      {action: 'closeWindow', icon: 'mdi-close', labelKey: 'systemBar.close_window', hotkey: 'Alt+F4'},
    ],
  }
}

export const SYSTEM_MENUS: SystemMenuConfig[] = [
  {
    id: 'app',
    icon: 'mdi-application-cog-outline',
    labelKey: 'systemBar.menu_app',
    items: [
      {action: 'settings', icon: 'mdi-cog', labelKey: 'systemBar.settings', hotkey: 'Ctrl+,'},
      {action: 'lock', icon: 'mdi-lock', labelKey: 'systemBar.lock'},
      {divider: true},
      {
        action: 'toggleMinimizeToTray',
        icon: 'mdi-inbox-arrow-down',
        labelKey: 'systemBar.minimize_to_tray',
        checkable: true,
      },
      {divider: true},
      {action: 'restart', icon: 'mdi-restart', labelKey: 'systemBar.restart'},
      {action: 'exit', icon: 'mdi-logout', labelKey: 'common.exit', hotkey: 'Ctrl+Q'},
    ],
  },
  {
    id: 'file',
    icon: 'mdi-file-outline',
    labelKey: 'systemBar.menu_file',
    items: [
      {action: 'addMedia', icon: 'mdi-plus', labelKey: 'systemBar.add_media'},
      {divider: true},
      {action: 'importBackup', icon: 'mdi-database-import', labelKey: 'systemBar.import_backup'},
      {action: 'exportBackup', icon: 'mdi-database-export', labelKey: 'systemBar.export_backup'},
      {divider: true},
      {action: 'openDataFolder', icon: 'mdi-folder-open', labelKey: 'systemBar.open_data_folder'},
    ],
  },
  {
    id: 'view',
    icon: 'mdi-view-dashboard-outline',
    labelKey: 'systemBar.menu_view',
    items: [
      {action: 'globalSearch', icon: 'mdi-magnify', labelKey: 'systemBar.global_search', hotkey: '/'},
      {action: 'commandPalette', icon: 'mdi-console-line', labelKey: 'systemBar.command_palette', hotkey: 'Ctrl+K'},
      {divider: true},
      {
        icon: 'mdi-theme-light-dark',
        labelKey: 'systemBar.theme',
        submenu: THEME_ITEMS,
      },
      {
        icon: 'mdi-palette-swatch',
        labelKey: 'settings_labels.appearance.recommended_colors',
        submenu: recommendedThemePalettes.map(({id, light}) => ({
          action: `setPalette:${id}`,
          labelKey: `settings_labels.appearance.palette_${id}`,
          swatch: light.primary,
        })),
      },
      {
        icon: 'mdi-translate',
        labelKey: 'systemBar.language',
        submenu: LANGUAGE_ITEMS,
      },
      {divider: true},
      {
        action: 'toggleSfwMode',
        icon: 'mdi-eye-off-outline',
        labelKey: 'systemBar.sfw_mode',
        checkable: true,
      },
      {divider: true},
      {
        icon: 'mdi-menu',
        labelKey: 'systemBar.navigation',
        submenu: [
          {
            action: 'toggleBottomBar',
            icon: 'mdi-dock-bottom',
            labelKey: 'systemBar.nav_bottom_bar',
            checkable: true,
          },
          {
            action: 'toggleNavPlaylists',
            icon: 'mdi-playlist-play',
            labelKey: 'systemBar.nav_playlists',
            checkable: true,
          },
          {
            action: 'toggleNavMarkers',
            icon: 'mdi-bookmark-multiple-outline',
            labelKey: 'systemBar.nav_markers',
            checkable: true,
          },
          {
            action: 'toggleNavTrash',
            icon: 'mdi-delete-outline',
            labelKey: 'systemBar.nav_trash',
            checkable: true,
          },
        ],
      },
      {
        action: 'toggleSidebar',
        icon: 'mdi-view-sidebar-outline',
        labelKey: 'systemBar.show_sidebar',
        checkable: true,
        hotkey: 'B',
      },
      {
        action: 'toggleInspector',
        icon: 'mdi-information-outline',
        labelKey: 'systemBar.show_inspector',
        checkable: true,
        hotkey: 'I',
      },
      {divider: true},
      {
        icon: 'mdi-play-circle-outline',
        labelKey: 'systemBar.playback',
        submenu: [
          {
            action: 'toggleSystemPlayer',
            icon: 'mdi-television-play',
            labelKey: 'systemBar.system_player',
            checkable: true,
          },
          {
            action: 'toggleSeparatePlayerWindow',
            icon: 'mdi-dock-window',
            labelKey: 'systemBar.separate_player_window',
            checkable: true,
          },
          {
            action: 'togglePreviewSound',
            icon: 'mdi-volume-high',
            labelKey: 'systemBar.preview_sound',
            checkable: true,
          },
        ],
      },
      {divider: true},
      {action: 'zoomIn', icon: 'mdi-magnify-plus-outline', labelKey: 'systemBar.zoom_in', hotkey: 'Ctrl++'},
      {action: 'zoomOut', icon: 'mdi-magnify-minus-outline', labelKey: 'systemBar.zoom_out', hotkey: 'Ctrl+-'},
      {action: 'resetZoom', icon: 'mdi-magnify-scan', labelKey: 'systemBar.reset_zoom', hotkey: 'Ctrl+0'},
      {divider: true},
      {action: 'toggleFullscreen', icon: 'mdi-fullscreen', labelKey: 'systemBar.toggle_fullscreen'},
    ],
  },
  {
    id: 'help',
    icon: 'mdi-help-circle-outline',
    labelKey: 'systemBar.menu_help',
    items: [
      {action: 'documentation', icon: 'mdi-book-open-page-variant', labelKey: 'systemBar.documentation'},
      ...(LOCAL_AI_UI_ENABLED
        ? [{action: 'localAi' as const, icon: 'mdi-robot-outline', labelKey: 'settings_labels.local_ai.chat_title'}]
        : []),
      {action: 'gettingStarted', icon: 'mdi-flag-outline', labelKey: 'systemBar.getting_started'},
      {action: 'sendFeedback', icon: 'mdi-message-text-outline', labelKey: 'systemBar.send_feedback'},
      {action: 'keyboardShortcuts', icon: 'mdi-keyboard-outline', labelKey: 'systemBar.keyboard_shortcuts'},
      {divider: true},
      {action: 'checkUpdates', icon: 'mdi-update', labelKey: 'systemBar.check_updates'},
      {action: 'versionHistory', icon: 'mdi-text', labelKey: 'systemBar.version_history'},
      {action: 'website', icon: 'mdi-web', labelKey: 'systemBar.website'},
      {divider: true},
      {action: 'toggleDevTools', icon: 'mdi-code-braces', labelKey: 'systemBar.toggle_dev_tools', hotkey: 'Ctrl+Shift+I'},
      {divider: true},
      {action: 'about', icon: 'mdi-information-variant', labelKey: 'settings.tabs.about'},
    ],
  },
]

/** Preserve every desktop menu in a single icon menu beside the page actions. */
export function buildCompactWindowMenu(maximized: boolean): SystemMenuConfig {
  return {
    ...buildWindowMenu(maximized),
    items: [
      ...SYSTEM_MENUS.map(menu => ({labelKey: menu.labelKey, icon: menu.icon, submenu: menu.items})),
      {divider: true},
      ...buildWindowMenu(maximized).items,
    ],
  }
}
