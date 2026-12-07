# План перехода на Rust (Tauri + mc-backend)

Живой чеклист паритета **Electron + Node** → **Tauri + mc-backend**.
Технический рантайм и матрица поверхностей: [`rust-backend.md`](rust-backend.md).
Инвентарь маршрутов: `npm run rust:api-parity`.

**Обновлено:** 2026-03-07 (сверка с кодом ветки + `rust:api-parity`).

## Рамки

- Цель daily-use: те же дневные функции в `npm run tauri:dev` / packaged Rust (библиотека, копии, NAS/cloud, поиск, мета, фоновые задачи, tray/chrome).
- Node `api/` + `electron/` — источник правды; порт в `crates/mc-backend` и `src-tauri` вручную.
- Не в первой очереди: замена Docker/NAS Node-сервера; bit-identical JSON везде.
- Native mpv — обязателен для *полного* desktop-паритета; для daily допустим HTML5 + HTTP stream.

```mermaid
flowchart LR
  spa[Vue_SPA]
  nodeApi[Node_api]
  rustApi[mc_backend]
  electron[Electron_shell]
  tauri[Tauri_shell]
  spa -->|HTTP_WS| nodeApi
  spa -->|HTTP_WS| rustApi
  spa -->|IPC| electron
  spa -->|invoke_shell_ipc| tauri
  electron --> nodeApi
  tauri -->|sidecar| rustApi
```

## Сводка фаз

| Фаза | Содержание | Статус |
|------|------------|--------|
| 0 | Матрица + `rust:api-parity` | **Готово** |
| 1 | Блокеры daily API (MediaCopies, playable→Range) | **Готово** |
| 2 | Post-3.3.0 backend perf + хвосты endpoints | **Почти** (2 missing route + мелкие pending) |
| 3 | Deferred-поведение (trash FS, zip, importers, AI, edge) | **В работе** |
| 4 | Shell: menu / updater / nav guard / openPath polish | **Частично** |
| 5 | Native mpv end-to-end (вкл. packaged settings toggle) | **Частично** |
| 6 | Процесс синка / DoD | **Частично** (документировано; дисциплина ручная) |

**Daily-ready bar:** фаза 1 закрыта; нет **Missing** у Media/Tag/NAS/Cloud/Home/Search; фаза 4 не блокирует openPath. Сейчас мешают 2 missing API (`numberOfMediaWithTags`, `Tag/categoryOrders`) и недоделанный updater/app menu.

**Full desktop parity:** + фазы 2–3 (волны A–D) + фаза 5 Done.

---

## Фаза 0 — Матрица и inventory

- [x] Секция Feature parity matrix в [`rust-backend.md`](rust-backend.md)
- [x] Скрипт [`scripts/rust-api-parity.mjs`](../scripts/rust-api-parity.mjs) (+ тест); `npm run rust:api-parity`
- [x] Missing list либо пуст, либо осознанно в матрице

Текущий inventory: **432 matched**, **2 missing**, ~50 extra (builtins вне `api/routes` — норма).

| Missing path | Статус |
|--------------|--------|
| `/api/Media/numberOfMediaWithTags` | **Missing** → фаза 2 |
| `/api/Tag/categoryOrders` | **Missing** → фаза 2 |

---

## Фаза 1 — Блокеры дневного использования

- [x] `/api/Media/{id}/copies` list / preferred / local / detach / playable / stream  
      (`controllers/copy_discovery/media_copies`, bulk detach рядом)
- [x] Playable → Range на той же pooled session (docs 1.4: NAS + MediaCopies stream)
- [x] NAS pool + unreachable cool-down + background `remember: true` (1.1–1.5)
- [x] Core HTTP / health / db bootstrap / WebSockets `/watcher` `/moving`
- [x] Metadata transfer
- [ ] Smoke на реальной библиотеке (владелец UI) — не автоматизировано здесь

---

## Фаза 2 — Post-3.3.0 perf и хвосты API

### Уже портировано

- [x] JPEG header short-circuit + resized thumb cache
- [x] SQLite `PRAGMA optimize` + desktop `mmap_size`
- [x] Preview-health / media count-by-ids SQL
- [x] Custom-field / country / tag-list / date filters
- [x] Global search: rank before extra fields
- [x] Marker indexes by video and tag
- [x] File-exist checks vs thumb I/O; skip dead drives on backfill
- [x] WebDAV/SFTP pool + cool-down (см. фазу 1)
- [x] Library folder-size cache / limited concurrent walks
- [x] CLIP resident index / vector cache / auto image tagging
- [x] Hamming-band visual-duplicate candidates
- [x] Change-history journal cap + `GET /storage` + `POST /clear`
- [x] File server thumbs path

### Осталось

- [ ] `POST /api/Media/numberOfMediaWithTags` (batch; SPA sidebar)
- [ ] `POST /api/Tag/categoryOrders`
- [ ] Exact playback source label (`282be20e`)
- [ ] Scale measurements for bulk meta editing (`bee4261d`, bench/fixture)
- [ ] Cold start: убедиться, что `/api/ping` остаётся лёгким до Pro / machine-id (`23a5f6a7` — проверить, не обязательно новый код)
- [ ] Tag media counts / sidebar order «в одном запросе» (`4acd64f7` / `1a2380a7`) — связано с missing endpoints выше

---

## Фаза 3 — Deferred-поведение (волны)

| Волна | Тема | Статус |
|-------|------|--------|
| A | Trash `purge` / `purgeExpired` с FS cleanup; library reset asset purge | **Открыто** |
| B | Zip gallery `get-file` per-entry readers | **Открыто** |
| C | Jellyfin / Plex / Emby / Stash **mutating** import pipelines | **Частично** (маршруты есть; DB-mutate deferred) |
| D | Faces / suggest-from-similar float scores; AI quality края | **Частично** (CLIP/Hamming/auto-tags уже есть) |
| E | Legacy LowDB backup migrate; `compactOnOpen`; Drive destinations в original-ops; darwin `diskutil` risk probe | **Открыто** |

Чеклист:

- [ ] 3A — trash purge FS + reset asset purge
- [ ] 3B — zip per-entry get-file
- [ ] 3C — media-server import mutate parity
- [ ] 3D — faces / suggest float scores
- [ ] 3E — LowDB / compactOnOpen / Drive destinations / diskutil

---

## Фаза 4 — Shell (без требования mpv Done)

### Уже есть

- [x] Tray + localized labels + minimize-to-tray
- [x] Notifications / progress bar / dock badge
- [x] Window chrome (min/max/close/fullscreen/drag)
- [x] macOS traffic lights + vibrancy + theme follow
- [x] Native file drag-drop → SPA
- [x] First-run / alternate-port prompt (`port_prompt`, loading until SPA)
- [x] `openPath` через HTTP `POST /api/Task/openPath` (fallback в `shellService` без Electron IPC)

### Осталось

- [ ] App menu + menu action delivery на уровне Electron `appMenu` / `menuActionDelivery` (сейчас tray `build_menu` + SPA actions)
- [ ] Реальный auto-updater (tray `checkUpdates` только шлёт action в SPA)
- [ ] Navigation guard как `electron/navigationGuard.ts` для webview (кроме port_prompt)
- [ ] При необходимости: native Tauri `openPath`/reveal без HTTP (если HTTP окажется недостаточен на Windows/macOS)

---

## Фаза 5 — Native player

- [x] Подход выбран: отдельное окно + Rust host (`crates/mc-mpv`, `player` / `player-frame`)
- [x] Команды `mpv_*` + `window.mpvAPI` через `tauriMpv.ts`; контракт SPA как у Electron
- [x] Opt-in `nativePlayer` / `MC_NATIVE_PLAYER=1`
- [x] macOS: staging libmpv → `<resources>/mpv` (dev: Homebrew / `MPV_LIB`)
- [ ] Windows DLL packaging
- [ ] Settings toggle работает end-to-end в **packaged** сборке → тогда статус **Done**

До Done фазы 5 interim: HTML5 + `/copies/stream` / NAS playable.

---

## Фаза 6 — Процесс и Definition of Done

- [x] Sync model в `rust-backend.md` (Node truth → ручной порт)
- [x] Матрица + inventory script
- [ ] Каждый merge в Node `api/`, влияющий на Tauri → строка в матрице / этом плане
- [ ] DoD области: route(s) + fixture/oracle или задокументированный divergence + `cargo test -p mc-backend` + CHANGELOG при user-visible

Команды проверки:

```bash
npm run rust:api-parity
npm run rust:api-parity -- --fail-on-missing
cargo test -p mc-backend
npm run tauri:dev   # владелец проверяет UI
```

---

## Ближайшие следующие шаги (очередь)

1. Порт `/api/Media/numberOfMediaWithTags` и `/api/Tag/categoryOrders` (закрыть missing inventory).
2. Exact playback source label + bulk-meta scale fixture.
3. Фаза 4: real updater + app menu delivery + navigation guard.
4. Фаза 5: Windows libmpv + packaged settings toggle.
5. Волны 3A → 3B → 3C по потребности продукта.

## Связанные файлы

| Путь | Роль |
|------|------|
| [`docs/rust-backend.md`](rust-backend.md) | Как запускать, layout, feature matrix, perf tables |
| [`scripts/rust-api-parity.mjs`](../scripts/rust-api-parity.mjs) | Diff Node routes ↔ Axum |
| [`crates/mc-backend/`](../crates/mc-backend/) | Rust HTTP API |
| [`src-tauri/`](../src-tauri/) | Tauri shell, mpv, tray |
| [`src/services/tauriShell.ts`](../src/services/tauriShell.ts) | SPA bridge |
| [`src/services/tauriMpv.ts`](../src/services/tauriMpv.ts) | SPA mpv bridge |
| [`electron/`](../electron/) | Эталон shell / mpv N-API |
