<template>
  <template
    v-for="(item, index) in items"
    :key="`${index}-${item.action || item.labelKey || item.label || 'divider'}`"
  >
    <v-divider
      v-if="item.divider"
      class="ma-1"
    />

    <v-list-item
      v-else-if="item.submenu?.length"
      class="pr-2"
      link
    >
      <v-list-item-title class="system-menu-item-row">
        <span class="system-menu-item-lead">
          <span class="system-menu-item-icon">
            <v-icon v-if="item.icon">{{ item.icon }}</v-icon>
          </span>
          <span class="system-menu-item-label">{{ itemLabel(item) }}</span>
        </span>
        <v-icon size="18">mdi-menu-right</v-icon>
      </v-list-item-title>
      <v-menu
        activator="parent"
        open-on-hover
        submenu
        location="end"
        :transition="false"
        :open-delay="0"
        :close-delay="0"
        :close-on-content-click="false"
        content-class="system-menu-dropdown"
      >
        <v-list
          density="compact"
          class="context-menu"
          :lines="false"
          nav
          rounded="lg"
        >
          <div class="wrapper">
            <SystemMenuList
              :items="item.submenu"
              :is-action-disabled="isActionDisabled"
              :is-action-checked="isActionChecked"
              @action="emit('action', $event)"
            />
          </div>
        </v-list>
      </v-menu>
    </v-list-item>

    <v-list-item
      v-else-if="item.action"
      link
      class="pr-3"
      :disabled="item.disabled || isActionDisabled(item.action)"
      @mouseup.stop="emit('action', item.action)"
    >
      <v-list-item-title class="system-menu-item-row">
        <!-- Every row keeps the icon slot, so labels line up with or without an icon. -->
        <span class="system-menu-item-lead">
          <span class="system-menu-item-icon">
            <v-icon v-if="item.icon">{{ item.icon }}</v-icon>
            <span
              v-else-if="item.swatch"
              class="system-menu-swatch"
              :style="{backgroundColor: item.swatch}"
            />
            <!-- Checkable rows without an icon (languages) keep the check on the left. -->
            <v-icon
              v-else-if="item.checkable"
              class="system-menu-check"
              :class="{'system-menu-check--off': !isActionChecked(item.action)}"
            >
              mdi-check
            </v-icon>
          </span>
          <span class="system-menu-item-label">{{ itemLabel(item) }}</span>
        </span>
        <v-icon
          v-if="item.checkable && item.icon && isActionChecked(item.action)"
          class="system-menu-check system-menu-check--trailing"
          size="18"
        >
          mdi-check
        </v-icon>
        <v-hotkey
          v-if="item.hotkey"
          :keys="item.hotkey"
          variant="flat"
        />
      </v-list-item-title>
    </v-list-item>
  </template>
</template>

<script setup lang="ts">
import {useI18n} from 'vue-i18n'
import type {SystemMenuAction, SystemMenuItemConfig} from '@/types/systemMenu'

defineOptions({name: 'SystemMenuList'})

defineProps<{
  items: SystemMenuItemConfig[]
  isActionDisabled: (action: SystemMenuAction) => boolean
  isActionChecked: (action: SystemMenuAction) => boolean
}>()

const emit = defineEmits<{
  action: [action: SystemMenuAction]
}>()

const {t} = useI18n()

function itemLabel(item: SystemMenuItemConfig) {
  if (item.label) return item.label
  if (item.labelKey) return t(item.labelKey)
  return ''
}
</script>
