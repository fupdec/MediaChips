import type {CopyVerificationMethod} from './copyVerification'
import type {SourceAvailability} from './mediaSources'

export type MediaCopy = {
  id: string
  path: string
  provider: 'local' | 'nas' | 'gdrive' | 'onedrive' | 'dropbox'
  availability: SourceAvailability
  verifiedAt: string | null
  verificationMethod?: CopyVerificationMethod
  relationship?: 'copy' | 'version'
  verified: boolean
  /** Bytes on disk when known: measured for verified copies, the card's recorded size otherwise. */
  size?: number
  /** The file the card itself points to. */
  primary?: boolean
}
export type MediaCopies = {copies: MediaCopy[]; preferredId: string | null}
