// Prototype: VR (180/360) video projected with WebGL from an ordinary <video>.
//
//   npm run spike:vr-html -- /path/to/video.mp4 [more files]
const {app, BrowserWindow, dialog} = require('electron')
const fs = require('fs')
const path = require('path')
const {createSpikeServer} = require('./server')

app.whenReady().then(async () => {
  let files = process.argv.slice(2).filter(arg => !arg.startsWith('--')).map(file => path.resolve(file))
  const missing = files.filter(file => !fs.existsSync(file))
  if (missing.length) {
    console.error(`File not found:\n${missing.join('\n')}`)
    app.exit(1)
    return
  }
  if (!files.length) {
    const result = await dialog.showOpenDialog({
      properties: ['openFile', 'multiSelections'],
      filters: [{name: 'Video', extensions: ['mp4', 'm4v', 'mov', 'mkv', 'webm']}],
    })
    files = result.filePaths
  }
  if (!files.length) { app.quit(); return }

  const server = createSpikeServer(files, () => ({
    electron: process.versions.electron,
    chrome: process.versions.chrome,
    platform: `${process.platform} ${process.arch}`,
    videoDecode: app.getGPUFeatureStatus().video_decode,
  }))
  server.listen(0, '127.0.0.1', () => {
    const win = new BrowserWindow({
      width: 1280,
      height: 760,
      backgroundColor: '#000000',
      // Losing focus during a measurement must not slow the page down.
      webPreferences: {backgroundThrottling: false},
    })
    // The page logs its report and errors with this prefix; the rest is Chromium noise.
    win.webContents.on('console-message', ({message}) => {
      if (message.startsWith('[vr-html]')) console.log(message)
    })
    win.webContents.on('render-process-gone', (_event, details) => console.log(`[vr-html] page crashed: ${details.reason}`))
    win.loadURL(`http://127.0.0.1:${server.address().port}/`)
  })
})
app.on('window-all-closed', () => app.quit())
