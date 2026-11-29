/** A dropped remote connection (MEDIA_ERR_NETWORK) is usually transient: reopen the stream before showing an error. */
export const MAX_REMOTE_NETWORK_RETRIES = 2
const MEDIA_ERR_NETWORK = 2

export function shouldRetryRemoteNetworkError(params: {remote: boolean; mediaErrorCode?: number; attempts: number}): boolean {
  return params.remote && params.mediaErrorCode === MEDIA_ERR_NETWORK && params.attempts < MAX_REMOTE_NETWORK_RETRIES
}

export function remoteNetworkRetryDelayMs(attempt: number): number {
  return 1500 * Math.max(1, attempt)
}
