import {contextBridge, ipcRenderer} from 'electron'

contextBridge.exposeInMainWorld('promptPortAPI', {
  submit: (channel: string, value: string | null) => ipcRenderer.invoke(channel, value),
})
