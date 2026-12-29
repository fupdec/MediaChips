import {getMediaTypeKey} from '../../shared/mediaKinds'
export * from '../../shared/mediaKinds'

type MediaTypeLike = Parameters<typeof getMediaTypeKey>[0]

const isVideoMediaType = (mediaType: MediaTypeLike) => getMediaTypeKey(mediaType) === 'video'

const isImageMediaType = (mediaType: MediaTypeLike) => getMediaTypeKey(mediaType) === 'image'

const isAudioMediaType = (mediaType: MediaTypeLike) => getMediaTypeKey(mediaType) === 'audio'

const isTextMediaType = (mediaType: MediaTypeLike) => getMediaTypeKey(mediaType) === 'text'

const isComicMediaType = (mediaType: MediaTypeLike) => getMediaTypeKey(mediaType) === 'comic'

const getMediaDeleteAssetFolder = (mediaType: MediaTypeLike) => {
  const key = getMediaTypeKey(mediaType)
  if (key === 'video') return 'videos'
  if (key === 'image') return 'images'
  if (key === 'audio') return 'audios'
  if (key === 'text') return 'texts'
  if (key === 'comic') return 'comics'
  return null
}

export {
  isVideoMediaType,
  isImageMediaType,
  isAudioMediaType,
  isTextMediaType,
  isComicMediaType,
  getMediaDeleteAssetFolder,
}
