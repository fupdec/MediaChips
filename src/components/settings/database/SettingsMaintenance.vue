<template>
  <SettingsList class="settings-maintenance">
    <SettingsLibraryHealthGuide/>

    <SettingsGroupLabel :title="t('settingsLayout.maintenance_data_analysis')" icon="file-document-outline" accent/>
    <SettingsSection class="settings-compact-group" padded>
      <SettingsBackfillTask :config="VIDEO_CODEC_BACKFILL"/>
    </SettingsSection>
    <SettingsSection class="settings-compact-group" padded>
      <SettingsBackfillTask :config="MEDIA_CREATED_BACKFILL"/>
    </SettingsSection>
    <SettingsSection id="settings-duplicate-index" class="settings-compact-group" padded>
      <SettingsBackfillTask :config="FINGERPRINT_BACKFILL">
        <SettingsSwitch
          option="remoteOshashBackground"
          :title="t('settings_labels.database.remote_oshash_background')"
          :hint="t('settings_labels.database.remote_oshash_background_hint')"
          data-testid="remote-oshash-background"
        />
      </SettingsBackfillTask>
    </SettingsSection>
    <SettingsSection class="settings-compact-group" padded>
      <SettingsBackfillTask :config="VISUAL_HASH_BACKFILL"/>
    </SettingsSection>
    <SettingsSection class="settings-compact-group" padded>
      <SettingsBackfillTask :config="CLIP_EMBEDDING_BACKFILL"/>
    </SettingsSection>
    <SettingsSection class="settings-compact-group" padded>
      <SettingsDetectFaces/>
    </SettingsSection>

    <SettingsGroupLabel :title="t('settingsLayout.maintenance_images')" icon="image-multiple-outline" accent/>
    <SettingsGenerateVideoImages/>
    <SettingsTagImageAiUpscale/>

    <SettingsGroupLabel :title="t('settingsLayout.maintenance_cleanup')" icon="delete-sweep-outline" accent/>
    <SettingsSection class="settings-compact-group" padded>
      <SettingsClearGeneratedImages/>
    </SettingsSection>
    <SettingsSection class="settings-compact-group" padded>
      <SettingsLibraryReset/>
    </SettingsSection>
  </SettingsList>
</template>

<script setup lang="ts">
import {defineAsyncComponent} from 'vue'
import {useI18n} from 'vue-i18n'
import SettingsList from '@/components/ui/SettingsList.vue'
import SettingsSection from '@/components/ui/SettingsSection.vue'
import SettingsSwitch from '@/components/ui/SettingsSwitch.vue'
import SettingsGroupLabel from '@/components/settings/SettingsGroupLabel.vue'
import {
  CLIP_EMBEDDING_BACKFILL,
  FINGERPRINT_BACKFILL,
  MEDIA_CREATED_BACKFILL,
  VIDEO_CODEC_BACKFILL,
  VISUAL_HASH_BACKFILL,
} from '@/composable/useSettingsBackfillStream'

const SettingsLibraryHealthGuide = defineAsyncComponent(() => import('./SettingsLibraryHealthGuide.vue'))
const SettingsGenerateVideoImages = defineAsyncComponent(() => import('./SettingsGenerateVideoImages.vue'))
const SettingsBackfillTask = defineAsyncComponent(() => import('./SettingsBackfillTask.vue'))
const SettingsDetectFaces = defineAsyncComponent(() => import('./SettingsDetectFaces.vue'))
const SettingsTagImageAiUpscale = defineAsyncComponent(() => import('./SettingsTagImageAiUpscale.vue'))
const SettingsClearGeneratedImages = defineAsyncComponent(() => import('./SettingsClearGeneratedImages.vue'))
const SettingsLibraryReset = defineAsyncComponent(() => import('./SettingsLibraryReset.vue'))

const {t} = useI18n()
</script>
