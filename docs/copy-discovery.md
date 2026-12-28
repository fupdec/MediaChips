# Background discovery of existing copies

## Matching source roots

Open **Settings → Files, paths & duplicates → Match source roots**.
Choose the **Previous location** saved in the library and the **New location**
where the files are now. Either side can be a local folder, a NAS/WebDAV connection
or cloud storage, in any combination, including two NAS connections or two local
folders. Preview the matches, then confirm.

The previous location does not need to be available. Its paths and file information
come from the library; only the new location is checked. Files are paired by
relative path and byte size. Cloud storage uses file IDs, so files previously stored
in the cloud are matched by their saved filename and size; ambiguous matches are
not linked. The hash of every file is not computed; an optional sample compares
files in the new location with fingerprints saved in the library. If no fingerprint
was saved, that sample uses the relative path and size.

**Allow non-strict matches** is off by default. It needs no fingerprints and pairs
files in this order:

1. The same relative path. Letter case and Unicode form may differ. If the byte size
   differs, the file is attached as another version of the card, not as an identical
   copy. Empty files are never linked this way.
2. The same filename and byte size in any subfolder of the new location. Among several
   candidates, the one sharing the most parent folders wins; a tie is reported as
   multiple matches and is not linked.

A filename alone is never enough. Finding moved files lists the whole new location,
so the preview can take longer; subfolders that cannot be read are skipped. The
preview shows these matches separately. The optional sample still compares files of
equal size with saved fingerprints. Later imports into mapped roots stay strict, but
recognize paths that were already linked.

Each matched card keeps its metadata and gains the second path. A later WebDAV
import or catalog refresh does not create another card for a relative path that
already belongs to a mapped root. Size mismatches, missing files and occupied
paths stay in the report and are not linked silently. You can prefer the mount or
the connection for opening; if the preferred root is unavailable, another live
path of the same card is used. User files are not moved or deleted.

**Replace root** is for a folder that is now connected another way, for example a
local mount that became a WebDAV connection. Saved paths are rewritten in the
database in one transaction, so the time does not depend on network speed or
library size. Up to 12 files are looked up by path and size; if none is found,
nothing changes. The same check picks the Unicode form of file names used by the
new location. Cards keep their metadata, fingerprints and folder chips. Chips
inherited from the old folder are stored on the cards; new files in the new folder
do not inherit them. The version of a remote file is saved when it is first opened.
Paths already used by another card stay unchanged. Watched folders are not switched.
Only local folders and NAS/WebDAV connections are supported, because cloud
providers identify files by ID. To go back, swap the locations and replace again.

Changing the mount point of the same local volume still only rewrites stored
paths. That remap is separate from matching `/Volumes` to WebDAV, which adds a
second way to open the same storage.

When a newly connected NAS, cloud account or scanned folder already holds many
files with the same relative path and byte size as an existing library folder,
MediaChips suggests matching those roots. The threshold is at least eight matches
and half of the smaller listing. The suggestion never maps roots or imports files
by itself. Dismissing a pair remembers that choice.

An unowned file matching one card is still linked automatically when that card
has a readable location. When a check finds several such copies, they stay
proposed until you link all of them, only the selected files, or skip. Skipping
remembers the rejected match for that file version.

If the matching card has no readable location, the found file is a moved
original. MediaChips shows the unavailable path and the new path and waits for
you to confirm relink. The card path is not rewritten, and the file is not added
as a copy of the dead path, until you confirm. User files are not moved or
deleted.

Import, NAS/cloud refresh and folder scans look up known content by size and the
library comparison method before creating a card. A repeated import of the same
bytes attaches a location to the existing card. Two existing cards stay separate
and produce a merge proposal: you choose the surviving card, both files stay as
copies, and declining keeps both cards. A dismissed pair is offered again only
after the file version changes.

Find missing treats a card as present when the main path or any verified copy is
readable. A folder scan does not offer a verified copy as a new import.


Open **Settings → Files, paths & duplicates → Find additional copies**,
or expand **File copies** in a media card. Enter one server folder or
file path per line and start the background search. A card-level search targets
that card. The settings search considers every active card, across media types.

Local paths refer to the MediaChips server, including disks mounted there. Remote
folders/files can be entered as `nas://<connection-id>/<relative-path>` or
`gdrive://<folder-or-file-id>`. Discovery reads selected search scopes. Automatic
triggers use the same queue, verification methods and attachment rules.

## Automatic launches

The three switches under **Files, paths & duplicates → Verification and auto-discovery → Automatic copy discovery**
are enabled by default and can be changed independently:

- **Find copies when a known source returns** checks selected local search roots
  and watched folders on the server every five seconds. An unavailable path becoming
  available, or a changed device/inode at the same path, queues discovery. The stored
  baseline survives restarts. An initial manual check already covering a root is
  not duplicated. NAS credential replacement and successful Drive OAuth reconnection
  also notify discovery for that connection's selected roots.
- **Find copies after import** receives successful local single/bulk imports and
  NAS/Drive imports. New references also request a check of known search scopes.
  Explicitly imported folders are remembered; individual file notifications are
  transient and do not expand a selection to its parent directory.
- **Find copies when folders are updated** receives completed source reconciliation,
  successful first-page NAS/Drive browser refreshes, local watcher full scans and
  settled create/change events. The discovery worker performs its own complete
  inventory before attachment. A failed/cancelled reconciliation does not notify it.

Known scopes come from manual discovery selections, selected bulk-import folders,
currently enabled watched folders and saved source-catalog roots. Reconnecting one
scope can recheck other known scopes whose previous reference was offline. Unrelated
volumes are not traversed. Local exclusions and literal bulk-import exclusion
fragments are carried into the queued scan. Stopping watch for a folder removes its
watch-only scope; scopes explicitly selected for search/import remain known.

Callbacks only journal metadata notifications; they do not hash or download originals.
Notifications debounce for two seconds, with a ten-second maximum delay for a continuous
burst. A request received during a running job keeps a newer generation and creates
one follow-up after that job finishes. Pending notifications survive restart. Work
for different connections is split into separate jobs so an unavailable NAS does not
invalidate a local inventory. Known disconnected local roots wait for availability;
permission failures and probe timeouts preserve the previous observation. Failed or
stopped jobs do not retry endlessly without another event or explicit retry.

Each job displays why it started: import, folder update or source availability.
Disabling a switch prevents new launches of that kind, including notifications still
waiting for debounce; jobs already submitted retain their usual Stop action. Automatic
reconnect detection runs while the server is up, independently of a browser connection.
Live local file changes use the existing folder watcher lifecycle. Scheduled remote
reconciliation continues to use the existing server-side catalog schedule.

Local volumes are recognized by a persistent volume ID, not only by the current
path. If a known disk returns under a different mount point or drive letter,
MediaChips rewrites stored local paths for that volume and then searches the
selected roots. Cards, copy links and fingerprints stay in place. User files are
not moved or deleted. Two simultaneously mounted clones with the same ID are left
unchanged so their files are not mixed. A missing volume keeps every card and
copy row; paths are updated only after that volume is observed again.
Existing cards remain separate; these triggers do not add automatic metadata-card merges.
Schema migrations `0040_copy_discovery_triggers`, `0041_copy_discovery_automation`
and `0058_local_volume_identity` preserve old manual jobs and add the persistent
notification, observation and volume-identity state.

## Verification and recovery

The server first lists metadata and exposes candidates of the same exact byte
size, independently of their names. It indexes both primary originals and retained
copies. It then reads and compares candidates in the background. Missing stored
fingerprints are computed from a readable reference; an offline primary does not
prevent using another retained copy of that card. Unsupported files, temporary
`.mediachips-*` / `.part` files and local symbolic links are skipped.

The library's existing full-verification setting is captured when a job is created.
The default compares size and oshash, reading the first and last 64 KiB of large
files. Files of at most eight bytes use SHA-256. Strict mode compares full SHA-256
and reads all bytes of each required file. Sampled matches retain their explicit
oshash method; they do not inherit full verification from a reference. Existing
SHA-256 evidence is preserved for the same observed version, and strict comparison
must agree with the card's retained full-hash evidence, even if those files are
currently offline. Unchanged reference reads are reused within the running job.

An unowned file matching one card is automatically added to that card's copies.
Several matches from the same check stay proposed until you link or skip them.
The reference and new copy are checked again for version changes before commit.
Unavailable possible reference cards prevent an assumption of uniqueness. Multiple
possible cards appear with their names and paths; selecting one queues a fresh
comparison against that card. Files already owned by a card are reported as already
cataloged. Existing cards are never automatically merged. No original bytes, titles,
chips, marks, ratings or playback preferences are removed or rewritten by discovery.

**Stop** aborts active reads and leaves completed attachments in place. **Continue /
retry** rechecks the inventory and retries pending/failed files. Closing the dialog
or refreshing the browser does not stop work. Jobs, item states and comparison
methods are saved in the library database by migration `0039_copy_discovery`.
After a server restart, unfinished jobs resume and completed attachments are not
repeated. A changed file fails its old attempt and is observed again on retry.
Incomplete directory listings never proceed to automatic attachment.

**Unlink and ignore this match** removes the registered copy without deleting its
file. The rejected `(path, observed version, card)` association is remembered so a
later discovery does not recreate it. A changed source version may be proposed
again. The last retained copy remains protected by the existing unlink operation.

One discovery job runs at a time. It shares source locks with managed original
operations and catalog updates, so a move or transfer cannot race attachment.
Library/connection changes and stale catalog snapshots prevent late publication.
The current limit is 32 input roots and 100,000 discovered media files/directories.
Expand check history and the results of a check to review individual files, select candidates or undo attachments. The UI shows the latest 20 jobs and up to 200 results per job, prioritizing conflicts
and errors; counts include all items. Remote validation uses adapter fixtures, not
live NAS/Drive interoperability tests.

## API

- `POST /api/copy-discovery/jobs` accepts `{roots: [{key, connectionId?}], mediaId?}`
  and returns HTTP 202. Local keys must be absolute. Remote keys follow the source's
  existing format; connection IDs resolve through the existing credential store.
- `GET /api/copy-discovery/jobs` lists recent jobs; `GET .../jobs/:id` reads one job.
  Responses include method, phase, automatic `triggers`, per-state counts and bounded item results.
- `POST .../jobs/:id/cancel` stops a job; `POST .../jobs/:id/retry` retries it.
- `POST .../jobs/:id/items/:itemId/choose` accepts `{mediaId}` for an ambiguous item
  and queues revalidation. It only accepts one of that item's reported candidates.
- `POST .../jobs/:id/items/:itemId/undo` unlinks a successful automatic attachment
  and remembers the rejected association.
- `POST .../jobs/:id/proposed/accept` and `POST .../jobs/:id/proposed/skip` accept
  `{itemIds?}` for a batch of proposed matches.
- `GET /api/source-mapping/matches` lists pending root suggestions.
  `POST /api/source-mapping/matches/refresh` looks for overlapping sources.
  `POST /api/source-mapping/matches/:id/dismiss` remembers that the pair is not the same storage.

Coverage: `mediaSources/copyDiscovery.test.ts` exercises discovery, ambiguity,
verification provenance, cancellation, restart, incomplete scans, library changes,
source locks, remote ranged reads and HTTP operations. The scan-folder tests cover
single renamed candidates without a media-type selection. `copy-discovery.spec.ts`
checks the settings flow, persisted results after reload and undo in the browser.

Automation coverage: `copyDiscoveryAutomation.test.ts` exercises debounce, restart,
follow-up generations, reconnection, settings, exclusions, disconnected-root fairness
and source removal. `migrateCopyDiscoveryAutomation.test.ts` covers old queues and
schema-repaired migration recovery. `copyDiscoveryVolumes.test.ts` covers the same
volume, a new mount path, a missing volume and a returned volume on temporary
directories. `migrateLocalVolumeIdentity.test.ts` covers the volume-identity
upgrade. Watcher tests preserve create events during ongoing writes.
`copy-discovery-auto.spec.ts` verifies saved switches and a real
bulk import that automatically attaches a copy from a previous search scope.
