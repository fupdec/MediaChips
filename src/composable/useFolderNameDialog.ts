import {computed, nextTick, ref, type Ref} from 'vue'
import {typedApi} from '@/services/typedApi'
import {setNotification} from '@/services/notificationService'

export type FolderNameDialogMode = 'folder' | 'file' | 'rename'
export type FolderEntryTarget = {path: string; name: string}

type Translate = (key: string, params?: Record<string, string | number>) => string

/** Joins with the separator the parent already uses, so Windows paths stay Windows paths. */
export function joinFsPath(parent: string, name: string): string {
  const separator = parent.includes('\\') ? '\\' : '/'
  return parent.endsWith('/') || parent.endsWith('\\')
    ? `${parent}${name}`
    : `${parent}${separator}${name}`
}

/** A single path segment: no separators and not a relative directory name. */
export function folderEntryNameProblem(name: string): 'empty' | 'invalid' | null {
  if (!name) return 'empty'
  if (/[/\\]/.test(name) || name === '.' || name === '..') return 'invalid'
  return null
}

function errorMessage(err: unknown): string {
  return (err as {response?: {data?: {message?: string}}})?.response?.data?.message
    || (err as {message?: string})?.message
    || ''
}

/**
 * One name dialog serves "new folder", "new file" and "rename" on the Folders page.
 * The page reloads its listing (and restores focus after a rename) through the callbacks.
 */
export function useFolderNameDialog(options: {
  t: Translate
  currentPath: Readonly<Ref<string | null>>
  isRemoteBrowse: Readonly<Ref<boolean>>
  onCreated: () => Promise<void> | void
  onRenamed: (target: FolderEntryTarget, renamedPath: string) => Promise<void> | void
}) {
  const {t} = options
  const open = ref(false)
  const mode = ref<FolderNameDialogMode>('folder')
  const renameTarget = ref<FolderEntryTarget | null>(null)
  const name = ref('')
  const busy = ref(false)
  const error = ref('')
  const inputRef = ref<{focus?: () => void} | null>(null)

  function openFor(next: FolderNameDialogMode, initialName = '') {
    mode.value = next
    name.value = initialName
    error.value = ''
    open.value = true
  }

  function openCreateFolder() {
    if (!options.currentPath.value || options.isRemoteBrowse.value) return
    openFor('folder')
  }

  function openCreateFile() {
    if (!options.currentPath.value || options.isRemoteBrowse.value) return
    openFor('file')
  }

  function openRename(target: FolderEntryTarget) {
    if (options.isRemoteBrowse.value || !target.path) return
    renameTarget.value = target
    openFor('rename', target.name)
    // Select the base name only, like Explorer/Finder, so the extension survives a quick edit.
    void nextTick(() => {
      const input = document.querySelector<HTMLInputElement>('.folders-page__name-dialog input')
      if (!input) return
      const dot = target.name.lastIndexOf('.')
      input.focus()
      input.setSelectionRange(0, dot > 0 ? dot : target.name.length)
    })
  }

  const title = computed(() => mode.value === 'rename'
    ? t('folders_browser.rename_entry')
    : mode.value === 'file' ? t('folders_browser.new_file') : t('folders_browser.new_folder'))
  const label = computed(() => mode.value === 'rename'
    ? t('folders_browser.rename_prompt')
    : mode.value === 'file' ? t('folders_browser.new_file_prompt') : t('folders_browser.new_folder_prompt'))
  const icon = computed(() => mode.value === 'rename'
    ? 'pencil-outline'
    : mode.value === 'file' ? 'file-plus-outline' : 'folder-plus-outline')

  function focusInput() {
    void nextTick(() => {
      inputRef.value?.focus?.()
    })
  }

  async function submit() {
    const entryName = name.value.trim()
    const parent = options.currentPath.value
    if (!parent || busy.value) return

    const problem = folderEntryNameProblem(entryName)
    if (problem) {
      error.value = problem === 'empty' ? t('folders_browser.new_folder_prompt') : t('folders_browser.new_folder_invalid')
      return
    }

    busy.value = true
    error.value = ''
    try {
      if (mode.value === 'rename') {
        const target = renameTarget.value
        if (!target) return
        if (entryName === target.name) {
          open.value = false
          return
        }
        const {data} = await typedApi.renameEntry(target.path, entryName)
        open.value = false
        setNotification({type: 'success', title: t('folders_browser.rename_done', {name: entryName})})
        await options.onRenamed(target, data.renamed)
        return
      }
      const creatingFile = mode.value === 'file'
      if (creatingFile) await typedApi.createFile(joinFsPath(parent, entryName))
      else await typedApi.createFolder(joinFsPath(parent, entryName))
      open.value = false
      name.value = ''
      setNotification({
        type: 'success',
        title: creatingFile
          ? t('folders_browser.new_file_done', {name: entryName})
          : t('folders_browser.new_folder_done', {name: entryName}),
      })
      await options.onCreated()
    } catch (err: unknown) {
      error.value = errorMessage(err) || t('folders_browser.new_folder_error')
    } finally {
      busy.value = false
    }
  }

  return {
    open,
    mode,
    name,
    busy,
    error,
    inputRef,
    title,
    label,
    icon,
    openCreateFolder,
    openCreateFile,
    openRename,
    focusInput,
    submit,
  }
}
