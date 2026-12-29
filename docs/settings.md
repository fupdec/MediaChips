# Settings navigation

Settings are organized by task. Existing section links remain supported. Rendering mode is automatic; the old
virtualization preference is no longer shown or used by the card grid.

## Sections

- **General**: language, application behavior, LAN/browser access, password,
  password hint, idle auto-lock and SFW mode.
- **Appearance**: theme, colors, zoom, navigation, cards, filter matching and display, editor display,
  spacing and pagination. The change-history button in the
  top bar is optional and hidden by default; enable it under Navigation. Under Interface,
  disable the context-menu card preview to open a plain menu at the cursor without
  enlarging the card or blurring the background. The preview is enabled by default.
- **Viewing**: system/built-in player, separate window, playback position, view counting,
  transcoding, permanent conversion quality/resolution, transcode cache,
  static/hover previews and image slideshow interval/loop.
- **Library & tags**: tag categories and default category, metadata fields,
  field pinning, media types, chip recipes, quick tags, folder tags and library tag parsing.
  Field pinning and quick tags no longer require an Advanced switch.
- **Media processing**: chapters, automatic image tags, upscale models
  and marker moments.
- **Maintenance**: library preparation and diagnostics, followed by three groups.
  **Data and analysis** contains video parameters, creation dates, file and frame
  fingerprints, semantic search and face recognition. **Creating and improving images**
  contains previews and tag-image upscaling. **Cleanup and reset** contains clearing
  generated images and resetting the library. Each tool is displayed in its own separate card within its group. All sections are always visible and have a square icon to the left of their title.
- **Files, paths & duplicates**: starts with a manual, read-only check of local file availability across the library. Missing files are grouped by folder. A single restore button above the list opens path restoration and fills in the common parent folder when there is one. Available copies count as available; remote-only locations are reported as not checked. Below are five groups. **Moved files and paths** contains four separate cards: Restore paths of moved files, Change root folder in bulk, Find and replace in paths, and Detach copies by path prefix. Each card has its own navigation and search entry. Existing `bulk_paths` links open Find and replace in paths. **Copies and duplicates** contains three separate cards: Find additional copies (scans and history), Match source roots and Find duplicate cards. **How copies are recognized** contains the matching levels and visual comparison settings. **After merging** contains the rules for keeping and merging files. **Verification and auto-discovery** contains separate cards for File verification, Automatic copy discovery and a summary of the fingerprint tasks managed in Maintenance. Existing `duplicate_options` links open How copies are recognized.
- **Sources & import**: watched folders and exclusions, cloud accounts, NAS,
  import options and metadata transfer.
- **Data & backups**: library creation/switching, backups and restore, data folder
  and change history. The **Manage backups** button opens backup management in a dialog.
  The dropdown attached to either **Create backup** button creates a manual backup containing only the database.
  Restoring it keeps the library's current images and media.
- **Plugins**: installation, permissions, status, enabling/disabling, removal,
  and all plugin settings, including scrapers and Plex/Emby/Jellyfin/Stash imports.
  An enabled plugin's card links to its settings at their current location.
  Third-party settings contributions also appear under Plugins.
- **About**: license activation and device management, version and updates,
  support (feedback and diagnostic logs).

## Section spacing

`--settings-block-gap` at the top of `src/components/settings/settingsCards.css` controls the vertical spacing
between settings sections across all tabs, including standalone maintenance panels and group headings.

## Navigation spacing

Extra spacing separates four groups in the settings navigation:
General, Appearance and Viewing; Library & tags, Media processing and Maintenance;
Files, paths & duplicates, Sources & import and Data & backups; Plugins, About and plugin navigation entries.

## Section contents

The active category expands a list of section links beneath its navigation button.
Links follow the section order and use the same destinations as settings search, including
nested processing and files tools and contributed plugin panels. Only the active category shows its contents. Clicking the active category hides or shows its contents.
Activating another category shows that category's contents.
On desktop, search stays above the scrolling navigation and the active category heading sticks
to the top of the list while its contents scroll beneath it.
Maintenance links follow the page order in the same three groups, after library preparation and diagnostics.
Files, paths & duplicates links follow the page order in the same five groups. A group heading is omitted when it would only repeat the single section link under it.
On touch devices the links remain visible without hovering. The current section is highlighted
as the content scrolls, including when scrolling back up or reaching the end of the page.

## Search

The search dropdown floats over navigation without moving menu items. Matching
parts of titles, category names and descriptions are highlighted.

Settings also appear as a separate group in global search (the `/` shortcut),
using the same localized index. Click a result or select it with arrow keys and
press Enter to open its section. Media and tag results remain available. Settings
are excluded while filtering by pinned tags.

Search above the navigation matches section titles and translated control labels
and descriptions, including dependent controls in currently closed sections.
Multiple words must all match. Matching ignores case, accents and Russian е/ё.
Click a result or press Enter for the first result. Escape clears the query.
A result opens and scrolls to its section; dependent controls still follow their
existing enablement conditions. The index does not read user passwords or values.
Available plugin panels are indexed by plugin name and description.

Conversion quality, maximum resolution, all choices and their explanations are
localized in all 13 supported interface languages. These preferences apply to
permanent conversions; the resolution limit never upscales a smaller source.

## Existing links

The section determines the destination, even if an old URL names its former tab:

- `/settings?tab=general&section=video_player` opens Viewing.
- `/settings?tab=appearance&section=appearance_image_viewer` opens Viewing.
- `/settings?tab=appearance&section=appearance_sfw` opens General.
- `/settings?tab=files&section=watched_folders` opens Sources & import.
- `/settings?tab=files&section=folder_tags` opens Library & tags.
- `/settings?tab=files&section=bulk_paths` opens Files, paths & duplicates.
- `/settings?tab=library&section=parse_library_tags` opens Library & tags.
- `/settings?tab=database&section=find_duplicates` opens Files, paths & duplicates.
- `/settings?tab=maintenance&section=detect_faces` opens Maintenance.
- `/settings?tab=maintenance&maintenanceView=missing` and `maintenanceView=duplicates` open Files, paths & duplicates.
- `/settings?tab=database&section=backups` still opens backup management.
- `oshash_backfill` and `content_hash_backfill` still target `fingerprint_backfill`.
- `google_drive` and `nas` select the requested provider instead of the remembered
  provider. They work on initial load and subsequent navigation.
- Plugin section IDs still work after their panels move to Plugins.

Tab-only aliases `tools`, `meta`, `media`, `assignment`, `video`, `files`,
`data_scraper` and `adult` remain supported. Field-pinning queries such as `view`,
`mediaTypeId` and `metaId` remain intact. Existing documentation article IDs remain
available; help navigation and spotlight selectors use the reorganized sections.

## Maintaining navigation

`src/utils/settingsNavigation.ts` owns core navigation, stable section IDs,
destinations, compatibility aliases and searchable translation keys. Keep its
search keys aligned with controls when adding preferences. Do not index runtime
user values. The host relocates known plugin panels without changing the plugin
contribution API. Update `shared/documentation/structure.ts`, translated articles
and this guide when moving a section.

## Automatic image tags

Under **Media processing → Automatic image tags**, choose categories describing
visible content and enable the switch. The opt-in applies to the active library;
Pro/trial access is checked by the server, including on background passes.
People categories are excluded (use face recognition instead).

This first version is a local nearest-neighbor classifier using the existing CLIP
index, not fine-tuning CLIP or the JoyTag experiment. It downloads nothing by itself.
Install the visual search model once using the linked Maintenance tool. The worker
then indexes available image previews and processes existing and new indexed images
in small batches. Missing previews need the existing image-thumbnail generation tool.
Video markers, tag portraits and chip values are not training inputs in this version.

A tag is added only when at least three distinct, very similar labeled image examples
agree unanimously within that category (CLIP cosine >= 0.9; up to 12 voters among
the 80 nearest matches). Filename series and identical visual hashes count once.
Unlabeled examples do not vote against a tag. These are conservative heuristics,
not a calibrated accuracy guarantee; results still need evaluation on real libraries.
Only selected existing categories/tags are used; existing assignments are preserved.

Automatic assignments retain their evidence separately from assignments. They never
become training examples. Removing an automatic tag, including through **Change
history**, permanently suppresses that prediction for that image. History shows the
operation as Automatic image tags. Disabling the switch stops further tagging and
keeps previous results; use history to undo them. Scans and evidence survive restarts
and database backups. New manual labels and newly indexed examples invalidate old
scans automatically. No original media files are modified.

## Virtual scrolling and natural card heights

Virtual scrolling is chosen automatically only for fixed-height minimal cards and
chip views from 1,000 filtered items. It has no Appearance control; legacy stored
`virtualImageGrid` values are retained for compatibility but do not control rendering. Cards with
metadata, lists and timelines always use the regular grid, as do masonry, squares
and grouped sections. Folder virtualization retains its existing fixed-height layout.

Regular media grids mount a bounded first-viewport batch (based on ResizeObserver
width and estimated card stride), then mount the remaining loaded cards three at a
time between paints. Thumbnail visibility/loading and existing page fetching remain
in place. Infinite scrolling fetches pages incrementally and retains appended
cards, including tags, so scrolling back does not lose real-height rows; this change does not introduce hidden range spacers or pretend that its DOM
stays bounded over an arbitrarily long scroll. Distant scrollbar jumps are only
available in the fixed-height virtual modes.

Video media type settings include a marker tag category dialog, also available beside the tag picker in Marker Studio. The library preference defaults to all categories and can be restricted to a chosen set, including an empty set. Existing markers are preserved.

### Custom media types

Each type is a separate library section with its own filters, pinned fields and watched folders.
Choose **Opens as** to reuse Videos, Images, Audios, Texts or Comics processing. For example,
Movies can share video previews and analysis with Videos while keeping its own cards.
**Files** shows an extension badge and opens the original in the default system app, including
text files and ZIP archives. Older custom sections without a kind behave as Files.

**Aspect ratio of images** sets the card picture ratio in cards, minimal and list views. Automatic keeps the ratio
of the chosen kind; the image mosaic and squares ignore the setting. Pictures are letterboxed, not stretched.

When selected sections share an extension, the first in menu order receives the file.
Only empty custom sections can change kind or be deleted. Cards in Trash still count.
