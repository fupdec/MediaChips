export interface MissingMediaSearchOptions {
  folders?: string[]
  originalFolder?: string
  includeMissingCards?: boolean
  shouldStop?: () => boolean
  onProgress?: (processed: number, total: number) => void
}
