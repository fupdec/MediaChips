<template>
  <section class="copy-discovery" :class="{'copy-discovery--compact': compact, 'copy-discovery--minimal': minimal}" data-testid="copy-discovery"
    @mouseover="onHintOver" @mouseleave="hideHint" @focusin="onHintFocus" @focusout="hideHint" @click="onHintClick" @scroll.capture="hideHint" @keydown.esc="hideHint">
    <h3 v-if="showHeading" class="text-subtitle-2 mb-2">{{ t('copyDiscovery.title') }}</h3>
    <p v-if="showHeading" class="text-caption mb-3">{{ t('copyDiscovery.hint') }}</p>
    <div class="copy-discovery__input">
      <div class="copy-discovery__toolbar">
        <label class="copy-discovery__label" :class="{'copy-discovery__sr': minimal}" :for="pathsId">{{ t('copyDiscovery.folders') }}</label>
        <div class="copy-discovery__tools">
          <v-menu v-if="loadingSources || sourceItems.length" v-model="sourcesOpen" content-class="media-detail-select-menu" :close-on-content-click="false" location="bottom end" :offset="4" max-width="360">
            <template #activator="{props: menuProps}">
              <v-btn v-bind="menuProps" class="copy-discovery__tool" size="small" rounded="lg" variant="text"
                prepend-icon="mdi-bookmark-multiple-outline" append-icon="mdi-chevron-down" :disabled="pending || !sourceItems.length" :loading="loadingSources && !sourceItems.length">
                {{ t('copyDiscovery.saved_sources') }}
              </v-btn>
            </template>
            <v-sheet class="copy-discovery__sources">
              <v-text-field v-if="sourceItems.length > 7" v-model="sourceSearch" class="copy-discovery__source-search"
                :placeholder="t('common.search')" :aria-label="t('common.search')" prepend-inner-icon="mdi-magnify"
                variant="outlined" density="compact" rounded="lg" single-line hide-details clearable />
              <v-list density="compact" slim max-height="260" class="overflow-y-auto">
                <v-list-item v-for="item in visibleSources" :key="item.id" :title="item.title" :subtitle="sourceSubtitle(item)"
                  :prepend-icon="sourceIcon(item)" @click="insertSource(item)">
                  <template #append>
                    <v-btn icon="mdi-folder-open-outline" size="x-small" variant="text" class="ml-2"
                      :title="t('copyDiscovery.browse_source', {name: item.title})" :aria-label="t('copyDiscovery.browse_source', {name: item.title})"
                      @click.stop="openBrowser(item)" @keydown.enter.stop @keydown.space.stop />
                  </template>
                </v-list-item>
                <v-list-item v-if="!visibleSources.length" :title="t('common.no_results')" disabled />
              </v-list>
            </v-sheet>
          </v-menu>
          <v-btn class="copy-discovery__tool" size="small" rounded="lg" :disabled="pending" variant="text" prepend-icon="mdi-folder-plus-outline" @click="openBrowser()">
            {{ t('settings_labels.database.select_folder') }}
          </v-btn>
        </div>
      </div>
      <DialogBrowseFolder v-if="browserOpen" v-model="browserOpen" :initial-path="browserPath"
        :directory-loader="browserLoader" :path-titles="browserTitles" @confirm="insertBrowsedFolders" />
      <v-textarea :id="pathsId" v-model="rootsText" class="copy-discovery__paths"
        :placeholder="t('copyDiscovery.folders_placeholder')" :aria-describedby="hintId"
        :rows="compact || minimal ? 2 : 3" :max-rows="10" auto-grow variant="plain" density="compact"
        hide-details :disabled="pending" />
      <div class="copy-discovery__actions">
        <p :id="hintId" class="copy-discovery__hint" :class="{'copy-discovery__sr': minimal}">{{ t('copyDiscovery.folders_hint') }}</p>
        <v-btn class="copy-discovery__start" size="small" variant="flat" color="primary" rounded="lg" prepend-icon="mdi-folder-search-outline"
          :disabled="!rootsText.trim() || pending" :loading="pending"
          :title="minimal ? t('copyDiscovery.start') : undefined" @click="start">
          {{ minimal ? t('copyDiscovery.find_copies') : t('copyDiscovery.start') }}
        </v-btn>
      </div>
    </div>
    <v-alert v-if="error" type="error" variant="tonal" density="compact" class="mb-3" role="alert">{{ error }}</v-alert>
    <div v-if="collapseHistory && jobs.length" class="copy-discovery__summary" data-testid="copy-discovery-summary">
      <div class="copy-discovery__stats" role="status" :aria-label="t('copyDiscovery.progress', totals)">
        <template v-for="stat in summaryStats" :key="stat.key">
          <div v-if="stat.key === 'total' || stat.value" class="copy-discovery__stat"
            :class="['copy-discovery__stat--' + stat.key, {'copy-discovery__stat--alert': stat.key === 'failed' && stat.value > 0}]">
            <strong>{{ stat.value }}</strong>
            <span class="copy-discovery__stat-label">{{ t('copyDiscovery.stats.' + stat.key).toLowerCase() }}</span>
          </div>
        </template>
      </div>
      <div class="copy-discovery__summary-footer">
        <div class="copy-discovery__chips">
          <template v-for="state in reviewStates" :key="state">
            <span v-if="totals[state]" :data-copy-hint="minimal ? t('copyDiscovery.items.' + state) : undefined"
              :title="minimal ? undefined : t('copyDiscovery.items.' + state)"
              class="copy-discovery__chip copy-discovery__review" :class="'copy-discovery__review--' + state">
              <strong>{{ totals[state] }}</strong>
              <span>{{ t('copyDiscovery.compact.' + reviewLabels[state]).toLowerCase() }}</span>
            </span>
          </template>
        </div>
        <span v-if="jobs.some(job => !active(job))" v-tooltip:top="t('copyDiscovery.clear_history')" class="copy-discovery__icon-action">
          <v-btn icon="mdi-delete-outline" size="small" variant="text" :disabled="pending"
            :aria-label="t('copyDiscovery.clear_history')" data-testid="copy-discovery-clear-history" @click="clearHistory" />
        </span>
      </div>
    </div>
    <component v-for="group in jobGroups" :key="group.id" :is="group.history ? 'details' : 'div'" class="copy-discovery__group">
      <summary v-if="group.history" class="copy-discovery__history-toggle">
        <v-icon size="18" aria-hidden="true" class="copy-discovery__chevron">mdi-chevron-right</v-icon>
        <v-icon size="18" aria-hidden="true">mdi-history</v-icon>
        <span>{{ t('copyDiscovery.history', {count: group.jobs.length}) }}</span>
      </summary>
      <MediaCopyDiscoveryJobList
        :jobs="group.jobs"
        :history="group.history"
        :max-height="minimal ? 560 : 320"
        :history-label="group.history ? t('copyDiscovery.history', {count: group.jobs.length}) : undefined"
        v-slot="{job}"
      >
        <div class="copy-discovery__job" :class="['copy-discovery__job--' + job.state, {'copy-discovery__job--collapsed': minimal && group.history && !jobExpanded(job, group.jobs)}]">
          <div class="copy-discovery__job-head">
            <button v-if="minimal && group.history" type="button" class="copy-discovery__job-toggle"
              :aria-expanded="jobExpanded(job, group.jobs)" :aria-label="job.roots.map(root => root.key).join(' · ')"
              @click="toggleJob(job, group.jobs)">
              <v-icon size="18" aria-hidden="true">{{ jobExpanded(job, group.jobs) ? 'mdi-chevron-down' : 'mdi-chevron-right' }}</v-icon>
            </button>
            <SettingsInfoHint v-if="minimal" v-slot="{props: tooltipProps}" :text="jobDescription(job)">
              <span v-bind="tooltipProps" class="copy-discovery__job-icon" tabindex="0" role="img" :aria-label="jobDescription(job).join('. ')">
                <v-progress-circular v-if="running(job)" indeterminate size="18" width="2" />
                <v-icon v-else size="18" :icon="stateIcon(job.state)" />
              </span>
            </SettingsInfoHint>
            <span v-else class="copy-discovery__job-icon" aria-hidden="true">
              <v-progress-circular v-if="running(job)" indeterminate size="18" width="2" />
              <v-icon v-else size="18" :icon="stateIcon(job.state)" />
            </span>
            <div v-if="minimal" class="copy-discovery__job-title">
              <div class="copy-discovery__roots" :class="{'copy-discovery__roots--toggle': group.history}"
                @click="group.history && toggleJob(job, group.jobs)">
                <span :title="job.roots.map(root => root.key).join('\n')">{{ job.roots.length > 2 ? job.roots[0].key : job.roots.map(root => root.key).join(' · ') }}</span>
                <small v-if="job.roots.length > 2" class="copy-discovery__more" :title="job.roots.map(root => root.key).join('\n')">+{{ job.roots.length - 1 }}</small>
              </div>
              <strong v-if="job.state !== 'completed'" class="copy-discovery__job-state">{{ t('copyDiscovery.states.' + job.state) }}</strong>
            </div>
            <div v-else class="copy-discovery__job-title">
              <strong>{{ t('copyDiscovery.states.' + job.state) }}</strong>
              <div class="copy-discovery__job-meta">
                <span v-for="trigger in job.triggers || []" :key="trigger" class="copy-discovery__tag">{{ t('copyDiscovery.triggers.' + trigger) }}</span>
                <span class="copy-discovery__tag copy-discovery__tag--mono">{{ job.method === 'sha256' ? 'SHA-256' : 'oshash' }}</span>
              </div>
            </div>
            <div v-if="minimal" class="copy-discovery__chips" role="status" :aria-label="t('copyDiscovery.progress', jobStats(job))">
              <span class="copy-discovery__chip">
                <strong>{{ job.total }}</strong> {{ t('copyDiscovery.stats.total').toLowerCase() }}
              </span>
              <span v-for="stat in jobChips(job).filter(item => item.value)" :key="stat.key"
                class="copy-discovery__chip" :class="'copy-discovery__chip--' + stat.key">
                <strong>{{ stat.value }}</strong> {{ t('copyDiscovery.stats.' + stat.key).toLowerCase() }}
              </span>
            </div>
            <div v-if="minimal" class="copy-discovery__job-actions">
              <span v-if="active(job)" v-tooltip:top="t(job.state === 'paused' ? 'copyDiscovery.resume' : 'copyDiscovery.pause')" class="copy-discovery__icon-action">
                <v-btn :icon="job.state === 'paused' ? 'mdi-play' : 'mdi-pause'" size="small" variant="tonal" color="primary" rounded="lg" :disabled="pending"
                  :aria-label="t(job.state === 'paused' ? 'copyDiscovery.resume' : 'copyDiscovery.pause')"
                  @click="run(() => job.state === 'paused' ? api.resume(job.id) : api.pause(job.id))" />
              </span>
              <span v-if="active(job)" v-tooltip:top="t('copyDiscovery.cancel')" class="copy-discovery__icon-action">
                <v-btn icon="mdi-stop" size="small" variant="text" color="error" rounded="lg" :disabled="pending"
                  :aria-label="t('copyDiscovery.cancel')" @click="run(() => api.cancel(job.id))" />
              </span>
              <span v-else-if="job.state !== 'completed' || job.counts.failed" v-tooltip:top="t('copyDiscovery.retry')" class="copy-discovery__icon-action">
                <v-btn icon="mdi-refresh" size="small" variant="text" rounded="lg" :disabled="pending"
                  :aria-label="t('copyDiscovery.retry')" @click="run(() => api.retry(job.id))" />
              </span>
            </div>
            <div v-else class="copy-discovery__job-actions">
              <v-btn v-if="active(job)" size="small" variant="tonal" color="primary" rounded="lg" :disabled="pending"
                :prepend-icon="job.state === 'paused' ? 'mdi-play' : 'mdi-pause'"
                @click="run(() => job.state === 'paused' ? api.resume(job.id) : api.pause(job.id))">
                {{ t(job.state === 'paused' ? 'copyDiscovery.resume' : 'copyDiscovery.pause') }}
              </v-btn>
              <v-btn v-if="active(job)" size="small" variant="text" color="error" rounded="lg" :disabled="pending" prepend-icon="mdi-stop" @click="run(() => api.cancel(job.id))">{{ t('copyDiscovery.cancel') }}</v-btn>
              <v-btn v-else-if="job.state !== 'completed' || job.counts.failed" size="small" variant="tonal" rounded="lg" :disabled="pending" prepend-icon="mdi-refresh" @click="run(() => api.retry(job.id))">{{ t('copyDiscovery.retry') }}</v-btn>
            </div>
          </div>
          <div v-if="!minimal" class="copy-discovery__roots">
            <v-icon size="14" aria-hidden="true">mdi-folder-outline</v-icon>
            <span :title="job.roots.map(root => root.key).join('\n')">{{ job.roots.map(root => root.key).join(' · ') }}</span>
          </div>
          <div v-if="!minimal || active(job)" class="copy-discovery__bar" role="progressbar" :aria-valuenow="job.total - jobStats(job).pending" aria-valuemin="0" :aria-valuemax="job.total">
            <span v-for="segment in jobSegments(job)" :key="segment.key" :class="'copy-discovery__bar--' + segment.key" :style="{width: segment.width}" />
          </div>
          <div v-if="!minimal" class="copy-discovery__chips" role="status" :aria-label="t('copyDiscovery.progress', jobStats(job))">
            <span class="copy-discovery__chip"><strong>{{ job.total }}</strong> {{ t('copyDiscovery.stats.total').toLowerCase() }}</span>
            <span v-for="stat in jobChips(job)" :key="stat.key" class="copy-discovery__chip" :class="['copy-discovery__chip--' + stat.key, {'copy-discovery__chip--zero': !stat.value}]">
              <i aria-hidden="true" /><strong>{{ stat.value }}</strong> {{ t('copyDiscovery.stats.' + stat.key).toLowerCase() }}
            </span>
          </div>
          <p v-if="job.error" class="text-caption text-error">{{ message(job.error) }}</p>
          <div v-if="jobSuggestion(job)" class="copy-discovery__proposed">
            <p v-if="!minimal" class="text-caption">{{ t('sourceMapping.suggestion_hint') }}</p>
            <p class="text-caption copy-discovery__decision">{{ aliasLabel(jobSuggestion(job)!.left) }} ↔ {{ aliasLabel(jobSuggestion(job)!.right) }} · {{ t('sourceMapping.suggestion_match', {count: jobSuggestion(job)!.matchCount, overlap: Math.round(jobSuggestion(job)!.overlap * 100)}) }}
              <SettingsInfoHint v-if="minimal" :text="t('sourceMapping.suggestion_hint')" />
            </p>
            <div class="copy-discovery__job-actions">
              <v-btn size="small" variant="flat" color="primary" rounded="lg" :disabled="pending || active(job)" @click="mapSuggestion(job, jobSuggestion(job)!)">{{ t('sourceMapping.confirm') }}</v-btn>
              <v-btn v-if="mapping" size="small" variant="tonal" color="error" rounded="lg" prepend-icon="mdi-stop" @click="stopMapping">{{ t('common.stop') }}</v-btn>
              <v-btn size="small" variant="text" rounded="lg" :disabled="pending" @click="dismissSuggestion(jobSuggestion(job)!.id)">{{ t('sourceMapping.suggestion_dismiss') }}</v-btn>
            </div>
          </div>
          <details v-if="minimal && job.counts.relink" class="copy-discovery__proposed copy-discovery__relinks" open>
            <summary class="copy-discovery__decision">
              <v-icon size="16" aria-hidden="true" class="copy-discovery__chevron">mdi-chevron-right</v-icon>
              <span>{{ t('copyDiscovery.compact.moved') }}</span>
              <span class="copy-discovery__count">{{ job.counts.relink }}</span>
              <SettingsInfoHint :text="t('copyDiscovery.relink_hint', {count: job.counts.relink})" />
            </summary>
            <div class="copy-discovery__relink-list">
              <div v-for="item in job.items.filter(row => row.state === 'relink')" :key="item.id" class="copy-discovery__relink-row">
                <div class="copy-discovery__relink-paths" tabindex="0" role="group"
                  :data-copy-hint="t('copyDiscovery.relink_paths', {oldPath: formatDisplayPath(item.candidates?.[0]?.path), newPath: formatDisplayPath(item.path)})"
                  :aria-label="t('copyDiscovery.relink_paths', {oldPath: formatDisplayPath(item.candidates?.[0]?.path), newPath: formatDisplayPath(item.path)})">
                  <span class="copy-discovery__location copy-discovery__filename--old">
                    <span class="copy-discovery__filename">{{ fileName(formatDisplayPath(item.candidates?.[0]?.path || '')) || '—' }}</span>
                    <span class="copy-discovery__location-folder"><bdi>{{ parentPath(formatDisplayPath(item.candidates?.[0]?.path || '')) }}</bdi></span>
                  </span>
                  <v-icon size="16" aria-hidden="true">mdi-arrow-right</v-icon>
                  <span class="copy-discovery__location">
                    <span class="copy-discovery__filename">{{ fileName(formatDisplayPath(item.path)) }}</span>
                    <span class="copy-discovery__location-folder"><bdi>{{ parentPath(formatDisplayPath(item.path)) }}</bdi></span>
                  </span>
                </div>
                <div class="copy-discovery__relink-actions">
                  <v-btn class="copy-discovery__row-action" size="x-small" variant="tonal" color="primary" rounded="lg"
                    :disabled="pending || active(job)" :aria-label="t('copyDiscovery.relink_confirm')"
                    @click="run(() => api.confirmRelink(job.id, item.id))">{{ t('copyDiscovery.compact.relink') }}</v-btn>
                  <span :data-copy-hint="t('copyDiscovery.relink_skip')" class="copy-discovery__icon-action">
                    <v-btn icon="mdi-close" size="x-small" variant="text" rounded="lg"
                      :disabled="pending || active(job)" :aria-label="t('copyDiscovery.relink_skip')"
                      @click="run(() => api.skipRelink(job.id, [item.id]))" />
                  </span>
                </div>
              </div>
            </div>
          </details>
          <div v-else-if="job.counts.relink" class="copy-discovery__proposed">
            <p class="text-caption">{{ t('copyDiscovery.relink_hint', {count: job.counts.relink}) }}</p>
            <div v-for="item in job.items.filter(row => row.state === 'relink')" :key="item.id" class="copy-discovery__job-actions">
              <span class="text-caption">{{ t('copyDiscovery.relink_paths', {oldPath: formatDisplayPath(item.candidates?.[0]?.path), newPath: formatDisplayPath(item.path)}) }}</span>
              <v-btn size="small" variant="flat" color="primary" rounded="lg" :disabled="pending || active(job)" @click="run(() => api.confirmRelink(job.id, item.id))">{{ t('copyDiscovery.relink_confirm') }}</v-btn>
              <v-btn size="small" variant="text" rounded="lg" :disabled="pending || active(job)" @click="run(() => api.skipRelink(job.id, [item.id]))">{{ t('copyDiscovery.relink_skip') }}</v-btn>
            </div>
          </div>
          <div v-if="job.counts.proposed" class="copy-discovery__proposed" :class="{'copy-discovery__proposed--inline': minimal}">
            <div v-if="minimal" class="copy-discovery__decision">
              <span>{{ t('copyDiscovery.compact.matches') }}</span>
              <span class="copy-discovery__count">{{ job.counts.proposed }}</span>
              <SettingsInfoHint :text="t('copyDiscovery.proposed_hint', {count: job.counts.proposed})" />
            </div>
            <p v-else class="text-caption">{{ t('copyDiscovery.proposed_hint', {count: job.counts.proposed}) }}</p>
            <div class="copy-discovery__job-actions">
              <v-btn size="small" variant="flat" color="primary" rounded="lg" :disabled="pending || active(job)" @click="run(() => api.acceptProposed(job.id))">{{ t('copyDiscovery.accept_all') }}</v-btn>
              <v-btn size="small" variant="tonal" rounded="lg" :disabled="pending || active(job) || !selectedProposed(job).length" @click="run(() => api.acceptProposed(job.id, selectedProposed(job)))">{{ t('copyDiscovery.accept_selected') }}</v-btn>
              <v-btn size="small" variant="text" rounded="lg" :disabled="pending || active(job)" @click="run(() => api.skipProposed(job.id, selectedProposed(job).length ? selectedProposed(job) : undefined))">{{ t('copyDiscovery.skip_proposed') }}</v-btn>
            </div>
          </div>
          <details v-if="showResults && job.items.length">
            <summary class="text-caption">{{ t('copyDiscovery.results') }}<span v-if="minimal" class="copy-discovery__count ml-2">{{ job.items.length }}</span></summary>
            <ul class="copy-discovery__results">
              <template v-for="item in job.items" :key="item.id">
                <li v-if="minimal" class="copy-discovery__result">
                  <v-checkbox v-if="item.state === 'proposed'" :model-value="selectedProposed(job).includes(item.id)" density="compact" hide-details
                    :aria-label="formatDisplayPath(item.path)" @update:model-value="toggleProposed(job.id, item.id)" />
                  <span class="copy-discovery__path copy-discovery__file" :data-copy-hint="item.path">
                    <span v-if="parentFolder(formatDisplayPath(item.path))" class="copy-discovery__folder" aria-hidden="true">{{ parentFolder(formatDisplayPath(item.path)) }}/</span>
                    <span class="copy-discovery__filename">{{ fileName(formatDisplayPath(item.path)) }}</span>
                  </span>
                  <template v-if="item.state === 'ambiguous'">
                    <v-menu location="bottom end" max-width="420" max-height="320">
                      <template #activator="{props: menuProps}">
                        <v-btn v-bind="menuProps" class="copy-discovery__candidates" size="x-small" variant="tonal" rounded="lg"
                          :disabled="pending || active(job)" :title="t('copyDiscovery.items.ambiguous')"
                          :aria-label="t('copyDiscovery.items.ambiguous') + ': ' + item.candidateIds.length"
                          data-testid="copy-discovery-candidates">
                          {{ t('copyDiscovery.compact.choose') }} ({{ item.candidateIds.length }})
                          <v-icon size="14" end aria-hidden="true">mdi-chevron-down</v-icon>
                        </v-btn>
                      </template>
                    <v-list density="compact">
                      <v-list-item v-for="id in item.candidateIds" :key="id"
                        :title="item.candidates?.find(card => card.id === id)?.name || '#' + id"
                        :subtitle="formatDisplayPath(item.candidates?.find(card => card.id === id)?.path)"
                        :aria-label="t('copyDiscovery.choose', {name: item.candidates?.find(card => card.id === id)?.name || '#' + id})"
                        :disabled="pending || active(job)" prepend-icon="mdi-link-variant"
                        @click="run(() => api.choose(job.id, item.id, id))" />
                    </v-list>
                    </v-menu>
                  </template>
                  <span v-if="item.state !== 'ambiguous' || item.error" class="copy-discovery__result-status" :class="{'text-error': item.state === 'failed' || !!item.error}"
                    tabindex="0" :data-copy-hint="itemDescription(item)" :aria-label="itemDescription(item)">
                    {{ t('copyDiscovery.compact.items.' + item.state) }}
                  </span>
                  <span v-if="item.state === 'attached'" :data-copy-hint="t('copyDiscovery.undo')" class="copy-discovery__icon-action">
                    <v-btn icon="mdi-link-variant-off" size="x-small" variant="text" :disabled="pending" :aria-label="t('copyDiscovery.undo')" @click="run(() => api.undo(job.id, item.id))" />
                  </span>
                </li>
                <li v-else>
                  <v-checkbox v-if="item.state === 'proposed'" :model-value="selectedProposed(job).includes(item.id)" density="compact" hide-details @update:model-value="toggleProposed(job.id, item.id)" />
                  <span class="copy-discovery__path" :title="formatDisplayPath(item.path)">{{ formatDisplayPath(item.path) }}</span>
                  <span class="text-caption">{{ t('copyDiscovery.items.' + item.state) }}<template v-if="item.mediaId"> · #{{ item.mediaId }}</template></span>
                  <template v-if="item.state === 'ambiguous'">
                    <v-btn v-for="id in item.candidateIds" :key="id" size="x-small" variant="text" :disabled="pending || active(job)" :title="formatDisplayPath(item.candidates?.find(card => card.id === id)?.path)" @click="run(() => api.choose(job.id, item.id, id))">{{ t('copyDiscovery.choose', {name: item.candidates?.find(card => card.id === id)?.name || '#' + id}) }}</v-btn>
                  </template>
                  <span v-if="item.error" class="text-caption text-error">{{ message(item.error) }}</span>
                  <v-btn v-if="item.state === 'attached'" size="x-small" variant="text" :disabled="pending" @click="run(() => api.undo(job.id, item.id))">{{ t('copyDiscovery.undo') }}</v-btn>
                </li>
              </template>
            </ul>
            <div v-if="minimal && job.truncated" class="copy-discovery__decision">
              <span>{{ job.items.length }} / {{ job.total }}</span>
              <SettingsInfoHint :text="t('copyDiscovery.truncated')" />
            </div>
            <p v-else-if="job.truncated" class="text-caption">{{ t('copyDiscovery.truncated') }}</p>
          </details>
        </div>
      </MediaCopyDiscoveryJobList>
    </component>
    <v-tooltip v-if="minimal" v-model="hintOpen" :target="hintTarget" :eager="false" location="top" max-width="360"
      :open-on-hover="false" :open-on-focus="false" :open-on-click="false">
      <span class="copy-discovery__tooltip">{{ hintText }}</span>
    </v-tooltip>
  </section>
</template>

<script setup lang="ts">
import {formatDisplayPath} from '@/utils/displayPath'
import {computed, ref, shallowRef, onMounted, onBeforeUnmount, watch, useId} from 'vue'
import {useI18n} from 'vue-i18n'
import {useAppStore} from '@/stores/app'
import {useWatcherStore} from '@/stores/watcher'
import {apiClient} from '@/services/apiClient'
import {sourceCatalogApi} from '@/services/typedApi/sourceCatalog'
import type {NasConnection} from '@shared/nas'
import {cloudMediaPath, parseCloudMediaPath, type CloudAccount, type CloudProvider} from '@shared/cloudAccounts'
import {nasMediaPath} from '@shared/remoteMedia'
import DialogBrowseFolder from '@/components/dialogs/DialogBrowseFolder.vue'
import MediaCopyDiscoveryJobList from './MediaCopyDiscoveryJobList.vue'
import SettingsInfoHint from '@/components/settings/SettingsInfoHint.vue'
import {listNasDirectory, nasBrowserPath, nasRelativePath} from '@/services/nasBrowse'
import {driveBrowserRoot, driveFileIdFromPath, listDriveDirectory} from '@/services/driveBrowse'
import {listCloudFolders} from '@/services/cloudFolderBrowse'
import type {BrowseDirectoryLoader} from '@/services/typedApi/browse'
import type {DriveStatus} from '@shared/cloudDrive'
import {copyDiscoveryApi as api} from '@/services/typedApi/copyDiscovery'
import type {CopyDiscoveryJob, CopyDiscoveryInput, CopyDiscoveryItem} from '@shared/copyDiscovery'
import type {SourceRootSuggestion, StorageAliasInput} from '@shared/sourceRootMapping'
const props = withDefaults(defineProps<{mediaId?: number; compact?: boolean; showHeading?: boolean; showResults?: boolean; collapseHistory?: boolean; minimal?: boolean}>(), {
  showHeading: true,
  showResults: true,
  collapseHistory: false,
  minimal: false,
})
const emit = defineEmits<{changed: []; mappingChanged: []; active: [boolean]}>()
const {t, te} = useI18n()
const app = useAppStore()
const pathsId = useId()
const hintId = useId()
const rootsText = ref('')
type Root = CopyDiscoveryInput['roots'][number]
const rootId = (root: Root) => JSON.stringify([root.connectionId ?? null, root.key])
const sourceItem = (title: string, root: Root, connection?: NasConnection | CloudAccount) =>
  ({id: rootId(root), title, root, connection})
type SourceItem = ReturnType<typeof sourceItem>
function sourceIcon(item: SourceItem) {
  if (!item.root.connectionId) return 'mdi-folder-outline'
  if (item.root.connectionId === 'google-drive') return 'mdi-google-drive'
  if (item.connection && 'provider' in item.connection) return 'mdi-cloud-outline'
  return 'mdi-nas'
}
function sourceSubtitle(item: SourceItem) {
  if (!item.root.connectionId) return item.root.key !== item.title ? item.root.key : undefined
  if (item.root.key && item.root.key !== 'root') return item.root.key
  return undefined
}
const watcher = useWatcherStore()
const remoteSources = ref<ReturnType<typeof sourceItem>[]>([])
const sourcesOpen = ref(false)
const sourceSearch = ref<string | null>('')
const loadingSources = ref(false)
const sourceItems = computed(() => [
  ...watcher.folders.map(folder => sourceItem(folder.name || folder.path, {key: folder.path, excluded: folder.excludedPaths})),
  ...remoteSources.value,
])

const visibleSources = computed(() => {
  const query = sourceSearch.value?.trim().toLowerCase()
  if (!query) return sourceItems.value
  return sourceItems.value.filter(item => `${item.title}\n${item.root.key}`.toLowerCase().includes(query))
})
watch(sourcesOpen, open => { if (open) sourceSearch.value = '' })
const browserOpen = ref(false)
const browserPath = ref('')
const browserLoader = ref<BrowseDirectoryLoader>()
const browserTitles = ref<Record<string, string>>({})
let pathFromBrowser = (path: string) => path

function appendPaths(paths: string[]) {
  const existing = new Set(rootsText.value.split('\n').map(line => line.trim()))
  const additions = [...new Set(paths)].filter(path => !existing.has(path))
  if (!additions.length) return
  const separator = rootsText.value && !rootsText.value.endsWith('\n') ? '\n' : ''
  rootsText.value += separator + additions.join('\n')
}

function sourcePath(root: Root, provider?: CloudProvider) {
  if (!root.connectionId) return root.key
  if (root.connectionId === 'google-drive') return `gdrive://${root.key}`
  return provider ? cloudMediaPath(provider, root.connectionId, root.key) : nasMediaPath(root.connectionId, root.key)
}

function insertSource(source: SourceItem) {
  sourcesOpen.value = false
  appendPaths([sourcePath(source.root, source.connection && 'provider' in source.connection ? source.connection.provider : undefined)])
}

function openBrowser(source?: SourceItem) {
  sourcesOpen.value = false
  const connection = source?.connection
  const key = source?.root.key ?? ''
  browserPath.value = key
  browserLoader.value = undefined
  pathFromBrowser = path => path
  if (connection && 'provider' in connection) {
    const root = '/' + connection.name.replaceAll('/', '／')
    const folderKey = (path: string) => path === root ? 'root' : decodeURIComponent(path.slice(path.lastIndexOf('/') + 1))
    browserPath.value = key === 'root' ? root : `${root}/${encodeURIComponent(key)}`
    browserLoader.value = input => listCloudFolders(connection.id, root, input)
    pathFromBrowser = path => cloudMediaPath(connection.provider, connection.id, folderKey(path))
  } else if (connection) {
    browserPath.value = nasBrowserPath(connection.root, key)
    browserLoader.value = input => listNasDirectory(connection, input)
    pathFromBrowser = path => nasMediaPath(connection.id, nasRelativePath(connection.root, path))
  } else if (source?.root.connectionId === 'google-drive') {
    browserPath.value = key === 'root' ? driveBrowserRoot : `${driveBrowserRoot}/${key}`
    browserLoader.value = listDriveDirectory
    pathFromBrowser = path => `gdrive://${driveFileIdFromPath(path)}`
  }
  browserTitles.value = source && browserPath.value ? {[browserPath.value]: source.title} : {}
  const loadDirectory = browserLoader.value
  if (loadDirectory) {
    const titles = browserTitles.value
    browserLoader.value = async input => {
      const result = await loadDirectory(input)
      for (const entry of result.entries) titles[entry.path] = entry.name
      return result
    }
  }
  browserOpen.value = true
}

function insertBrowsedFolders(paths: string[]) {
  appendPaths(paths.map(pathFromBrowser))
}

async function loadSources() {
  loadingSources.value = true
  const current = generation
  const [nas, cloud, drive, catalog] = await Promise.allSettled([
    apiClient.get<NasConnection[]>('/api/nas/connections'),
    apiClient.get<CloudAccount[]>('/api/cloud-accounts'),
    apiClient.get<DriveStatus>('/api/drive/status'),
    sourceCatalogApi.roots(),
  ])
  if (current !== generation || stopped) return

  const connections = [
    ...(nas.status === 'fulfilled' ? nas.value.data.map(item => ({id: item.id, name: item.name, key: '', connection: item})) : []),
    ...(cloud.status === 'fulfilled' ? cloud.value.data.filter(item => item.authenticated)
      .map(item => ({id: item.id, name: item.name, key: 'root', connection: item})) : []),
    ...(drive.status === 'fulfilled' && drive.value.data.authenticated
      ? [{id: 'google-drive', name: t('drive.title'), key: 'root', connection: undefined}] : []),
  ]
  const folders = catalog.status === 'fulfilled' ? catalog.value.data : []
  remoteSources.value = connections.flatMap(({id, name, key, connection}) => [
    sourceItem(name, {connectionId: id, key}, connection),
    ...folders.filter(folder => folder.connectionId === id && folder.rootKey !== key)
      .map(folder => sourceItem(`${name} · ${folder.name || folder.rootKey}`, {connectionId: id, key: folder.rootKey}, connection)),
  ])
  loadingSources.value = false
}
const jobs = ref<CopyDiscoveryJob[]>([])
const suggestions = ref<SourceRootSuggestion[]>([])
const proposedSelection = ref<Record<string, string[]>>({})
const error = ref('')
const pending = ref(false)
const mapping = ref(false)
let mappingAbort: AbortController | null = null
const aliasLabel = (alias: StorageAliasInput) => alias.kind === 'local' ? alias.rootKey : `${alias.kind}: ${alias.rootKey || '/'}`
const selectedProposed = (job: CopyDiscoveryJob) => proposedSelection.value[job.id] || []
function toggleProposed(jobId: string, itemId: string) {
  const current = new Set(proposedSelection.value[jobId] || [])
  if (current.has(itemId)) current.delete(itemId)
  else current.add(itemId)
  proposedSelection.value = {...proposedSelection.value, [jobId]: [...current]}
}
function jobSuggestion(job: CopyDiscoveryJob) {
  return suggestions.value.find(suggestion => job.roots.some(root =>
    [suggestion.left, suggestion.right].some(alias => alias.rootKey === root.key || (!alias.rootKey && root.connectionId === alias.connectionId))))
}
let generation = 0
let stopped = false
let timer: ReturnType<typeof setTimeout> | undefined
const active = (job: CopyDiscoveryJob) => ['queued', 'discovering', 'verifying', 'paused'].includes(job.state)
const hasActiveJobs = computed(() => jobs.value.some(active))
const pollingDelay = () => jobs.value.some(job => active(job) && job.state !== 'paused') ? 2000 : 30000
const jobGroups = computed(() => props.collapseHistory
  ? [
    {id: 'current', history: false, jobs: jobs.value.filter(active)},
    {id: 'history', history: true, jobs: jobs.value.filter(job => !active(job))},
  ].filter(group => group.jobs.length)
  : [{id: 'all', history: false, jobs: jobs.value}])
watch(hasActiveJobs, value => emit('active', value), {immediate: true})
const reviewStates = ['relink', 'proposed', 'existing'] as const
const totals = computed(() => jobs.value.reduce((sum, job) => ({
  relink: sum.relink + (job.counts.relink || 0),
  proposed: sum.proposed + (job.counts.proposed || 0),
  existing: sum.existing + (job.counts.existing || 0),
  total: sum.total + job.total,
  attached: sum.attached + (job.counts.attached || 0),
  pending: sum.pending + (job.counts.candidate || 0) + (job.counts.checking || 0),
  ambiguous: sum.ambiguous + (job.counts.ambiguous || 0),
  failed: sum.failed + (job.counts.failed || 0),
}), {relink: 0, proposed: 0, existing: 0, total: 0, attached: 0, pending: 0, ambiguous: 0, failed: 0}))
const summaryStats = computed(() => [
  {key: 'total', value: totals.value.total, icon: 'mdi-file-outline'},
  {key: 'attached', value: totals.value.attached, icon: 'mdi-link-variant'},
  {key: 'pending', value: totals.value.pending, icon: 'mdi-clock-outline'},
  {key: 'ambiguous', value: totals.value.ambiguous, icon: 'mdi-call-split'},
  {key: 'failed', value: totals.value.failed, icon: 'mdi-alert-circle-outline'},
])
const running = (job: CopyDiscoveryJob) => job.state === 'discovering' || job.state === 'verifying'
const stateIcons: Record<string, string> = {
  paused: 'mdi-pause-circle-outline', queued: 'mdi-clock-outline', completed: 'mdi-check-circle-outline',
  cancelled: 'mdi-stop-circle-outline', failed: 'mdi-alert-circle-outline',
}
const stateIcon = (state: string) => stateIcons[state] || 'mdi-progress-clock'
const reviewLabels = {
  relink: 'moved',
  proposed: 'matches',
  existing: 'catalog',
} as const
const expandedJobs = ref<Record<string, boolean>>({})
function jobExpanded(job: CopyDiscoveryJob, group: CopyDiscoveryJob[]) {
  return expandedJobs.value[job.id] ?? group[0]?.id === job.id
}
function toggleJob(job: CopyDiscoveryJob, group: CopyDiscoveryJob[]) {
  expandedJobs.value = {...expandedJobs.value, [job.id]: !jobExpanded(job, group)}
}
watch(jobGroups, groups => {
  const history = groups.find(group => group.history)?.jobs || []
  const next = {...expandedJobs.value}
  let changed = false
  history.forEach((job, index) => {
    if (next[job.id] === undefined) {
      next[job.id] = index === 0
      changed = true
    }
  })
  if (changed) expandedJobs.value = next
}, {immediate: true})
const jobDescription = (job: CopyDiscoveryJob) => [
  t('copyDiscovery.states.' + job.state),
  ...(job.triggers || []).map(trigger => t('copyDiscovery.triggers.' + trigger)),
  job.method === 'sha256' ? 'SHA-256' : 'oshash',
]
const jobStats = (job: CopyDiscoveryJob) => ({
  total: job.total,
  attached: job.counts.attached || 0,
  pending: (job.counts.candidate || 0) + (job.counts.checking || 0),
  ambiguous: job.counts.ambiguous || 0,
  failed: job.counts.failed || 0,
})
const jobChips = (job: CopyDiscoveryJob) => {
  const stats = jobStats(job)
  return (['attached', 'pending', 'ambiguous', 'failed'] as const).map(key => ({key, value: stats[key]}))
}
const jobSegments = (job: CopyDiscoveryJob) => {
  const stats = jobStats(job)
  const total = Math.max(job.total, 1)
  const other = Math.max(job.total - stats.attached - stats.pending - stats.ambiguous - stats.failed, 0)
  return [
    {key: 'attached', value: stats.attached}, {key: 'other', value: other},
    {key: 'ambiguous', value: stats.ambiguous}, {key: 'failed', value: stats.failed},
  ].filter(segment => segment.value > 0).map(segment => ({key: segment.key, width: `${segment.value / total * 100}%`}))
}
const message = (code: string) => te('copyDiscovery.errors.' + code) ? t('copyDiscovery.errors.' + code) : t('copyDiscovery.errors.failed')
const fileName = (path: string) => path.split(/[\\/]/).filter(Boolean).pop() || path
const parentFolder = (path: string) => {
  const parts = path.split(/[\\/]/).filter(Boolean)
  return parts.length > 1 ? parts[parts.length - 2] : ''
}
const parentPath = (path: string) => {
  const index = Math.max(path.lastIndexOf('/'), path.lastIndexOf('\\'))
  return index > 0 ? path.slice(0, index) : ''
}
// One tooltip serves every row, including long result lists.
const hintOpen = ref(false)
const hintTarget = shallowRef<HTMLElement>()
const hintText = ref('')
function findHint(target: EventTarget | null) {
  return target instanceof Element ? target.closest<HTMLElement>('[data-copy-hint]') : null
}
function hideHint() {
  hintOpen.value = false
}
function showHint(target: HTMLElement) {
  hintTarget.value = target
  hintText.value = target.dataset.copyHint || ''
  hintOpen.value = !!hintText.value
}
function onHintOver(event: MouseEvent) {
  const target = findHint(event.target)
  if (!target) { hideHint(); return }
  if (target !== hintTarget.value || !hintOpen.value) showHint(target)
}
function onHintFocus(event: FocusEvent) {
  const target = findHint(event.target)
  if (target && event.target instanceof Element && event.target.matches(':focus-visible')) showHint(target)
}
function onHintClick(event: MouseEvent) {
  const target = findHint(event.target)
  if (target && !target.closest('.copy-discovery__icon-action')) showHint(target)
  else hideHint()
}
const itemDescription = (item: CopyDiscoveryItem) => [
  t('copyDiscovery.items.' + item.state) + (item.mediaId ? ' · #' + item.mediaId : ''),
  item.error ? message(item.error) : '',
].filter(Boolean).join('\n')
const showError = (err: unknown) => { error.value = message((err as {response?: {data?: {code?: string}}}).response?.data?.code || 'failed') }
async function load() {
  const current = generation
  try {
    const [result, matches] = await Promise.all([
      api.list(),
      apiClient.get<{suggestions: SourceRootSuggestion[]}>('/api/source-mapping/matches').catch(() => ({data: {suggestions: []}})),
    ])
    if (current !== generation || stopped) return
    const previous = JSON.stringify(jobs.value.map(job => job.counts.attached || 0))
    const completed = jobs.value.some(job => active(job) && result.data.some(next => next.id === job.id && !active(next)))
    if (completed) emit('mappingChanged')
    jobs.value = result.data.filter(job => props.mediaId ? job.mediaId === props.mediaId : true)
    suggestions.value = matches.data.suggestions
    if (previous !== JSON.stringify(jobs.value.map(job => job.counts.attached || 0))) emit('changed')
  } catch (err) { if (current === generation && !stopped) showError(err) }
  finally {
    if (current === generation && !stopped) timer = setTimeout(() => { void load() }, pollingDelay())
  }
}
async function clearHistory() {
  if (pending.value) return
  const current = ++generation
  clearTimeout(timer)
  pending.value = true; error.value = ''
  try {
    const result = await api.clearHistory()
    if (current !== generation || stopped) return
    jobs.value = result.data
  } catch (err) { if (current === generation && !stopped) showError(err) }
  finally {
    if (current === generation && !stopped) {
      pending.value = false
      void load()
    }
  }
}
async function run(action: () => ReturnType<typeof api.job>) {
  if (pending.value) return
  const current = ++generation
  clearTimeout(timer)
  pending.value = true; error.value = ''
  try {
    const result = await action()
    if (current !== generation || stopped) return
    jobs.value = [result.data, ...jobs.value.filter(job => job.id !== result.data.id)]
    emit('changed')
  } catch (err) { if (current === generation && !stopped) showError(err) }
  finally {
    if (current === generation && !stopped) {
      pending.value = false
      timer = setTimeout(() => { void load() }, pollingDelay())
    }
  }
}
function start() {
  void run(() => {
    const manualRoots: Root[] = rootsText.value.split('\n').map(value => value.trim()).filter(Boolean).map(key => {
      const nas = /^nas:\/\/([0-9a-f-]{36})\/(.*)$/i.exec(key)
      if (nas) return {connectionId: nas[1], key: nas[2].split('/').map(decodeURIComponent).join('/')}
      const cloud = parseCloudMediaPath(key)
      if (cloud) return {connectionId: cloud.connectionId, key: cloud.resourceKey}
      const dropbox = /^dropbox:\/\/([0-9a-f-]{36})\/(.*)$/i.exec(key)
      if (dropbox) {
        const folder = decodeURIComponent(dropbox[2])
        return {connectionId: dropbox[1], key: folder.startsWith('root/') ? folder.slice(4) : folder}
      }
      if (key.startsWith('gdrive://')) return {connectionId: 'google-drive', key: key.slice(9)}
      return {key, excluded: watcher.folders.find(folder => folder.path === key)?.excludedPaths}
    })
    const roots = [...new Map(manualRoots.map(root => [rootId(root), root])).values()]
    return api.create({roots, ...(props.mediaId ? {mediaId: props.mediaId} : {})})
  })
}
async function reloadMatches() {
  try {
    const result = await apiClient.get<{suggestions: SourceRootSuggestion[]}>('/api/source-mapping/matches')
    suggestions.value = result.data.suggestions
  } catch (err) { showError(err) }
}
defineExpose({reloadMatches})

async function dismissSuggestion(id: string) {
  if (pending.value) return
  pending.value = true; error.value = ''
  try {
    suggestions.value = (await apiClient.post<{suggestions: SourceRootSuggestion[]}>(`/api/source-mapping/matches/${id}/dismiss`)).data.suggestions
    emit('mappingChanged')
  }
  catch { error.value = t('sourceMapping.failed') }
  finally { pending.value = false }
}
function stopMapping() {
  mappingAbort?.abort()
}
async function mapSuggestion(job: CopyDiscoveryJob, suggestion: SourceRootSuggestion) {
  if (pending.value) return
  mappingAbort = new AbortController()
  mapping.value = true
  pending.value = true; error.value = ''
  try {
    await apiClient.post('/api/source-mapping/confirm', {left: suggestion.left, right: suggestion.right, suggestionId: suggestion.id, direction: 'auto'}, {signal: mappingAbort.signal, timeout: 0})
    if (job.counts.proposed) await api.skipProposed(job.id)
    emit('mappingChanged')
    suggestions.value = suggestions.value.filter(item => item.id !== suggestion.id)
    emit('changed')
  } catch {
    if (!mappingAbort.signal.aborted) error.value = t('sourceMapping.failed')
  }
  finally { mapping.value = false; mappingAbort = null; pending.value = false; void load() }
}
onMounted(() => { void load(); void loadSources() })
onBeforeUnmount(() => { stopped = true; generation++; clearTimeout(timer); mappingAbort?.abort() })
watch([() => app.dbPath, () => app.localhost, () => props.mediaId], () => {
  generation++; clearTimeout(timer); mappingAbort?.abort(); jobs.value = []; pending.value = false; mapping.value = false; error.value = ''; rootsText.value = ''
  sourcesOpen.value = false; remoteSources.value = []; browserOpen.value = false
  void load(); void loadSources()
})
</script>

<style scoped>
.copy-discovery { margin-block: 16px; min-width: 0; }
.copy-discovery__input { margin-bottom: 20px; border: 1px solid rgba(var(--v-theme-on-surface), .14); border-radius: 14px; background: rgba(var(--v-theme-on-surface), .02); overflow: hidden; transition: border-color .15s ease; }
.copy-discovery__input:focus-within { border-color: rgb(var(--v-theme-primary)); }
.copy-discovery__toolbar { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 4px 12px; padding: 6px 6px 6px 14px; border-bottom: 1px solid rgba(var(--v-theme-on-surface), .08); }
.copy-discovery__label { font-size: .8125rem; font-weight: 500; }
.copy-discovery__tools { display: flex; flex-wrap: wrap; gap: 2px; }
.copy-discovery__tool.v-btn { height: 32px !important; min-height: 32px !important; padding-inline: 10px !important; font-size: .75rem !important; letter-spacing: 0; text-transform: none; }
.copy-discovery__tool :deep(.v-icon) { font-size: 16px; }
.copy-discovery__sources { padding: 4px; }
.copy-discovery__sources :deep(.v-list-item) { border-radius: 6px; }
.copy-discovery__source-search { padding: 8px 8px 4px; }
.copy-discovery__paths { padding-inline: 14px; }
.copy-discovery__paths :deep(textarea) { padding-block: 10px; font-family: monospace; font-size: .8125rem; line-height: 1.7; overflow-wrap: anywhere; }
.copy-discovery__actions { display: flex; flex-wrap: wrap; align-items: center; justify-content: flex-end; gap: 8px 16px; padding: 8px 8px 8px 14px; }
.copy-discovery__hint { flex: 1 1 200px; min-width: 0; margin: 0; font-size: .75rem; line-height: 1.5; color: rgba(var(--v-theme-on-surface), .6); overflow-wrap: anywhere; }
.copy-discovery__start.v-btn { height: 34px !important; min-height: 34px !important; padding-inline: 12px !important; font-size: .75rem !important; letter-spacing: 0; }
.copy-discovery__start :deep(.v-icon) { font-size: 16px; }
.copy-discovery__history-toggle { display: flex; align-items: center; gap: 8px; list-style: none; padding: 12px 0; font-size: .8125rem; font-weight: 500; border-top: 1px solid rgba(var(--v-theme-on-surface), .08); }
.copy-discovery__history-toggle::-webkit-details-marker { display: none; }
.copy-discovery__chevron { transition: transform .18s ease; }
details[open] > .copy-discovery__history-toggle .copy-discovery__chevron { transform: rotate(90deg); }
.copy-discovery__history-toggle:focus-visible { outline: 2px solid rgb(var(--v-theme-primary)); outline-offset: 2px; border-radius: 4px; }
@media (max-width: 600px) {
  .copy-discovery__actions > .v-btn { width: 100%; height: auto; min-height: 40px; }
  .copy-discovery__actions :deep(.v-btn__content) { white-space: normal; }
  .copy-discovery__job { padding: 12px; }
  .copy-discovery__job-actions { margin-left: 0; width: 100%; }
}
.copy-discovery__group > summary { cursor: pointer; }
.copy-discovery__job { --job-accent: var(--v-theme-primary); display: flex; flex-direction: column; gap: 10px; padding: 14px 16px; margin-bottom: 10px; border-radius: 14px; border: 1px solid rgba(var(--v-theme-on-surface), .08); background: rgba(var(--v-theme-on-surface), .02); }
.copy-discovery__job--completed { --job-accent: var(--v-theme-success); }
.copy-discovery__job--failed { --job-accent: var(--v-theme-error); }
.copy-discovery__job--paused, .copy-discovery__job--queued, .copy-discovery__job--cancelled { --job-accent: var(--v-theme-on-surface); }
.copy-discovery__job-head { display: flex; align-items: center; gap: 12px; flex-wrap: wrap; }
.copy-discovery__job-icon { display: grid; place-items: center; width: 34px; height: 34px; flex-shrink: 0; border-radius: 10px; color: rgb(var(--job-accent)); background: rgba(var(--job-accent), .1); }
.copy-discovery__job-title { flex: 1 1 160px; min-width: 0; display: flex; flex-direction: column; gap: 4px; }
.copy-discovery__job-title strong { font-size: .875rem; line-height: 1.3; }
.copy-discovery__job-meta { display: flex; flex-wrap: wrap; gap: 4px; }
.copy-discovery__tag { padding: 1px 8px; border-radius: 999px; font-size: .6875rem; line-height: 1.6; color: rgba(var(--v-theme-on-surface), .7); background: rgba(var(--v-theme-on-surface), .06); }
.copy-discovery__tag--mono { font-family: monospace; }
.copy-discovery__job-actions { display: flex; gap: 4px; margin-left: auto; }
.copy-discovery__roots { contain: inline-size; display: flex; align-items: center; gap: 6px; min-width: 0; font-family: monospace; font-size: .75rem; color: rgba(var(--v-theme-on-surface), .7); }
.copy-discovery__roots .v-icon { flex-shrink: 0; opacity: .7; }
.copy-discovery__roots span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.copy-discovery__bar { display: flex; height: 6px; border-radius: 999px; overflow: hidden; background: rgba(var(--v-theme-on-surface), .08); }
.copy-discovery__bar > span { transition: width .3s ease; }
.copy-discovery__bar--attached, .copy-discovery__chip--attached i { background: rgb(var(--v-theme-success)); }
.copy-discovery__bar--other { background: rgba(var(--v-theme-on-surface), .28); }
.copy-discovery__bar--ambiguous, .copy-discovery__chip--ambiguous i { background: rgb(var(--v-theme-warning)); }
.copy-discovery__bar--failed, .copy-discovery__chip--failed i { background: rgb(var(--v-theme-error)); }
.copy-discovery__chip--pending i { background: rgba(var(--v-theme-on-surface), .25); }
.copy-discovery__chips { display: flex; flex-wrap: wrap; gap: 4px 14px; font-size: .75rem; color: rgba(var(--v-theme-on-surface), .65); }
.copy-discovery__chip { display: inline-flex; align-items: center; gap: 5px; }
.copy-discovery__chip i { width: 8px; height: 8px; border-radius: 50%; }
.copy-discovery__chip strong { color: rgb(var(--v-theme-on-surface)); font-variant-numeric: tabular-nums; }
.copy-discovery__chip--zero { opacity: .5; }
.copy-discovery__chip--failed:not(.copy-discovery__chip--zero) strong { color: rgb(var(--v-theme-error)); }
.copy-discovery__chip--ambiguous:not(.copy-discovery__chip--zero) strong { color: rgb(var(--v-theme-warning)); }
.copy-discovery__proposed { display: grid; gap: 8px; }
.copy-discovery__job details > summary { cursor: pointer; }
.copy-discovery__results { list-style: none; padding: 0; max-height: 320px; overflow: auto; }
.copy-discovery__results li { display: flex; flex-wrap: wrap; align-items: center; gap: 4px 12px; padding-block: 6px; }
.copy-discovery__path { flex: 1 1 240px; overflow-wrap: anywhere; font-size: 12px; }
.copy-discovery--compact { display: grid; grid-template-columns: minmax(0, 1fr); gap: 12px; margin-block: 0; }
.copy-discovery--compact .copy-discovery__input { margin: 0; border-radius: 10px; }
.copy-discovery--compact .copy-discovery__summary { margin-bottom: 0; }
.copy-discovery--compact div.copy-discovery__group .copy-discovery__job:last-child { margin-bottom: 0; }
.copy-discovery--compact .copy-discovery__hint { font-size: .6875rem; line-height: 1.5; }
.copy-discovery--compact .copy-discovery__paths :deep(textarea) { font-size: .6875rem; line-height: 1.5; }

.copy-discovery__sr { position: absolute !important; width: 1px; height: 1px; padding: 0; margin: -1px; overflow: hidden; clip: rect(0, 0, 0, 0); white-space: nowrap; border: 0; }
.copy-discovery--minimal { container-type: inline-size; position: relative; }
.copy-discovery--minimal .copy-discovery__input {
  display: grid;
  grid-template-columns: minmax(0, 1fr) auto;
  align-items: center;
  margin-bottom: 12px;
  border-color: rgba(var(--v-theme-on-surface), .12);
  border-radius: 14px;
  background: rgb(var(--v-theme-surface));
}
.copy-discovery--minimal .copy-discovery__input:focus-within { border-color: rgb(var(--v-theme-primary)); }
.copy-discovery--minimal .copy-discovery__paths { grid-column: 1 / -1; grid-row: 1; }
.copy-discovery--minimal .copy-discovery__paths :deep(textarea) { padding-block: 12px 6px; }
.copy-discovery--minimal .copy-discovery__toolbar { grid-column: 1; grid-row: 2; justify-content: flex-start; padding: 6px 8px; border: 0; }
.copy-discovery--minimal .copy-discovery__actions { grid-column: 2; grid-row: 2; padding: 6px 8px; }
.copy-discovery--minimal .copy-discovery__toolbar { min-width: 0; }

.copy-discovery { position: relative; }
.copy-discovery__summary {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 4px;
  margin-bottom: 4px;
  padding: 4px;
  border-radius: 12px;
  background: rgba(var(--v-theme-on-surface), .035);
}
.copy-discovery__stats { display: flex; flex: 0 1 auto; flex-wrap: wrap; gap: 2px; }
.copy-discovery__stat {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 7px;
  min-height: 36px;
  padding: 4px 10px;
  border-radius: 9px;
  cursor: default;
}
.copy-discovery__stat > .v-icon { color: rgba(var(--v-theme-on-surface), .55); }
.copy-discovery__stat:hover,
.copy-discovery__stat:focus-visible { background: rgba(var(--v-theme-on-surface), .06); outline: none; }
.copy-discovery__stat strong { font-size: .9375rem; font-variant-numeric: tabular-nums; }
.copy-discovery__stat--attached > .v-icon { color: rgb(var(--v-theme-success)); }
.copy-discovery__stat--ambiguous > .v-icon { color: rgb(var(--v-theme-warning)); }
.copy-discovery__stat--alert { background: rgba(var(--v-theme-error), .07); }
.copy-discovery__stat--alert strong, .copy-discovery__stat--alert > .v-icon { color: rgb(var(--v-theme-error)); }
.copy-discovery__summary-footer { display: flex; align-items: center; gap: 4px; margin-inline-start: auto; }
.copy-discovery__summary-footer .copy-discovery__chips { gap: 4px; }
.copy-discovery__review { padding: 5px 8px; border-radius: 9px; background: rgba(var(--v-theme-primary), .09); cursor: default; }
.copy-discovery__review--relink, .copy-discovery__review--proposed { background: rgba(var(--v-theme-warning), .12); }
.copy-discovery__icon-action { display: inline-flex; align-items: center; flex-shrink: 0; }
.copy-discovery--minimal .copy-discovery__history-toggle { padding: 10px 4px 2px; border-top: 0; color: rgba(var(--v-theme-on-surface), .75); }
.copy-discovery--minimal details.copy-discovery__group[open] > .copy-discovery__history-toggle { margin-bottom: 8px; }

.copy-discovery--minimal .copy-discovery__job {
  display: flex;
  flex-direction: column;
  gap: 10px;
  padding: 12px 14px;
  margin-bottom: 8px;
  border-radius: 12px;
  background: rgb(var(--v-theme-surface));
}
.copy-discovery--minimal .copy-discovery__job-head { display: flex; flex-wrap: nowrap; gap: 10px; min-width: 0; }
.copy-discovery--minimal .copy-discovery__job-icon { width: 30px; height: 30px; border-radius: 9px; cursor: default; }
.copy-discovery--minimal .copy-discovery__job-title { flex: 1 1 auto; gap: 2px; }
.copy-discovery--minimal .copy-discovery__job-title strong { font-size: .75rem; font-weight: 500; color: rgba(var(--v-theme-on-surface), .65); }
.copy-discovery--minimal .copy-discovery__job--failed .copy-discovery__job-title strong { color: rgb(var(--v-theme-error)); }
.copy-discovery--minimal .copy-discovery__job-actions { margin-left: 0; flex-shrink: 0; width: auto; }
.copy-discovery--minimal .copy-discovery__job-actions:empty { display: none; }
.copy-discovery--minimal .copy-discovery__job-actions:not(:empty) { margin-left: auto; }
.copy-discovery--minimal .copy-discovery__bar { height: 4px; }
.copy-discovery--minimal .copy-discovery__job > .copy-discovery__chips { padding-inline-start: 40px; }
.copy-discovery--minimal .copy-discovery__chip { gap: 5px; }
.copy-discovery--minimal .copy-discovery__chip--attached > .v-icon { color: rgb(var(--v-theme-success)); }
.copy-discovery--minimal .copy-discovery__chip--failed:not(.copy-discovery__chip--zero) > .v-icon { color: rgb(var(--v-theme-error)); }
.copy-discovery--minimal .copy-discovery__chip--ambiguous:not(.copy-discovery__chip--zero) > .v-icon { color: rgb(var(--v-theme-warning)); }
.copy-discovery--minimal .copy-discovery__proposed {
  padding: 10px;
  border-radius: 10px;
  background: rgba(var(--v-theme-primary), .045);
  overflow-wrap: anywhere;
}
.copy-discovery__decision { display: flex; flex-wrap: wrap; align-items: center; gap: 4px 6px; margin: 0; font-size: .75rem; }
.copy-discovery--minimal .copy-discovery__proposed .copy-discovery__job-actions { flex-wrap: wrap; margin-left: 0; }
.copy-discovery--minimal .copy-discovery__results { margin-top: 6px; }
.copy-discovery--minimal .copy-discovery__results li + li { border-top: 1px solid rgba(var(--v-theme-on-surface), .06); }

@container (max-width: 520px) {
  .copy-discovery--minimal .copy-discovery__input { grid-template-columns: minmax(0, 1fr); }
  .copy-discovery--minimal .copy-discovery__toolbar { grid-column: 1; grid-row: 2; padding-bottom: 0; }
  .copy-discovery--minimal .copy-discovery__actions { grid-column: 1; grid-row: 3; }
  .copy-discovery--minimal .copy-discovery__actions > .v-btn { width: 100%; }
}

.copy-discovery--minimal .copy-discovery__roots .copy-discovery__more {
  flex-shrink: 0;
  padding: 0 6px;
  border-radius: 999px;
  background: rgba(var(--v-theme-on-surface), .07);
  font-family: inherit;
}
.copy-discovery__count {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-width: 20px;
  padding: 0 6px;
  border-radius: 999px;
  background: rgba(var(--v-theme-on-surface), .07);
  font-size: .6875rem;
  line-height: 18px;
  font-variant-numeric: tabular-nums;
}
.copy-discovery--minimal .copy-discovery__relinks { display: block; padding: 6px 10px; }
.copy-discovery--minimal .copy-discovery__job .copy-discovery__relinks > summary {
  display: flex;
  list-style: none;
  cursor: pointer;
  min-height: 26px;
}
.copy-discovery__relinks > summary::-webkit-details-marker { display: none; }
.copy-discovery__relinks[open] > summary .copy-discovery__chevron { transform: rotate(90deg); }
.copy-discovery__relink-list { max-height: 240px; overflow: auto; margin-top: 6px; }
.copy-discovery__relink-row {
  display: flex;
  align-items: center;
  gap: 4px;
  min-width: 0;
  padding: 4px 0;
  border-top: 1px solid rgba(var(--v-theme-on-surface), .06);
}
.copy-discovery__relink-paths {
  display: grid;
  grid-template-columns: minmax(0, 1fr) 14px minmax(0, 1fr);
  align-items: center;
  gap: 8px;
  flex: 1;
  min-width: 0;
  margin-inline-end: 4px;
  font-size: .75rem;
  border-radius: 4px;
}
.copy-discovery__relink-paths > .v-icon { color: rgba(var(--v-theme-on-surface), .45); }
.copy-discovery__filename { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; min-width: 0; }
.copy-discovery__file { display: flex; align-items: baseline; gap: 3px; min-width: 0; }
.copy-discovery__folder { flex: 0 1 auto; max-width: 35%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: rgba(var(--v-theme-on-surface), .55); }
.copy-discovery__tooltip { white-space: pre-line; line-height: 1.5; overflow-wrap: anywhere; }
.copy-discovery--minimal .copy-discovery__result > .v-checkbox :deep(.v-selection-control) { min-height: 26px; }
.copy-discovery__filename--old { color: rgba(var(--v-theme-on-surface), .6); }
.copy-discovery--minimal .copy-discovery__proposed--inline { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; padding: 6px 10px; }
.copy-discovery--minimal .copy-discovery__results { margin-bottom: 0; }
.copy-discovery--minimal .copy-discovery__results li.copy-discovery__result {
  flex-wrap: nowrap;
  gap: 8px;
  min-height: 34px;
  padding: 3px 4px;
}
.copy-discovery--minimal .copy-discovery__result > .v-checkbox { flex: 0 0 auto; }
.copy-discovery--minimal .copy-discovery__result .copy-discovery__path {
  flex: 1 1 auto;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  overflow-wrap: normal;
}
.copy-discovery__result-status { display: inline-flex; align-items: center; flex-shrink: 0; color: rgba(var(--v-theme-on-surface), .6); border-radius: 4px; }
.copy-discovery__result-status.text-error { color: rgb(var(--v-theme-error)); }
.copy-discovery__candidates { flex-shrink: 0; }
.copy-discovery__relink-paths:focus-visible,
.copy-discovery__result-status:focus-visible { outline: 2px solid rgb(var(--v-theme-primary)); outline-offset: 1px; }

.copy-discovery__summary { gap: 2px 8px; padding: 6px 8px; }
.copy-discovery__stats { gap: 0 4px; }
.copy-discovery__stat { gap: 5px; min-height: 30px; padding: 3px 8px; font-size: .75rem; }
.copy-discovery__stat strong { font-size: .8125rem; }
.copy-discovery__stat-label { color: rgba(var(--v-theme-on-surface), .65); }
.copy-discovery__stat--alert .copy-discovery__stat-label { color: rgb(var(--v-theme-error)); }
.copy-discovery__review { padding: 4px 8px; background: transparent; }
.copy-discovery__review--relink, .copy-discovery__review--proposed { background: rgba(var(--v-theme-warning), .1); }

.copy-discovery--minimal .copy-discovery__job-head { flex-wrap: wrap; gap: 6px 8px; }
.copy-discovery--minimal .copy-discovery__job-icon { width: 20px; height: 20px; background: transparent; border-radius: 4px; }
.copy-discovery--minimal .copy-discovery__job-title { flex: 1 1 180px; }
.copy-discovery--minimal .copy-discovery__job-head > .copy-discovery__chips { gap: 4px 12px; }
.copy-discovery__job-toggle {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  flex: 0 0 22px;
  width: 22px;
  height: 26px;
  padding: 0;
  border: 0;
  border-radius: 5px;
  background: transparent;
  color: rgba(var(--v-theme-on-surface), .65);
  cursor: pointer;
}
.copy-discovery__job-toggle:hover { background: rgba(var(--v-theme-on-surface), .06); }
.copy-discovery__job-toggle:focus-visible { outline: 2px solid rgb(var(--v-theme-primary)); }
.copy-discovery__roots--toggle { cursor: pointer; }
.copy-discovery--minimal .copy-discovery__roots { font-family: inherit; font-size: .8125rem; color: rgba(var(--v-theme-on-surface), .85); }
.copy-discovery--minimal .copy-discovery__job--collapsed > :not(.copy-discovery__job-head) { display: none; }

.copy-discovery--minimal .copy-discovery__relinks {
  padding: 0;
  background: transparent;
  border: 1px solid rgba(var(--v-theme-on-surface), .09);
  overflow: hidden;
}
.copy-discovery--minimal .copy-discovery__job .copy-discovery__relinks > summary {
  padding: 6px 10px;
  font-weight: 500;
  background: rgba(var(--v-theme-on-surface), .025);
}
.copy-discovery__relink-list { max-height: 320px; margin-top: 0; padding: 0 10px; }
.copy-discovery__relink-row { gap: 8px; padding: 8px 0; }
.copy-discovery__relink-row:first-child { border-top: 0; }
.copy-discovery__relink-paths { grid-template-columns: minmax(0, 1fr) 16px minmax(0, 1fr); gap: 12px; }
.copy-discovery__location { display: flex; flex-direction: column; gap: 2px; min-width: 0; }
.copy-discovery__location .copy-discovery__filename { font-size: .8125rem; line-height: 1.35; }
.copy-discovery__location-folder {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  direction: rtl;
  text-align: left;
  font-size: .6875rem;
  line-height: 1.3;
  color: rgba(var(--v-theme-on-surface), .55);
}
.copy-discovery__relink-actions { display: flex; align-items: center; gap: 2px; flex-shrink: 0; }
.copy-discovery__row-action.v-btn, .copy-discovery__candidates.v-btn { text-transform: none; letter-spacing: 0; }
.copy-discovery__result-status { font-size: .75rem; white-space: nowrap; }
.copy-discovery--minimal .copy-discovery__result .copy-discovery__path { font-size: .8125rem; }

@container (max-width: 520px) {
  .copy-discovery__relink-row { flex-wrap: wrap; }
  .copy-discovery__relink-paths { flex-basis: 100%; gap: 6px; }
  .copy-discovery__relink-actions { margin-inline-start: auto; }
}
</style>
