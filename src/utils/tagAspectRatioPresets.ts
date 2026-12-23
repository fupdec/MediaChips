type AspectPresetId = '1:1' | '5:8' | '2:3' | '16:9' | 'custom'

export interface AspectRatioPreset {
  id: Exclude<AspectPresetId, 'custom'>
  label: string
  value: number
  icon: string
}

export const aspectRatioPresets: AspectRatioPreset[] = [
  {id: '1:1', label: '1:1', value: 1, icon: 'mdi-image-filter-hdr'},
  {id: '5:8', label: '5:8', value: 5 / 8, icon: 'mdi-account'},
  {id: '2:3', label: '2:3', value: 2 / 3, icon: 'mdi-account'},
  {id: '16:9', label: '16:9', value: 16 / 9, icon: 'mdi-image-filter-hdr'},
]
