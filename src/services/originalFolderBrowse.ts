import type {NasConnection} from '@shared/nas'
import type {BrowseDirectoryLoader} from './typedApi/browse'
import {isRootedLocalPath} from '@/utils/folderPath'
import {listNasDirectory, nasBrowserPath, nasBrowserRoot, nasRelativePath} from './nasBrowse'
import {driveBrowserRoot, driveFileIdFromPath, listDriveDirectory} from './driveBrowse'

/** How the folder browser opens a source, and how its paths become destinations of an original operation. */
export type OriginalFolderBrowse = {
  initialPath: string
  /** The file system of the server when omitted. */
  loader?: BrowseDirectoryLoader
  titles: Record<string, string>
  /** Destination as the operation expects it: an absolute path, a path inside the NAS root, or a Drive folder ID. */
  toDestination: (path: string) => string
  /** Folder name for sources that address folders by ID. */
  describe?: (path: string) => string
}

export function browseLocalFolder(folder: string): OriginalFolderBrowse {
  return {initialPath: isRootedLocalPath(folder) ? folder : '', titles: {}, toDestination: path => path}
}

export function browseNasFolder(connection: NasConnection, folder: string): OriginalFolderBrowse {
  const relative = folder.split('/').filter(Boolean).join('/')
  return {
    initialPath: nasBrowserPath(connection.root, relative),
    loader: input => listNasDirectory(connection, input),
    titles: {[nasBrowserRoot(connection.root)]: connection.name},
    toDestination: path => nasRelativePath(connection.root, path),
  }
}

export function browseDriveFolder(folderId: string, title: string): OriginalFolderBrowse {
  const titles: Record<string, string> = {[driveBrowserRoot]: title}
  return {
    initialPath: folderId && folderId !== 'root' ? `${driveBrowserRoot}/${folderId}` : driveBrowserRoot,
    loader: async input => {
      const result = await listDriveDirectory(input)
      for (const entry of result.entries) titles[entry.path] = entry.name
      return result
    },
    titles,
    toDestination: driveFileIdFromPath,
    describe: path => titles[path] || '',
  }
}
