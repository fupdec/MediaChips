import {computed, onMounted, ref, type Ref} from 'vue'
import {apiClient} from '@/services/apiClient'

export type MediaServerProfile = {id: string; baseUrl: string; selected: number}

export function useMediaServerProfiles(provider: 'plex' | 'jellyfin' | 'emby', baseUrl: Ref<string>) {
  const profiles = ref<MediaServerProfile[]>([])
  const savedProfile = computed(() => {
    const url = baseUrl.value.trim().replace(/\/+$/, '')
    return profiles.value.find(profile => profile.baseUrl === url)
  })
  async function refresh() {
    try {
      const {data} = await apiClient.get<MediaServerProfile[]>(`/api/${provider}/profiles`)
      if (!Array.isArray(data)) return
      profiles.value = data
      if (!baseUrl.value) baseUrl.value = data.find(profile => profile.selected)?.baseUrl || ''
    } catch {
      // Existing servers can still accept manually entered credentials.
    }
  }
  async function remove(id: string) {
    await apiClient.delete(`/api/${provider}/profiles/${id}`)
    profiles.value = profiles.value.filter(profile => profile.id !== id)
  }
  function hasSavedCredential() {
    return !!savedProfile.value
  }
  onMounted(refresh)
  return {profiles, savedProfile, refresh, remove, hasSavedCredential}
}
