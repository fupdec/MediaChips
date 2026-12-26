export const GENERATED_MEDIA_FOLDERS = {
  thumbs: 'media/videos/thumbs',
  grids: 'media/videos/grids',
  marks: 'media/videos/marks',
  faces: 'media/videos/faces',
  'image-thumbs': 'media/images/thumbs',
  'audio-thumbs': 'media/audios/thumbs',
  'comic-thumbs': 'media/comics/thumbs',
} as const

export type GeneratedMediaFolderKey = keyof typeof GENERATED_MEDIA_FOLDERS

export const GENERATED_MEDIA_FOLDER_KEYS = Object.keys(
  GENERATED_MEDIA_FOLDERS,
) as GeneratedMediaFolderKey[]
