import path from 'path'
import {nasMediaPath, parseNasMediaPath} from '../../../shared/remoteMedia'
import {driveMediaPath, parseDriveMediaPath} from '../../../shared/cloudDrive'
import {cloudMediaPath, parseCloudMediaPath, type CloudProvider} from '../../../shared/cloudAccounts'
import {DEFAULT_DRIVE_CONNECTION_ID} from '../../../shared/mediaSources'
import type {StorageAliasInput} from '../../../shared/sourceRootMapping'
import {normalizeNasRelativePath} from '../nas/transport'
import {isLocalFsPath, pathIsInside, relativeToMount} from './localVolumeIdentity'
import {localOriginalKey} from './localAdapter'
import {sourceError} from './context'

export function normalizeAlias(input: StorageAliasInput): StorageAliasInput {
  if (input.kind === 'local') {
    return {kind: 'local', connectionId: '', rootKey: localOriginalKey(input.rootKey)}
  }
  const connectionId = String(input.connectionId || '').trim()
  if (!connectionId) throw sourceError('connection_not_found', 400)
  if (input.kind === 'nas') {
    const rootKey = input.rootKey ? normalizeNasRelativePath(input.rootKey) : ''
    return {kind: 'nas', connectionId, rootKey}
  }
  return {kind: input.kind, connectionId, rootKey: String(input.rootKey || '').trim()}
}

export function aliasIdentity(alias: StorageAliasInput) {
  const normalized = normalizeAlias(alias)
  return `${normalized.kind}\n${normalized.connectionId || ''}\n${normalized.rootKey}`
}

export function relativeUnderAlias(filePath: string, alias: StorageAliasInput): string | null {
  const normalized = normalizeAlias(alias)
  if (normalized.kind === 'local') {
    if (!isLocalFsPath(filePath) || !pathIsInside(filePath, normalized.rootKey)) return null
    return relativeToMount(filePath, normalized.rootKey).split(path.sep).join('/')
  }
  const nas = parseNasMediaPath(filePath)
  if (normalized.kind === 'nas' && nas && nas.connectionId === normalized.connectionId) {
    return relativeUnderRemoteRoot(nas.relativePath, normalized.rootKey)
  }
  const cloud = parseCloudMediaPath(filePath)
  if (cloud && cloud.provider === normalized.kind && cloud.connectionId === normalized.connectionId) {
    return relativeUnderRemoteRoot(cloud.resourceKey, normalized.rootKey)
  }
  const drive = parseDriveMediaPath(filePath)
  if (normalized.kind === 'gdrive' && drive) return drive === normalized.rootKey ? '' : null
  return null
}

export function pathForAlias(alias: StorageAliasInput, relativePath: string) {
  const normalized = normalizeAlias(alias)
  if (normalized.kind === 'local') {
    return relativePath ? path.normalize(path.join(normalized.rootKey, ...relativePath.split('/'))) : normalized.rootKey
  }
  const key = joinRemoteRoot(normalized.rootKey, relativePath)
  if (normalized.kind === 'nas') return nasMediaPath(normalized.connectionId!, key)
  if (normalized.kind === 'gdrive' && normalized.connectionId === DEFAULT_DRIVE_CONNECTION_ID) return driveMediaPath(key)
  return cloudMediaPath(normalized.kind as CloudProvider, normalized.connectionId!, key)
}

export function copyMatchesAlias(filePath: string, alias: StorageAliasInput) {
  return relativeUnderAlias(filePath, alias) != null
}

export function joinRemoteRoot(rootKey: string, relativePath: string) {
  const root = rootKey.replace(/^\/+|\/+$/g, '')
  if (!relativePath) return root
  return root ? `${root}/${relativePath}` : relativePath
}

function relativeUnderRemoteRoot(resourceKey: string, rootKey: string) {
  const key = resourceKey.replace(/^\/+|\/+$/g, '')
  const root = rootKey.replace(/^\/+|\/+$/g, '')
  if (!root) return key
  if (key === root) return ''
  if (!key.startsWith(`${root}/`)) return null
  return key.slice(root.length + 1)
}
