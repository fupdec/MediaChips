# Is MediaChips safe? Security and privacy

Short answer: MediaChips is open source (GPL-3.0), keeps your library on your computer, and contains no analytics, advertising or crash-reporting code. This page lists what it does on the network, how the installers are signed, and how to check all of it yourself. It describes version 2.1.0.

## Electron window security requirements

The main, player and loading windows must explicitly enable `sandbox`,
`contextIsolation` and `webSecurity` and disable `nodeIntegration`. Keep these
settings as literal properties so CI can inspect the TypeScript syntax tree.
Add new renderer windows to `electron/windowSecurity.test.ts`.

The main and player windows must bind `bindNavigationGuard` before loading
content. Only same-origin navigation and redirects may stay in the window.
Block webviews and child windows. External links must pass `parseExternalUrl`
before opening in the system browser; redirects must never launch it.

The CI coverage job runs the static checks and navigation regression tests.
Run `npx vitest run electron/windowSecurity.test.ts` locally. The port prompt
window uses the same sandbox settings and a dedicated preload.

## Your files and metadata stay local

- The library database, thumbnails, previews and settings live in the data folder on your computer (or on your NAS when you run the Docker image).
- Your files are not uploaded anywhere. Remote sources (Google Drive, OneDrive, Dropbox, SFTP, FTP, WebDAV, Jellyfin, Plex, Emby) are read only when **you** connect them, and only from the server you chose.
- There is no account and no sign-in with us. A purchased key is optional (see below).

## Code signing and warnings

**macOS:** releases after 2.2.0 are signed with an Apple Developer ID and notarized by Apple, so Gatekeeper opens them without an "unidentified developer" warning. Notarization is Apple's automated malware check of the build; it is not a review of the app's features. Releases 2.2.0 and earlier were ad-hoc signed and do show the warning.

**Windows:** the installers are **not** signed with a paid code-signing certificate, so SmartScreen may warn about them. The warning does not mean the file is malicious, and it does not mean the file is verified either.

Either way, you can check the download yourself:

- Every release is built by GitHub Actions from the tagged commit of this repository, not on a personal computer.
- Each release includes `SHA256SUMS.txt`, and newer releases carry a GitHub build attestation. How to verify both: [Verify your download](../INSTALLATION.md#verify-your-download).
- First-launch steps for each system: [INSTALLATION.md](../INSTALLATION.md).
- If you prefer, build from source: see the README.

## What MediaChips sends over the network

Library contents stay local except for the explicit search requests described below.

| What | When | Where | What leaves your computer |
|---|---|---|---|
| **Update check** (desktop) | At startup, if **Check for updates at startup** is on (default). Turn it off in Settings → About. | GitHub Releases (`github.com/fupdec/MediaChips`) | An ordinary web request, so GitHub sees your IP address. Updates are only downloaded after you agree. |
| **License check** | Only if you entered an activation key. On activation, deactivation and at every start while a key is stored. | `mediachips.app` | The key and a fingerprint of your device (a hash produced by the `node-machine-id` package from the system machine ID). If the server cannot be reached, the app keeps trusting the local registration. |
| **Chip recipe catalog** | When you open the recipe catalog in Settings. | `raw.githubusercontent.com` | An ordinary web request. |
| **AI model downloads** | Only after you confirm a download in the app (face recognition, semantic search / CLIP, translation, tag suggestions, or the local assistant). The server does not fetch these models on its own. You can also install the models manually. | Hugging Face; Real-ESRGAN from GitHub | An ordinary download request. Recognition and search then run on your computer. |
| **Web video import** | Only when you add a web video link. | The site you entered. `yt-dlp` is downloaded and updated from its GitHub releases. | The request for that page or video. |
| **Cloud accounts** | Only if you connect Google Drive, OneDrive or Dropbox. You use your own OAuth client. | Google, Microsoft and Dropbox APIs | Sign-in and file requests to that provider. Tokens are stored on the machine that runs the MediaChips server. The main Google Drive connection asks for the `drive` scope because moving originals needs write access; extra Google accounts ask for `drive.readonly`. |
| **Openverse image search** | Only when you open Openverse search or submit a query. | `api.openverse.org`; image hosts returned by Openverse | The tag name or query is sent to Openverse. External image hosts receive preview/download requests. Imported files, author, source and license stay in your library. |
| **Metadata plugins** | Only after you enable them and, where needed, enter your own key. | For example TMDB or the sites a scraper plugin targets | The search terms you trigger. |
| **Network sources** | Only after you add them. | Your own NAS, FTP/SFTP/WebDAV or media server | Your credentials go to that server only. |

Opening links such as the buy page, Discord or GitHub just opens your browser.

## What is not in the app

- No analytics, tracking, advertising or crash-reporting libraries. A search of the source and `package.json` for common ones (Sentry, PostHog, Mixpanel, Google Analytics, Amplitude and similar) finds none.
- Diagnostic logs (`logs/server.log`, `logs/main.log`) stay in your data folder. Access tokens, passwords and your home folder name are masked before writing. You decide whether to attach them to a bug report.

## Running on your network

If you enable LAN access or run the Docker image, the first browser visit asks you to set a password. Until that password exists, the library stays closed. Later visits, including phones, need the same password. For internet exposure put a reverse proxy with HTTPS in front, set `MEDIA_CHIPS_PUBLIC_HOST` or `MEDIA_CHIPS_ALLOWED_HOSTS` to the public name, set `MEDIA_CHIPS_TRUST_PROXY=1`, and keep the password on. Do not publish port 12321 directly: the Compose files open it to the home network by default, so behind a proxy or on a server with a public IP set `MEDIA_CHIPS_BIND_IP=127.0.0.1`. `MEDIA_CHIPS_ALLOWED_HOSTS=*` is ignored. See [DOCKER.md](../DOCKER.md).

The server also refuses requests whose `Host` is a public domain name it does not know (DNS-rebinding guard, `app/server/allowedHosts.ts`): with LAN access off only loopback names pass; with it on, IP addresses, local names, this computer's name, `MEDIA_CHIPS_PUBLIC_HOST` and names listed in `MEDIA_CHIPS_ALLOWED_HOSTS` pass. Pictures downloaded from a URL go only to public web addresses, checked again on every redirect (`api/services/remoteImageDownload.ts`).

When password protection is on, ordinary API calls authenticate with `Authorization: Bearer`. A session token in the query string is accepted only for media, image, download and WebSocket reads that the browser cannot send headers for. Responses carry `Referrer-Policy: no-referrer` so those URLs are not forwarded. The app Content-Security-Policy lets the page connect to itself and to the license service at `mediachips.app`.

## Check it yourself

- **Block it:** run MediaChips offline or with a firewall rule. Everything except the items in the table above keeps working.
- **Watch it:** use a firewall log or a tool such as Wireshark and compare with the table.
- **Read it:** the code is public. The addresses above come from `electron/autoUpdater.ts`, `src/stores/registration.ts`, `api/services/chipRecipe.ts` and the face, CLIP and web-video services under `api/services`.
- **Build it:** see "Build from source" in the README.

If you find something here that does not match what the app does, please open an issue on [GitHub](https://github.com/fupdec/mediaChips/issues) or write on [Discord](https://discord.gg/dEQPper2yu).
