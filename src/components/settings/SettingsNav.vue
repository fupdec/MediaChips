<template>
  <nav class="settings-nav" aria-label="Settings sections">
    <v-list
      v-model:selected="selected"
      color="primary"
      density="comfortable"
      lines="one"
      nav
      class="settings-nav__list"
      :class="{'settings-nav__list--compact': compact}"
    >
      <template v-for="(item, index) in items" :key="item.value">
        <div
          v-if="index > 0 && groupFor(item) !== groupFor(items[index - 1])"
          class="settings-nav__group-gap"
          aria-hidden="true"
        ></div>
        <v-list-item
          :id="item.docId"
          :value="item.value"
          :aria-expanded="item.value === modelValue && sections?.length ? !collapsed : undefined"
          :aria-controls="item.value === modelValue && sections?.length && !collapsed ? 'settings-nav-contents' : undefined"
          @click="selectTab(item.value)"
          :slim="compact"
          class="settings-nav__item"
        >
          <template #prepend>
            <span class="settings-nav__icon" aria-hidden="true">
              <v-icon :icon="item.icon" size="20"/>
            </span>
          </template>
          <v-list-item-title>{{ t(item.labelKey) }}</v-list-item-title>
        </v-list-item>
        <div v-if="item.value === modelValue && sections?.length && !collapsed" id="settings-nav-contents" class="settings-nav__contents">
          <template v-for="(section, index) in sections" :key="section.section">
            <h3
              v-if="showContentsGroupHeading(sections, index)"
              class="settings-nav__contents-heading"
            >{{ section.groupTitle }}</h3>
            <a
              :href="section.href"
              :aria-current="activeSection === section.section ? 'location' : undefined"
              :class="{'settings-nav__contents-link--solo': soloContentsGroup(sections, index)}"
              @click.prevent="emit('select-section', section.section)"
            >{{ section.title }}</a>
          </template>
        </div>
      </template>
    </v-list>
  </nav>
</template>

<script setup lang="ts">
import {computed, ref, watch} from 'vue'
import {useI18n} from 'vue-i18n'
import {useDisplay} from 'vuetify'

export interface SettingsNavItem {
  value: string
  icon: string
  labelKey: string
  descKey: string
  docId?: string
}

export interface SettingsNavSection {
  section: string
  title: string
  href: string
  groupTitle?: string
}

const props = defineProps<{
  modelValue: string
  items: SettingsNavItem[]
  sections?: SettingsNavSection[]
  activeSection?: string
}>()

const emit = defineEmits<{
  'update:modelValue': [value: string]
  'select-section': [section: string]
  'select-tab': []
}>()

const {t} = useI18n()
const {smAndDown} = useDisplay()

const groups = new Map<string, string>([
  ['general', 'interface'],
  ['appearance', 'interface'],
  ['viewing', 'interface'],
  ['library', 'media'],
  ['processing', 'media'],
  ['maintenance', 'media'],
  ['copies', 'storage'],
  ['connections', 'storage'],
  ['database', 'storage'],
  ['plugins', 'extensions'],
  ['about', 'extensions'],
])

// Additional navigation entries are contributed by plugins and appended at the end.
function groupFor(item: SettingsNavItem): string {
  return groups.get(item.value) || 'extensions'
}

const compact = computed(() => smAndDown.value)
const collapsed = ref(false)

watch(() => props.modelValue, () => {
  collapsed.value = false
}, {flush: 'sync'})

// Vuetify emits the click before changing the selection.
function selectTab(value: string) {
  if (value === props.modelValue && props.sections?.length) {
    collapsed.value = !collapsed.value
    return
  }
  collapsed.value = false
  emit('select-tab')
}

const selected = computed({
  get: () => [props.modelValue],
  set: (value: string[]) => {
    const next = value[0]
    if (next && next !== props.modelValue) {
      emit('update:modelValue', next)
    }
  },
})

function startsContentsGroup(sections: SettingsNavSection[], index: number) {
  const groupTitle = sections[index]?.groupTitle
  return !!groupTitle && groupTitle !== sections[index - 1]?.groupTitle
}

function contentsGroupSize(sections: SettingsNavSection[], index: number) {
  const groupTitle = sections[index].groupTitle
  let size = 0
  for (let i = index; i < sections.length && sections[i].groupTitle === groupTitle; i++) size++
  return size
}

// A heading that only repeats the single link under it is a duplicate, not a group.
function showContentsGroupHeading(sections: SettingsNavSection[] | undefined, index: number) {
  if (!sections || !startsContentsGroup(sections, index)) return false
  return contentsGroupSize(sections, index) !== 1 || sections[index].title !== sections[index].groupTitle
}

function soloContentsGroup(sections: SettingsNavSection[] | undefined, index: number) {
  if (!sections || !startsContentsGroup(sections, index)) return false
  return !showContentsGroupHeading(sections, index)
}
</script>

<style scoped>
.settings-nav__group-gap {
  height: 16px;
}

.settings-nav__contents {
  /* Keep subsection hover and focus layers below the sticky category. */
  position: relative;
  z-index: 0;
  isolation: isolate;
  display: grid;
  gap: 2px;
  /* Same 6px as .settings-nav__item so expanded/collapsed section gaps match. */
  margin: 0 0 6px 26px;
  padding-left: 16px;
  border-left: 1px solid rgba(var(--v-theme-primary), .2);
}

.settings-nav__contents-heading {
  margin: 14px 8px 4px;
  color: rgba(var(--v-theme-on-surface), .85);
  font-size: .75rem;
  font-weight: 600;
  line-height: 1.4;
}

.settings-nav__contents-heading:first-child {
  margin-top: 4px;
}

.settings-nav__contents a {
  padding: 6px 8px;
  border-radius: 6px;
  color: rgba(var(--v-theme-on-surface), .7);
  text-decoration: none;
  font-size: .8125rem;
  line-height: 1.4;
}

.settings-nav__contents a.settings-nav__contents-link--solo {
  margin-top: 14px;
}

.settings-nav__contents a.settings-nav__contents-link--solo:first-child {
  margin-top: 4px;
}

.settings-nav__contents a:hover,
.settings-nav__contents a:focus-visible,
.settings-nav__contents a[aria-current] {
  color: rgb(var(--v-theme-primary));
  background: rgba(var(--v-theme-primary), .08);
}

.settings-nav__list {
  overflow: visible;
  background: transparent;
  padding: 0;
}

.settings-nav__item {
  /* Override Vuetify .v-list--nav margin-top: 4px so every row gap is exactly 6px. */
  margin-top: 0 !important;
  margin-bottom: 6px;
  border-radius: 10px;
  min-height: 48px;
  align-items: center;
  padding-block: 8px;
}

.settings-nav__item :deep(.v-list-item__overlay),
.settings-nav__item :deep(.v-list-item__underlay) {
  border-radius: 10px;
}

.settings-nav__item.v-list-item--active {
  background: rgba(var(--v-theme-primary), .1);
}

.settings-nav__item.v-list-item--active :deep(.v-list-item__overlay) {
  opacity: 0;
}

.settings-nav__item :deep(.v-list-item__prepend),
.settings-nav__item.v-list-item--two-line :deep(.v-list-item__prepend),
.settings-nav__item.v-list-item--three-line :deep(.v-list-item__prepend) {
  margin-top: 0 !important;
  padding-top: 0 !important;
  align-self: center !important;
}

.settings-nav__item :deep(.v-list-item__spacer) {
  width: 12px;
}

.settings-nav__icon {
  display: grid;
  place-items: center;
  flex: 0 0 30px;
  width: 30px;
  height: 30px;
  border-radius: 8px;
  background: rgba(var(--v-theme-primary), .12);
  color: rgb(var(--v-theme-primary));
}

.settings-nav__item.v-list-item--active .settings-nav__icon {
  background: rgb(var(--v-theme-primary));
  color: rgb(var(--v-theme-on-primary));
}

.settings-nav__item :deep(.v-list-item-title) {
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  font-weight: 600;
  letter-spacing: 0.01em;
  line-height: 1.3;
  margin-bottom: 0;
  color: rgba(var(--v-theme-on-surface), 0.92);
}

@media (min-width: 960px) {
  .settings-nav__item.v-list-item--active {
    position: sticky;
    top: 0;
    z-index: 2;
    /* Keep the sticky item opaque so scrolling links don't show through it. */
    background:
      linear-gradient(rgba(var(--v-theme-primary), .1), rgba(var(--v-theme-primary), .1)),
      rgb(var(--v-theme-background));
  }
}

.settings-nav__list--compact .settings-nav__item {
  min-height: 44px;
  padding-block: 8px;
  margin-bottom: 4px;
}

.settings-nav__list--compact .settings-nav__item :deep(.v-list-item-title) {
  margin-bottom: 0;
}
</style>
