export interface ImageSizeConstraints {
  width?: number
  height?: number
}

export interface ProcessAndSaveImageOptions {
  buffer: Buffer
  outputPath: string
  sizes?: ImageSizeConstraints
}
