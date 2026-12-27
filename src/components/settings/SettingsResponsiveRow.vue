<template>
  <component :is="as" class="settings-responsive-row" :class="{'settings-responsive-row--off': off}">
    <div class="settings-responsive-row__main">
      <span v-if="icon" class="settings-responsive-row__icon" aria-hidden="true">
        <v-icon size="20">{{ icon.startsWith('mdi-') ? icon : `mdi-${icon}` }}</v-icon>
      </span>
      <div class="settings-responsive-row__text">
        <component :is="titleTag" :id="titleId" class="settings-responsive-row__title">{{ title }}</component>
        <p v-if="description" class="settings-responsive-row__description">{{ description }}</p>
        <slot/>
      </div>
    </div>
    <div v-if="$slots.actions" class="settings-responsive-row__actions">
      <slot name="actions"/>
    </div>
  </component>
</template>

<script setup lang="ts">
withDefaults(defineProps<{
  title: string
  description?: string
  icon?: string
  titleId?: string
  titleTag?: 'span' | 'div' | 'h4'
  as?: 'div' | 'li'
  off?: boolean
}>(), {
  description: undefined,
  icon: undefined,
  titleId: undefined,
  titleTag: 'span',
  as: 'div',
  off: false,
})
</script>

<style scoped>
.settings-responsive-row {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px 12px;
  min-width: 0;
  padding-block: 12px;
  background: transparent;
}
.settings-responsive-row__main {
  display: flex;
  flex: 1 1 280px;
  align-items: center;
  gap: 12px;
  min-width: 0;
  max-width: 100%;
}
.settings-responsive-row__icon {
  display: inline-flex;
  flex: 0 0 36px;
  align-items: center;
  justify-content: center;
  width: 36px;
  height: 36px;
  border-radius: 10px;
  color: rgb(var(--tone, var(--v-theme-primary)));
  background: rgba(var(--tone, var(--v-theme-primary)), .09);
}
.settings-responsive-row__text {
  display: flex;
  flex: 1;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
  overflow-wrap: anywhere;
}
.settings-responsive-row__title {
  margin: 0;
  font-size: .875rem;
  font-weight: 600;
  line-height: 1.4;
}
.settings-responsive-row__description {
  margin: 0;
  font-size: .8125rem;
  line-height: 1.5;
  color: rgba(var(--v-theme-on-surface), .65);
}
.settings-responsive-row__actions {
  display: flex;
  flex: 0 1 auto;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
  min-width: 0;
  max-width: 100%;
}
.settings-responsive-row--off .settings-responsive-row__icon,
.settings-responsive-row--off .settings-responsive-row__title {
  opacity: .45;
}
</style>
