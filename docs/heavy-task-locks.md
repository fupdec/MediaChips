# Heavy task locks

Heavy user-started operations (imports, moves, preview/hash/codec/CLIP passes, face detection,
auto chapters, batch scrapers, library reset, marker clip export) must not run twice or next to
an operation that competes for the same resources.

## Rules

`shared/heavyTaskConflict.ts` lists every kind with its resource groups
(`exclusive`, `files`, `processing`, `ml`, `metadata`). Two tasks conflict when they are the same
kind, when either is `exclusive`, or when they share a group. UI and server use this one table.

## Client (one tab)

- `useTasksStore().acquireHeavyTask(kind)` claims a local slot, then a server lease; release the
  token in `finally` with `releaseHeavyTask`. It returns `null` (and shows a notice) when blocked.
- `useHeavyTaskLock(kind)` / `<HeavyTaskBlockedHint>` disable start buttons and say what to wait for.
- File moves queue behind each other (`fsOperationsQueue`), so they pass `ignoreSameKind`.
- Automatic work (thumbnails of visible cards, background scene identification) and runs over a
  single file do not take a slot.

## Server (all tabs and devices)

- Every request carries `X-MediaChips-Client` (random per page load, `src/services/clientInstance.ts`).
- `api/services/heavyTaskLeases.ts` keeps leases. A lease only blocks **other** clients: a tab
  already blocks its own conflicts, and its nested requests (the library health fix calling the
  preview stream) must not trip over its own lease. Callers without the header block everyone.
- Client leases: `POST /api/background-tasks/heavy-leases {kind}` → `201 {token, ttlMs}` or `409`;
  renewed every 30 s (`/renew`), expire 3 minutes after the last renewal, `DELETE` releases.
  Multi-request flows (imports, scrapers, the smart wizard) are only covered this way.
- `requireHeavyTaskSlot(kind)` (`api/middleware/heavyTaskSlot.ts`) guards the stream endpoints in
  `Task.routes.ts` and `LibraryReset.routes.ts`: it holds a lease while the response is open and
  answers `409 {code: 'heavy_task_busy', kind, blockedBy}` otherwise.
- `GET /api/background-tasks` returns `heavy`: kinds other clients run, so their buttons are
  disabled ahead of time.

The locks coordinate clients; they are not a security boundary (the header can be spoofed).
