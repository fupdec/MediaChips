# Changelog

All notable changes to MediaChips are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Changed

- Update music-metadata, which now names audio codecs as FFmpeg does: IMA ADPCM and 20-bit WAV files get the right codec, some WAV files with damaged tags are read without ffprobe, and Ogg Vorbis files show their actual average bitrate.

## [4.0.1] - 2026-12-30

### Fixed

- Reduce idle CPU use and stalls on Windows while keeping automatic drive-letter detection for local libraries.

## [4.0.0] - 2026-12-30

### Added

- The player shows 180° and 360° VR videos as an ordinary flat picture. Turn it on in the playback settings menu and choose how the two eyes share the frame; drag to look around, use the wheel or a pinch to zoom. VR videos are recognised automatically by the metadata in local files or by marks in the file name such as `180_LR` or `360_TB`; your own choice, including Off, is remembered for each video and always wins. In the separate window such a video plays in the HTML5 player instead of mpv, and goes back to mpv when VR is turned off.
- The media Inbox has a Folders tab: pause or resume a watched folder, choose the media types to watch in it, or remove it from the list. The same actions are in the Folder menu of each group of new files. Groups show whether their folder is watched, and paused folders are listed above them with a button to resume.
- Custom library sections can use video, image, audio, text or comic processing, or open files in the default system app.
- Custom library sections have their own aspect ratio for card pictures: automatic, a preset or your own width and height.
- The inspector can edit a tag’s main image the same way it already edits a video thumbnail.
- Select markers with a drag rectangle or modifier clicks and edit their text, icon or tag together.
- Bulk editing now shows expandable field summaries with search and a filter for changed fields.
- Right-click the inspector sticker pile to open the selection context menu without zooming a grid card. Dragging the pile, or any selected card, carries the whole selection: tag cards drop every selected tag onto the tray or another card, and the drag preview is a pile of stickers instead of one card.
- On media card grids, tag pages and the folder browser, drag a rectangle from empty space in the main window to select items. Hold Cmd/Ctrl to invert the items the rectangle touches. A drag that starts on a card still moves the file or a tag chip. While dragging, the pointer stays the default arrow. In selection mode, a click on empty space clears the selection and leaves the mode on. On virtual grids, the rectangle also selects items that are not currently mounted. On the folder page the rectangle selects folders, files and media together. After the drag, the selection cursor stays on the last item and the selection shortcuts keep working, including Delete for selected folders and files.
- Bulk editing can raise or lower the rating each selected item already has, and add tags found in file or folder names.
- Bulk editing has a Files tab for media: rename the selected files by a template, find and replace, clean up names, or move them into folders and subfolders.
- The bulk editing dialog lists the media that will change, with new names or tags, and says why some files are skipped.
- Bulk edits can be saved under a name and used again for another selection.
- When global search finds nothing, it looks for a tag whose name or synonym sounds like the query (typed by ear, in another alphabet or with a typo) and says which name it used.

- Turning forward from a spread to a single page now lifts the outer page from the spine.

- The comic reader recognizes consecutive trackpad swipes during inertial scrolling and smoothly brings the cover back over a spread.

- Single pages show a softly shaded paper back and fade away as the next spread opens.

- The comic reader adds flexible page turns that follow the mouse or lift from the lower corner on swipes, adapted from [OpenComic](https://github.com/ollm/OpenComic) with mouse and trackpad swipes, a 2× magnifier, mouse dragging, zoom around the pointer, direct page entry and an option to pair the first two pages in comics without a cover.

- 1–5 (or Shift + 1–5) rates the current media in the player or the selected media cards in the library, and Shift + 0 clears the rating. A short on-screen hint confirms the change.

- The player control bar's file actions menu starts with rating stars, a favorite button and Edit, separated from the other actions by a divider.

- Videos the in-app player cannot play can open in the separate player window automatically. The switch is in the player error message and in Settings → Viewing → Video Player of the desktop app.

- The player error message can also make the separate window or the system player the default for all videos. Choosing one player turns the other one off.

- When the in-app player cannot play a local video, the error message includes the "Open unsupported videos in the system player" switch from Settings.

- With no tabs open the app bar buttons may take the full width of the header, so more of them are shown with labels instead of going into the More menu.

- Missing-file notifications let you specify a new location or move the card to Trash. File checks warn about disconnected drives and allow moving selected missing cards to Trash with restoration.

- Saved Plex, Jellyfin and Emby servers can be deleted together with their token or API key. Imported media stays in the library.

- Manual backups can save only the database, without images and media, from the dropdown attached to the create backup button. Restoring such a backup keeps the library's current images and media.

- Related tags in Tag Spotlight show a preview on hover and an enlarged tag card beside the context menu.


- Duplicate search and merge settings now show icons for both dropdown options and selected values.

- Files, paths & duplicates can check local file availability across the whole library and shows the status of fingerprint indexing.

- Click a step number or checkmark in library preparation to expand or collapse that step.

- Stop automatic NAS previews and metadata from Tasks and re-enable them in Settings → Sources for each library.

- If a card has no readable location and the same file is found elsewhere, MediaChips asks you to confirm relink. The card path is not rewritten until you confirm, and the file is not attached as a copy of the dead path.

- Import and folder refresh look up known content before creating a card. The same bytes under another path become a location of the existing card.

- When two cards share the same bytes, MediaChips shows a merge proposal. Both files stay as copies of the card you keep. Declining leaves both cards in place.

- You can match a local NAS mount to the same WebDAV or NAS connection. Existing cards gain the second path by relative folder and size, without a full re-import or hashing every file. Import and folder refresh reuse those cards. You can choose whether to open files through the mount or the connection.

- When another source already holds many files with the same relative path and size, MediaChips suggests matching those roots. The suggestion waits for you; dismissed pairs are not offered again.

- Match source roots has an optional non-strict mode that does not need fingerprints. It also links moved files with the same name and size, and adds files with a different size at the same relative path as another version. The preview lists these matches separately.

- Match source roots can replace a root: when the same folder is now connected through WebDAV, NAS or another path, saved paths are switched in one step after checking a few files, without going through the whole library.

- You can stop a source-root match, preview or suggestion search while it is still running.

- The control deck's buttons (sort, group, appearance, filters) move to the app bar when the deck scrolls out of view on media, tag, folder, marker and gallery pages. Filters or appearance opened from there show only their own panel, and the buttons stay in the app bar until you are back near the top.

- In a wide app bar the control deck's buttons are shown with their labels, like the other buttons there; in a narrower one they stay icons.

- The buttons fade out in the control deck and fade in in the app bar with a short move up, and come back the same way; with reduced motion in the system settings they still move at once.

- On phones the header hides while you scroll down and returns when you scroll up, together with the bottom bar.

- Copy discovery remembers a persistent ID for each local volume. If a disk comes back under a different folder or drive letter, known cards and copies are found at the new paths without rewriting them by hand. Files are not moved or deleted.

- Comics on NAS, WebDAV and cloud sources can be opened in the built-in reader. CBZ and CBT pages are read without downloading the whole archive; CBR and CB7 use a temporary copy inside the library cache.

- Library search now locates cards in the current grouped order on the server and scrolls virtual rows into view. Saved views retain required filters and zero duration limits. Bulk rating validation, touch previews, mobile scroll behavior and selection toolbar sizing have been tightened.

- Global search can show a media result in the library without opening it. Enter and a click still open the item. If filters hide the card, the app asks before opening it without those filters and can restore them.

- **Comics** — a new built-in media type for CBZ, CBR, CB7 and CBT files (turn it on in Settings → Media types). Cards show the cover, the series and issue from ComicInfo.xml, the page count and how much has been read. The built-in reader has single-page, two-page and vertical layouts, left-to-right and right-to-left (manga) reading, page thumbnails, zoom, full screen, keyboard, wheel and swipe control, and remembers the page, the layout and the direction of every comic. Comics can be sorted by series, pages, year and last reading, filtered by series, authors, publisher, genre, year and finished state, found by the text of ComicInfo.xml, marked as read or unread, and continued from the home page. Comics on this computer, a NAS (SFTP, FTP, FTPS, WebDAV) or a cloud source (Google Drive, OneDrive, Dropbox) can be read. ZIP and TAR pages are read in parts; RAR and 7z are copied into the library cache first. Password-protected archives are not supported.

- Move history and guarded restore for new tag organization runs. Both directions require a single volume with hard links and never fall back to copying.

- Organize by tags now previews local file moves, explains skips and lets you exclude files before confirming. Missing tag folders are created during the move.

- **AI video upscale** — for videos in the library (card menu → File operations → AI upscale…): a free local Real-ESRGAN engine restores and enlarges old low-resolution videos 2×, 3× or 4× on the GPU, in a fast video mode or a slower detailed mode. The result is saved as a new MP4 next to the original or in a chosen folder and can be added to the library as a new card; the original is never changed. The engine (about 50 MB) is downloaded on the first run, and jobs keep running in the Tasks panel after the dialog is closed.

- Trial export in AI video upscale: upscale 1, 2, 5 or 30 seconds or one minute from the middle of a video to check the quality and the speed before the full run, then see how long the whole video would take and start it from the same dialog. The clip is saved next to the result and is not added to the library. The upscale dialog now looks like the rest of the app (sections, segmented choices for the mode, factor, codec and trial length, a switch for adding to the library), keeps the video and its resolution in view while scrolling and remembers the last settings, and its notification card shows the engine download and upscale progress with buttons to cancel the download or the upscale and to reopen the dialog, also after the page is reloaded.

- Model catalog for AI video upscale: Settings → Processing → AI upscale models lists ten free models (Real-ESRGAN General and its denoising variant, LSDIR Compact, AnimeVideo 2×, HFA2k, LSDIR+C, Nomos8k SC, NMKD Siax, UltraSharp, Remacri) with a short description, speed, size and license of each, and lets you download or delete them. The upscale dialog gets an "Other model" choice where any catalog model can be picked and downloaded right away; a model that is not installed yet is downloaded on the first run. Fast mode now uses Real-ESRGAN General v3 and Quality mode uses 4x HFA2k, both of which give visibly sharper results than before.

- Custom models for AI video upscale: import your own Real-ESRGAN-compatible ncnn models (`name.param` + `name.bin`, or a ZIP with them) in Settings → Processing → AI upscale models, or copy them straight into the models folder shown there. The scale is read from the file name, broken or incompatible files are listed with the reason, and the models can be chosen under "Other model" in the upscale dialog, also for the test frame and the trial export.

- Originals from NAS and cloud sources can be downloaded to your device, and a card with several file copies lets you choose which one to download, transfer, rename, move or delete. Every copy in the File copies list has its own download and operations buttons.

- Working with originals and file copies is quicker: each copy shows its size on disk and has buttons to copy its path and open file operations, its menu opens transfer, rename, move or delete directly, and duplicate review can open Manage originals for a whole group. Long paths are shown on one line with the file name and the closest folders kept visible; the full path appears on hover or keyboard focus. The saved-sources list in copy search shows an icon and the folder of each source.

- Folders can be picked in the built-in folder browser instead of typing the path: in Manage originals (on the server, a NAS connection or Google Drive), when adding a local copy to a card, editing a file path, replacing paths in bulk and searching for missing media.

- Dialogs with a form ask before dropping unsaved input: tag category and field settings, media types, playlists, saved filters, tabs, watched folders, NAS and cloud connections, and editing from the player.

- The inspector asks before unsaved edits, including a bulk edit draft, are lost by switching to another card, changing filters or leaving the page; you can go back to the edited cards or continue without saving.

- Enter saves simple dialogs, and Ctrl/⌘+S saves in every editing dialog, including non-Latin keyboard layouts.

- Moving files can be stopped and continued; files that were not moved are listed with reasons, stay selected, and can be retried or saved under a different name.

- Restoring and permanently deleting many Trash items shows a counter and can be stopped.

- Deleting many tags, markers and playlists runs as one server job with progress, stop and retry.

- Configure visible video marker tag categories from Marker Studio or the Video media type settings.

- Optional automatic system-player playback for unsupported local videos; the built-in player starts transcoding when the browser reports an unsupported video codec or container.

- The bulk editing dialog shows the current values of the selected items under each field, previews the result (what is added, removed or replaced and how many items change), and warns when a chosen mode has no value.

- Selecting several cards opens a compact bulk editor right in the inspector; the selection stays after applying, so further edits can follow.

- Bulk edit for tag fields can remove selected tags from all chosen items without clearing the rest of that field (new Remove mode next to Add).

### Changed

- The TPDB button in the video editor has two halves: TPDB opens the scene search where you choose what to transfer, and Auto applies the match without asking. The "Apply exact matches automatically" setting is gone, because the manual search no longer applies anything by itself.
- When a dialog header runs out of room, split buttons such as TPDB fold into one button with a dropdown menu.

- Dialog headers keep the tone gradient and no longer show a coloured stripe along the top.
- The media Inbox window is wider, and long file names use the full row.
- The dialog for adding a media type shows how files open as cards with descriptions, keeps the icon next to the name and suggests extensions for the chosen kind. Editing a custom media type uses the same cards; built-in types no longer show this choice. The icon button sits before the name there too.
- The dialog for a metadata field or tag category uses the same layout: the icon before the name, outlined fields and field types as cards with descriptions. An icon you picked stays when you change the type.
- Media types in Settings are shown as cards with their icon and extensions, and types hidden in the navbar are marked.
- The inspector no longer shows the tag picture slot and size under the preview.
- In the inspector, only stickers without previews fade with depth. They use muted three-color gradients.
- Removed the top padding from the sticker pile in the inspector.
- Bulk editing groups search and filters with the tabs and shows wide tabs for choosing an operation beside each expanded field name. Value inputs and rating adjustments appear below the operation tabs.
- The inspector uses a shorter selection pile for wide previews and keeps the full height for portrait previews.
- In selection mode the count of selected items sits first on the toolbar, before Unselect.
- When one item is open in the inspector, the preview uses the same card crop and missing-picture tile as the card: letterbox or fill by type and view, initials for a tag, or the media type icon.
- The inspector shows selected cards as a pile of mini cards when several items are selected. Each sticker is the card picture only, with the same preview crop and missing-picture tile as the card, and a rim around the sticker edge. The last selected card sits on top. The first card can sit off-centre, and the second lands away from it so more of that card stays visible. Cards already in the pile keep their place, and each later card lands on top at its own random spot. The pile draws up to sixty stickers: the top ten keep their pictures, and up to fifty underneath are filled with a muted random gradient. The pile uses the full width and height of the panel, with room for softer shadows. Newly selected cards fade in on the pile, and that fade is quicker. Cards already in the pile stay where they landed. The count stays on the pile badge; the "Selected: N" line under the pile is gone.
- In the file context menu, Copy now comes before Open file's folder.
- Cards fanned behind the lifted card in a multi-selection context menu show only the picture, without the title band, and keep a rim around the picture edge.

- Video upscaling cards now show model names, sizes and download status separately, with clearer Russian descriptions.

- In the player, B creates a bookmark and Shift + B creates a favorite mark, replacing the previous 2 and 1 shortcuts.

- Unsupported videos open faster in the system player or separate window: AVI, WMV, FLV, MPEG, MPEG-TS, RealMedia and similar files, and videos whose saved codec is known to be unsupported, are no longer analyzed first.

- A video opened in the system player, mpv or IINA now has the Playing badge on its card. The badge stays until another video opens or the video's duration passes, because MediaChips cannot see when that player is closed.

- The player error message is redesigned: the problem and file details come first, then a group for each player with its play button and its switches for all videos or only unsupported ones, then other actions.

- The "Customize appearance" button is now called "Customize", since its panel covers more than appearance.

- Toolbar button labels name an action, such as "Create gallery" instead of "New gallery"; the Russian, Polish, Turkish, Korean and Traditional Chinese labels for grouping or filtering follow the same rule.

- When filters are active, the full filter button in the app bar shows their number in a badge and the compact icon button shows a dot in its bottom right corner.

- The control deck can no longer be pinned to the top of the screen: it always scrolls away with the page, and its pin button and the Sticky control deck setting are gone. Only the panels opened from the app bar stay under it.

- Local AI (the Qwen language model) is removed, together with its chat, settings and download. Filters still understand short requests such as “favorite, rating > 4”, now by rules and without a download. AI help in Regex Builder, category settings, global search and Tag Spotlight is gone. Semantic search, automatic tags, faces and upscaling are unchanged. An already downloaded language model (about 1 GB) is deleted automatically after the update.

- Remote file paths show readable spaces, punctuation and Unicode characters. The file copy menu also lets you copy the original URI.

- Removed the obsolete inspector editing switch from Appearance settings. Ratings, tags and metadata remain editable in the inspector.

- Clarified how linking copies differs from replacing folder paths in source mapping.

- Save for offline now appears as an icon on the remote file row, without a duplicate source badge.

- Settings navigation no longer expands category descriptions on hover. Clicking the active category hides or shows its subsections, and activating another category shows that category's subsections.

- Primary file and remaining files dropdowns in duplicate merge settings use the same compact frosted style.

- Match source roots links any combination of local, NAS and cloud sources, even when the previous location is unavailable; only the new location is checked.

- Source selection and dropdown menus in Match source roots use compact single-line options and the frosted style of the context menu.

- Media type and matching mode dropdowns in duplicate card search use the same compact frosted style.

- Maintenance cleanup sections use the primary color for icons and progress bars, while delete buttons and warning triangles remain red.

- Library cleanup has more space between the media section and the tags and categories section.

- File availability results show color-coded summary cards with percentages and a clearer list of folders, with one restore button above the list.

- Files, paths & duplicates is the first section in the settings navigation group with Sources & import and Data & backups.

- Maintenance tasks always show progress bars alongside percentages, with subtle colors indicating each task's status.

- Duplicate recognition and merging settings use the shared settings design, and segmented tabs stack vertically when there is not enough horizontal space.

- The frame comparison setting in duplicate options uses the same background as the surrounding section.

- Maintenance tools in each group are displayed as separate sections.

- Duplicate settings are organized into separate groups for recognizing copies, merging and verification, with independent cards for file verification and automatic copy discovery.

- Copies and duplicates settings now show copy discovery, source-root matching, duplicate search, duplicate options and fingerprint status as separate sections.

- Moved files and paths settings now show restoring moved files, changing the root folder, replacing text in paths and detaching copies as separate sections.

- Library preparation step titles link directly to the corresponding settings; nested task lists are shown only for steps with multiple tasks.

- Moved-file search now has compact fields with persistent labels and grouped folder and search buttons.

- The Saved sources menu in copy discovery now uses the compact frosted menu style.

- Enabled metadata fields now have rounded ends to match the available fields.

- Maintenance groups tools into data and analysis, image creation and improvement, and cleanup. Maintenance and file settings show all sections directly, with square icons to the left of their titles.

- Moved file restoration, path editing, copy discovery and duplicate management are grouped in Files, paths & duplicates, with clearer names and descriptions.

- AI upscale model settings have a minimal layout, with explanations in tooltips and only relevant model actions shown.

- Library cleanup highlights the actions that delete all media or all tags and categories with a warning icon and a red border.

- Removed the simplified view and its settings switch. Everyone now sees the full interface, regardless of their previous setting.

- Relinking an unavailable file now uses a compact button with a shorter label, leaving more room for the file path.

- Settings sections have consistent spacing across all settings tabs.

- Show the Files & copies description directly below the settings page title.

- Show the active data folder path with copy and open buttons in Database settings.

- Files & copies has three compact sections for finding copies, editing file locations and matching source roots, with compact scan history and results, candidate menus and explanations in tooltips.

- Settings navigation places related sections together, with extra spacing between groups.

- Settings → Catalog & tags is now named Library & tags.

- The metadata transfer settings section shows import and export options, supported formats and a link to the library.

- Watched folder explanations are now in the built-in documentation, opened by the help button next to the section title.

- The right column on the Settings page sits slightly higher on desktop.

- The active category in the Settings navigation is highlighted with a background.

- Group Files & copies into discovery and path management, with per-file actions in scan history and one Edit paths button for folder and text replacements.

- Files & copies now shows separate banners explaining when to change a root folder or replace text in paths.

- Settings → Processing → AI upscale models is more compact: catalog rows are denser, and the longer notes sit behind info buttons.

- Files & copies is one scrolling list of path edits, extra copies and source-root matching.

- Maintenance keeps library preparation and diagnostics together with the matching tools in health-guide order: previews, fingerprints, codec data, CLIP, faces, duplicates, tag-image upscaling and missing files. Media processing keeps chapters, and automatic tags. Old Maintenance links still open the matching section.

- Match source roots is laid out as two sides: the local folder and the saved connection. You can pick mounted volumes, browse folders, preview matches as counts, and see which files will not be linked.

- Finding several copies of existing cards now asks whether to link all of them, only the selected files, or skip. A single unambiguous copy can still be linked automatically. Two existing cards stay separate until you confirm a merge.

- Find missing treats a card as present when a verified copy is still readable. A folder scan does not offer a verified copy as a new import.

- Finding file copies uses one block: the path list, saved sources, folder picker and start button are together. Choosing a saved source adds its path right away; the folder button next to it opens that source.

- Docker and NAS start with one command: `docker compose up -d`, then open the page and set a password. Media folders are mounted as `/media/...`.

- Docker Compose has one setting for who can reach the port. The default still lets phones on the same Wi-Fi in (over IPv4); `MEDIA_CHIPS_BIND_IP=127.0.0.1` keeps it on this computer, for an HTTPS reverse proxy or a server with a public IP. See "Network access" in DOCKER.md.

- The Docker image is smaller: it uses the system ffmpeg and ffprobe, drops UI packages already bundled into the web app and native libraries for other platforms, and no longer copies `/app` into a second layer just to change ownership.

- The Docker image no longer includes the browser and WebAssembly builds of ONNX Runtime and Transformers.js (about 109 MB). AI search, translation and faces use the native runtime as before.

- The Docker image no longer includes the OpenGL drivers that came with the system ffmpeg (about 160 MB). The ffmpeg build and its codecs are the same.

- Image thumbnails, crops and tag pictures are made by one image library (sharp) for every format. BMP files, which sharp cannot open, are decoded by a small separate package, so their thumbnails now match the quality of other formats. Jimp is no longer bundled.

- OneDrive and Dropbox are no longer marked as beta.

- Country flags, resolution, rating and favorite marks on cards appear at once, without animations, and no longer grow to their size when a page of cards opens.

- Hover frame previews on video cards keep the poster visible until the frames are loaded, dissolve into them and start on the frame under the cursor. Clicking a frame bar at the bottom of the preview opens the built-in player at that frame, and a tooltip shows its time. A click elsewhere on the preview opens the video as usual; the rating and duration rise as the bars slide in from below, with a gap that scales smoothly with the card size, and the frames stay visible while the cursor is on the rating or favorite button.

- Saved views remember quick filters such as favorite, unwatched, rating, search, added days and duration, and restore them separately from the regular filter rows.

- On touch screens the player keeps 44–48 px targets for the main transport buttons, hides the neighbour preview after a tap, and keeps a numbered title such as “episode 12” visible.

- On a phone, the floating bottom bar hides while the list is scrolled down and returns when the list moves up, at the top, or when a menu or keyboard focus needs it.

- Selection commands follow the header width left beside open side panels: key hints go first, then secondary actions move into More. On a phone, delete stays apart from bulk edit, and Select is on the bar.

- Repeated duplicate reports now share one notification. Routine toasts stay out of dialogs and playback. Mobile search gives the query more space, collapsed filters show individually removable conditions, and numbered cards keep the number visible.

- Simplified first import on Home and moved secondary phone actions into More.

- Clicking the title of a playlist shows its files: play all of it or start from any file. Renaming, order and removal are under Edit. On touch screens the play button on the cover is always visible.

- The inspector stays hidden until the first selection, leaving its room to the cards. After that it stays open until you close it.

- On phones, the editor keeps a row of buttons at the top that jump to the file, tags and other sections.

- On phones, choosing a media type or tag category under “Fields for media and tags” takes one button, with the fields right below it.

- On phones, All tags shows the current category as a button that opens the category list, and a single search for tags.

- Empty smart playlists are folded into one line below the others. Opening an empty one shows the conditions that fill it.

- The audio player shows a larger title and the duration, takes less height, and no longer leaves an empty square when a file has no cover.

- On phones, the menu of an image is about half as long: adding to collections, tags and metadata, similar and duplicates, and file actions are in expandable groups.

- Clearing generated images and resetting the library have their own “Cleanup & reset” tab in Maintenance, apart from checks and previews.

- Each database in Settings shows when it was last backed up, and whether that copy holds only the database.

- “Items per page” says “All” instead of the ∞ sign.

- Global search no longer shows keyboard hints on touch screens.

- The filter panel shows how many items match, next to removing the filters.

- Clicking the file name in the image viewer shows it in full, with a button to copy it.

- The metadata block on a tag page stays collapsed or expanded for the next tags; on phones the header no longer repeats the counts shown on the tabs.

- The empty notifications panel has a button that opens the change history.

- Player settings mark the option that works only in the in-app player, and say when the separate window has no mpv or a browser opens the system player on another computer.

- Watched folders explain how they differ from folder browsing and list the places open for browsing.

- Settings → About has separate sections for the license, version and updates, and support with logs and feedback. A copied log starts with the app version.

- In selection mode the number of selected items is always shown next to the button that ends the selection. On phones, “Select visible” moved to the ⋮ menu so that the row fits.

- On narrow screens, the documentation shows either the contents or the article, with a button back to the contents.

- NAS, cloud and web icons on video cards are now optional in card display settings. When enabled, they appear above the video duration.

- The media editor separates card completion, dates and views from file properties and paths. Card and file details collapse independently. Editor accordions share a consistent header layout. Collapsed headers show the view count and individual file properties in chips with icons. The file header shows a live count of additional copies when present.

- The edit form shows every file of a card once, in one “File” block that is always open. It replaces “File operations” and “File copies”, which repeated the same path. Opening the folder and copying the path are buttons; everything else, including changing the path, is in the menu of the file. A missing file gets a “Locate original file” button. Marks that compare copies appear only when a card has several files, and both ways to add a copy are under “Add a copy”.

- File copies now shows paths in lighter secondary text and adds space below the list. The “Unknown” label now reads “Availability unknown”. The file size is a chip after the availability. The full path appears in a plain system hint on hover, also in the dialogs for file operations.

- The Top tags widget on Home shows a personal top by default, based on what you open and mark as favorite. Each category can switch to favorites, recently viewed, views, number of files or the order of its tag page, and be pinned to the top.

- Rows in the context menu, the sidebar and all other lists highlight on hover immediately, without a fade.

- Popup menus and select dropdowns across the app now share the translucent frosted look of the context menu. Where the blur cannot work (native mpv video, no GPU acceleration, an older browser, or transparency turned off in the OS) menus become solid instead of see-through.

- The File copies list is more compact: smaller path text, a denser actions menu, and tooltips on its icon buttons.

- The edit dialog remembers which of its Media file information, File copies and Markers blocks are expanded for every card until the app is closed.

- The media information, file copies and markers blocks in the edit dialog share the same header, border, hover and focus style. Each header now has an icon to the left of the title. Hover fill on those accordion titles eases from sharp bottom corners to rounded ones as the panel collapses. Media file information now opens and closes with the same expand animation as the other accordions.

- The File copies panel has even spacing, matching field and button heights and fewer nested frames. A file size now sits next to its source name, and “Content not compared” appears only when there is another copy to compare with. “Add a local copy” and “Find and link file copies” use the same accordion header and expand animation as the blocks above them. Those collapsed headers no longer show a double bottom edge.

- Double-clicking outside the in-app HTML player closes it even while the video is playing, after the dialog shake finishes. A single click on the scrim still keeps playback going.

- A single click outside the playing in-app player now shows a short hint on the dimmed background that a double-click closes it. A double-click outside now also closes the zoomed image viewer, the error window and the backups window (unless it is busy), with the same hint.

- Player seek, volume, buffer, loading stripes and stream progress on the timeline are white.

- The player seek bar no longer blurs the video behind the track.

- The unplayed part of the player seek bar has a gray background with a dark edge for better visibility over bright and dark video.

- The unplayed background and marker ranges on the player seek bar are exactly as thick as the progress fill and share one soft outer edge.

- Hovering the player seek bar shows only the dot under the pointer and no longer tints the track up to it.

- The vertical gap between the player seek bar and the transport buttons matches the vertical gap between the buttons and the bottom edge.

- Arrow-key seeks show the skipped seconds on the timeline, and volume changes show the percent on the volume bar. Both chips are white and sit on the track.

- The File copies window is shorter and easier to read: each copy shows its source, availability and a readable path, the preferred copy is chosen with a star, rarely used actions are in a menu, and adding a local copy is folded until needed.

- Operations with originals (download, transfer, rename, move, upload, delete) are listed among the running tasks with progress and a stop button, and report their result in a notification even after the dialog is closed.

- The window for adding media has one main button and labelled import settings, lists everything you have selected with a way to remove each entry, and asks before closing would lose the selection. On a phone its bottom bar takes two compact rows.

- The window of the adding process sums up the result in one line, opens the tab that explains it (errors or existing files when nothing was added) and shows files in larger rows that wrap long paths.

- Enhancing added files takes one button: it says what will be done, and everything else is in a plain list under “Configure”, with a note about models to download. Tagging by names and face search are started only there.

- Closing that window no longer cancels the enhancement: it goes on in the background and can be stopped from the task list.

- Dialogs for playlists, tabs, media types, tag categories and fields, saved filters, watched folders, NAS and cloud connections, and the icon, folder, gallery, tag photo and marker category pickers share one layout: standard widths, full screen on phones and every action in the header. Saving a playlist closes its dialog.

- Icons in the icon picker can be chosen from the keyboard, and the current icon is highlighted.

- Adding or refreshing local audio reads duration, bitrate, codec, title, artist, album and the embedded cover in-process with music-metadata instead of starting ffprobe and ffmpeg for each file; ffprobe and ffmpeg remain the fallback for files it cannot read.

### Fixed

- Opening the ThePornDB scene search no longer transfers every found field and the poster by itself, and Apply no longer takes everything after you clear your selection.
- Automatic ThePornDB lookup of all, unidentified or newly added videos no longer loses the bookmark text a video already has.

- Clicking an active filter chip turns that filter off on the first click; before, the first click could go to another, already inactive filter.
- HDR videos (HDR10 and HLG) no longer get washed-out previews, timeline frames and marker pictures. Conversion and playback through transcoding turn their colours into ordinary ones too.
- The resolution limit in conversion and transcoding applies to the short side, so a portrait 1080×1920 video stays 1080×1920 at 1080p instead of shrinking to 608×1080.
- Frame rates slightly above a whole number are no longer rounded up (30.01 is shown as 30, not 31). Local videos already in the library are corrected in the background.
- Opening a NAS video corrects its stored resolution, and the separate player window reports the shown size of anamorphic and rotated videos.
- Anamorphic videos (for example Full HD stored as 1440×1080) now show their real resolution, and their previews, timeline frames and marker pictures are no longer squeezed. Sizes, previews and marker pictures already in the library are corrected in the background.
- The inspector shows the file icon instead of the video one for sections whose files open in the default system app, both in the sticker pile and for a single item.
- Pausing or removing the last watched folder now stops watching it at once instead of after a restart.
- Fast import of a large folder no longer looks frozen: the folder is scanned once instead of once per media type, progress is counted in files, and Stop works during the scan and between batches.
- File cards show the full icon and extension. Import updates section counts immediately and respects the selected sections when extensions overlap. Pressing Enter adds extensions in both media type dialogs.
- The zoomed context menu now shows sticker thumbnails even when selected cards have scrolled out of the grid.
- Select all now includes matching tags on other pages and beyond the loaded scroll window.
- After Select all, a new selection rectangle replaces that whole set. Items that were selected on other pages or outside the loaded window no longer stay selected.
- The inspector pile puts the last card you actually selected on top, including a mouse range or a marquee dragged backward. The selection list itself can still follow the grid order.
- Inspector stickers show the card picture again. The preview frame keeps the card crop instead of collapsing.
- The selection count badge stays above the inspector sticker pile, including when the pile is deep.
- Selecting cards now leaves more room for tabs instead of adding a wide gap before Search.
- Section titles, divider lines and spacing in the bulk editing dialog line up with the field rows, and the sticky hint stays flush under the dialog header.
- Settings search keeps the letters you type instead of replacing them with a matching section name.
- In Files, paths & duplicates, How copies are recognized and After merging no longer appear twice in the settings sidebar.
- The built-in player no longer flickers when it opens and closes: the background fades smoothly and the last frame stays until the window is gone.
- The "Could not play video" card wraps long file names and messages instead of cutting them off at its edge.
- Inbox groups show whether that folder is being watched, and still show Paused when watching is turned off for the whole library.

- The finished checkmark now sits beside the comic page count so it no longer covers the rating stars.

- Comic covers now fill portrait cards without cropping on Home and in the library.

- Fixed local imports reporting unreadable library files as content duplicates based on file size alone.

- Fixed “Invalid file filter” when adding files with multiple media types selected, including comics.

- Setting the current frame as a thumbnail, and marker images, work when the card's own file is unavailable (for example, an unmounted network drive) and the video plays from a NAS or cloud copy.

- A video name with a number no longer has a wide gap after the number in the title of the separate player window, or in the audio player.

- Escape, and deleting the last video, now close the separate player window instead of leaving it open and empty.

- Closing the separate player with the system close button, Cmd+W or Alt+F4 saves the exact position, and the next video opens at once. From fullscreen it no longer leaves a black screen on macOS.

- Locking the app after closing the player no longer resets the saved position of the last video, and an open separate player is hidden.

- A minimized separate player comes back when another video is opened, and it recovers after its page crashes or reloads.

- Loading animations in the separate player no longer freeze when the app started in the background, and they pause while its window is hidden.

- Windows reopen at their normal size after being closed maximized or in fullscreen, and moving a window no longer writes outdated libraries and settings to the config file.

- Skipping quickly through a playlist or closing the player while a video is still opening no longer saves the previous video's position to it, and the next video starts opening at once.

- Pausing or resuming with media keys, headphones or the picture-in-picture window updates the player's button and controls, so the next click works the first time.

- After the last video ends the player shows Play and restarts it from the beginning with one click; in the separate window autoplay also works again after seeking back from the end.

- Switching loop or autoplay in the player's playlist no longer jumps to a random video.

- Shuffle works for a newly opened playlist and after a video is deleted from the player.

- The timeline preview no longer stays on screen after the pointer leaves it quickly.

- The timeline preview falls back to the video's thumbnail when preview frames cannot be created, and its loading spinner stops.

- Seeking a paused converted video hides the loading status as soon as the new frame is shown.

- Saving a marker while the playlist moves on no longer seeks the next video.

- Closing the player from fullscreen leaves fullscreen, and the preview releases the video file.

- Holding Space, F, M, P, T or I no longer switches the action back and forth, and turning the volume up with the wheel or arrow keys unmutes the sound.

- Marker thumbnails load only when the marker list is open and appear one by one; changing one image no longer reloads all of them.

- In the separate native player window the control bar shows and hides at once instead of fading, so that it is redrawn reliably over the video.

- Leaving fullscreen in the player no longer leaves it marked as fullscreen, which hid the title bar and the controls in a normal window.

- Deleting an item no longer makes the whole grid blink: the remaining cards stay in place without reloading, and the freed slot is filled from the next page.

- The control deck's buttons no longer disappear for a moment between the deck and the app bar, or flicker around one scroll position, and they return to the deck after a jump to the top of a tag page.

- A filters or appearance button is highlighted only where it is in charge: a panel left open in the scrolled-away control deck no longer lights up its button in the app bar.

- Sort and group menus opened in the app bar close when you scroll back to the control deck, and no longer reopen by themselves on the next scroll down.

- The F hotkey and the filters command work like the filter button in the app bar: filters left open in the scrolled-away control deck are shown first instead of being closed out of sight.

- Pop-up notifications no longer cover the filters, appearance, sort and group panels opened from the app bar: while one is open they shrink to small icons at the bottom right. Click an icon to expand that notification. Errors wait as icons until the panel is closed. With the inspector open they stay as they are, over the inspector.

- On phones pop-up notifications are always small icons, so they no longer cover the page. Tap an icon to expand that notification.

- A long filters or appearance panel that stays under the app bar scrolls inside instead of running past the bottom of the screen.

- Opening filters or appearance from the quick actions no longer moves the page when the panel is already in view.

- Every notification can be hidden with a button, including the running processes one, update check and download, and offline copy messages. Hiding does not stop the process.

- The player shows the connection status and download speed while a stream first opens; the opening thumbnail no longer covers them.

- Markers appear on the player timeline right away, while the video or stream is still opening.

- The player keeps the seek bar filled up to the resume position while a video stream loads.

- Tag Spotlight now respects the tag category’s image aspect ratio even when the text beside it wraps.

- Video previews on hover prefer local playback, then saved frames, then the thumbnail. Cards from NAS and other remote sources use an available local copy for hover playback without streaming the remote file.

- The separate player follows library edits, removals and preview changes, refreshes media credentials on reopen and cancels queued playback when closed during startup.

- Show in library in the separate player window now opens the card in the main window instead of getting stuck on the startup screen.

- Settings subsections stay below the sticky active category when hovered or focused.

- Links to backup management now highlight the Manage backups button.

- The chip recipe catalog loads from the current project repository.

- Updated documentation, interface messages and version history links to match the current settings and project resources.

- Maintenance actions now move below the description when there is not enough room, keeping titles and descriptions readable.

- Removed the unwanted gray stripe at the top of maintenance settings cards.

- Removed the extra divider at the top of file and maintenance settings cards.

- Fixed clipped text in the folder search field when adding copies in the media editor.

- The clear buttons in the source-root mapping fields now empty the local and remote folder paths.

- Show the stop icon on the button that cancels a source-root suggestion search in the compact settings layout.

- Align the source mapping spot-check description with its label and make both toggle the switch.

- Long paths in copy discovery history no longer widen the Files & copies settings panel.

- Similar file searches now cover the entire library or filtered selection, including more than 5,000 files.

- Hover previews now switch to the converted stream when the browser cannot open the original file (for example MPEG-TS saved as `.mkv`), instead of failing with "no supported sources".

- In Docker, Settings → Network access no longer says that local network access is disabled when it is on.

- `docker stop` passes the stop signal to the server instead of ending with a `tini` permission error.

- Docker Compose now passes `MEDIA_CHIPS_TRUST_PROXY` from `.env` to the container; before, setting it there had no effect.

- Docker Compose health checks use Node instead of `wget`, which the image does not include. Container start no longer rewrites ownership of the whole `/data` library when it already matches `PUID`/`PGID`.

- Restoring a manual or automatic backup now rejects newer database schemas and broken foreign keys before replacing library files.

- The server starts again: saved views can store quick filters without crashing route loading.

- An empty rating in bulk Replace no longer clears existing ratings. Replace needs a real score, including half stars; clearing a rating stays an explicit Clear. A bad rating blocks the whole batch.

- Opening a direct link in an empty library now keeps the requested page.

- Text files in UTF-16, Windows-1251 and other legacy encodings open readable in the text preview. Their card excerpt and search text are right after the file is added or refreshed.

- The number of filtered markers no longer shows the English word “of” in other languages.

- Editing a smart playlist shows its conditions also after visiting another media type.

- Global search finds media and tags also when the query was typed before the library finished loading.

- Global search keeps the result picked with the arrow keys when media and tags appear a moment after settings and help.

- Refused operations in the file browser (no access to the folder, name already taken) are explained in the app language, and a refused copy or move is no longer silent. Missing permissions and a full disk are explained too.

- Divider lines are visible again on phones; the styles of the documentation hid all of them.

- Files and folders can be moved to another disk or Docker volume in the file browser. The original is removed only after the copy is complete.

- Copying, moving or deleting large files in the file browser is no longer reported as failed after 15–30 seconds while it is still running. Files selected meanwhile stay selected.

- A gallery image without a preview has a button to create the preview again. Gallery covers show the number of images while they load.

- Reloading or closing the page while files are being moved no longer blocks new moves for up to three minutes with “running in another window”.

- Direct visits to /media open a media type. Home only offers a network link when LAN sharing is available.

- Gallery covers and images now request missing previews after quick imports. Indexed folders outside disk access roots stay browsable in the catalog.

- On narrow screens, settings open with a collapsible section list so the selected controls are immediately visible.

- On a phone, grouping and appearance on media and tag pages share one “More” button, so the page title fits; tapping a cut title shows it in full.

- Touch screens no longer show keyboard hints in review mode and Trash; they explain the buttons and tapping instead. Notifications no longer cover the close button of review mode on narrow screens, and the Trash description is shown in full.

- Review mode on touch screens: a “Done & next” button for new files from the Inbox, which only had the D key, and the first tap on a preview tile plays its clip instead of opening the player at once.

- The result of the background duplicate check is a one-line notification; details stay in the notifications list. On a phone it no longer covers the sort and filter buttons.

- Home starts with your widgets once the library has files; the welcome, network and install hints follow below. Keyboard hints there are hidden on touch screens.

- When the server has no folders to browse, adding media says so and offers to connect a source; the Docker instructions open on request.

- Global search keeps the visual search setup details folded until you open them or search for a scene.

- Counts use the right word form in Russian and Polish (“42 файла”, “1 изображение”), and a folder with one file says “1 file”.

- After changing the path of a file in the edit form, its list of files no longer shows the old path, and a title typed but not saved yet is kept.

- Rename, Move and other actions in the menu of a file open with that action chosen also in the File copies window.

- File copies shows whether a local file is on disk instead of always saying its availability is unknown. The choice of a copy for file operations does the same.

- Changing only the letter case of a file or folder name (`photo.jpg` → `Photo.jpg`) works on macOS and Windows; it was refused because the name looked taken.

- Files added to a watched folder while it is being scanned are no longer missed until the next scan.

- Moving files to several disks at once no longer stops with a false “not enough space”: free space is checked for each disk separately.

- Files moved to another disk keep their modification date. If the original cannot be deleted, the copy is removed, so the move can be repeated.

- Folder tags and path filters are up to date right after moving files.

- Moving or renaming a folder in the file browser updates its cards all together. A card whose new path is already taken no longer stops the rest, and on Linux folders that differ only in letter case are not mixed up.

- Watched folders on network and external disks are read less often when reading them is slow, and never several times at once. Copying many files into a large watched folder no longer freezes the app.

- The app no longer reads the whole history of file operations every second while idle.

- Adding web videos works again after the app was closed or crashed during the first yt-dlp download.

- Looking for duplicates before adding now checks every selected media type; with all types selected only the first one was checked.

- After adding a mix of videos and other files, the library enhancement offers its video steps and runs them only for the videos.

- Relinked moved files leave the list of files to relink.

- Restoring from Trash says when an item stays there because its name or file is already used in the library, instead of skipping it silently.

- While a video is opening, the player keeps that file’s thumbnail on screen until the first frame is ready. The previous video’s last frame or thumbnail no longer stays up, including on slow streams. Reloading within the same video (transcoding, seeking, quality change) keeps its last frame instead of flashing the thumbnail.

- The player seek bar no longer drops onto the transport buttons. It stays in the timeline instead of being pinned from a measured offset.

- Mark range bars on the player timeline keep their own height again and sit centred on the seek track.

- The background, progress, hover dot, markers, A–B loop and trim range on the player timeline all sit on the same line, also right after the player opens or resizes.

- The timeline hover dot sits above a marker range and under the marker dot.

- “Download to this device” in the desktop app opened the system browser. The app now asks where to save the file and downloads it itself, with progress, a stop button and a notification that opens the folder; the download is also listed in the operations history of Manage originals.

- Permanent deletion of media, tags, markers, playlists, saved filters, folder contents and whole library sections no longer promises 30-day recovery; deleting originals explicitly warns that it bypasses the system Trash and MediaChips backups cannot restore them.

- Deleting a folder’s media says that library entries go to Trash and the files stay on disk, instead of announcing file deletion.

- Confirmations for deleting markers and playlists mention Trash in every language, and the Italian, Korean, Polish, Turkish and Traditional Chinese playlist confirmation no longer shows a stray “\n”.

- Tags can be added from the names of files that were imported before the import was stopped.

- Scanning a folder for duplicates no longer shows files added by the previous run.

- Deleting duplicates after adding media or scanning a folder can no longer remove every copy of a file: each file is compared in full with the copy that stays, files used by a card are kept, and the confirmation and summary show how many files are deleted, kept and why.

- Renaming a saved filter keeps the dialog open and shows the reason when saving fails, instead of closing without a message.

- Closing the marker tag category picker or the quick rename of a saved filter asks before dropping changes.

- Screen readers announce dialogs by their title.

- Icon-only buttons have names for screen readers across the app, including folders, the player, markers and quick actions, and more of them show a tooltip.

- The random color button in the tag category settings shows the current color.

- Media type settings show why saving failed, and an invalid name is explained in words instead of an internal key.

- Deleting a custom media type now really deletes it; a type that still has media is kept, with a message saying how many cards use it.

- Esc closes every dialog whose close button promises it; dialogs that are busy no longer show the hint.

- Confirmation buttons name the action instead of Yes/No, and merging tags, organizing files or pushing to Jellyfin/Stash no longer shows a red “Delete” button.

- Editing a video from the player keeps the dialog open when saving fails.

- The tab editing dialog and the database removal question are translated.

- Moving more than 500 files at once no longer fails, and one problem file no longer stops the rest.

- Deleting a folder’s media on the Folders page reports files that were not deleted instead of always showing success.

- Adding a selection to a playlist keeps the selection order, reports files that were already there or not added, and no longer sends one request per file.

- Stop works while many files are being moved to Trash.

- Applying or removing the tag tray on many items, and reading tags from paths, work in batches; tray failures are now shown instead of being ignored.

- Selections above the request limits no longer fail in “Apply tags from similar”, “Add to tag photos”, “Add to gallery”, video conversion and original file operations.

- Removing missing files from the folder check window reports files that were not removed and can be retried.

- An interrupted unit change, playlist reorder or restore from Trash no longer leaves half of the records updated.

- Scene and performer scraping passes tag name conflict options through to the server, preventing save failures when a scraped tag name is in Trash.

- File names sort naturally (1, 2, 10), and the portrait 2:3 card preset now uses the correct ratio.

- Root-folder relinking supports selecting all confirmed matches; missing-file repair shows unresolved choices first.

- Applying repaired file paths reports progress and supports stopping validation without partial path updates; legacy files are no longer fully read twice during the same validation.

- Moving files starts in the original file’s folder on Windows, and the native folder picker opens at the current destination.

- Timeline hover previews no longer fail for 4096×2160 videos and other aspect ratios that produced odd preview tile dimensions.

- Native mpv on macOS initializes layer-backed video rendering before its OpenGL context so the video does not cover the HTML controls.

- Desktop builds include bundled chip recipes so applying a profile works when the online catalog is unavailable.

- Opening global search or the command palette closes the notifications panel so it cannot cover the dialog.

- Notifications for tag images and bulk edits/deletions retain concise object names and image roles so their history remains understandable.

- "Update paths" for moved files in the Add media dialog no longer fails with "Original file identity must be confirmed" for files matched by fingerprint or by name and size (common in libraries from 2.x): it now asks for confirmation once, and one failing file no longer stops the rest.

### Security

- A reverse proxy on the same machine is no longer treated as a local session. Local setup uses the raw Host header, ignores forwarded client headers, and stays off when `MEDIA_CHIPS_TRUST_PROXY` is set, so a proxied request cannot skip the password or run first-time setup.

- Original file operations, library-action moves and the `/moving` destination stay inside the library, watched folders, configured media roots and folders that already hold library files. Paths outside those places are refused.

- Thumbnail, grid, timeline and mark previews read only library videos and files inside the active library folder.

- WebSocket routes `/moving` and `/watcher` accept the session token in the query string. A media token from an image or video URL cannot open those sockets, and the UI no longer reuses the session token as a media token.

- User plugins can be installed or removed only from this computer, including when a remote client is logged in.

- The server no longer downloads CLIP, face, translation, tagger or parser models on its own. A missing model stays unused until you confirm the download in the app or install the files manually.

- Sessions last 12 hours. Media URLs use a separate query token that cannot call the rest of the API. `POST /api/auth/logout-all` ends every session. Behind a reverse proxy set `MEDIA_CHIPS_TRUST_PROXY=1` so login limits and HSTS see the real client.

- User plugins can be installed or removed only from this computer. Library restore refuses oversized archives. Remote images must be HTTPS and look like pictures.

- The native player accepts only playback commands and known properties. The port prompt window is sandboxed. Electron open/reveal paths stay under the home folder or browse roots. Dead IPC channels are gone.

- Network and internet access now require a password. Remote clients are refused until password protection is on, `MEDIA_CHIPS_ALLOWED_HOSTS=*` no longer disables the Host guard, and unauthenticated config/health responses hide library paths, host addresses and route errors.

- Docker first run asks for a password in the browser. The container no longer treats a published localhost port as a local desktop session, because Docker rewrites that address.

- File reads, folder listing, opening paths and remote backup import/export stay inside the library, watched folders and configured media roots. Symlinks are judged by their real target. Changelog HTML is escaped, JSON bodies are capped at 16 MB, and chip-recipe downloads use the public-address filter.

- A symlink under a media root no longer serves a file outside that root. Unauthenticated `/api/config` hides library paths and host addresses for remote clients while LAN access is on.

- Session tokens in query strings now work only for media, download and WebSocket reads. Other API calls need the Authorization header. Responses send Referrer-Policy, framing and permission headers, the app CSP allows connections only to itself and the license service, and library files are cached as private.

- Windows update notifications now direct users to GitHub Releases for manual installation until signed installers are available.

- Restrict OAuth and NAS vault permissions, mask connection credentials in diagnostics and exclude vault files from library backups.

- Require `api.routes` before loading plugin server code. Limit FFmpeg job runtime to 24 hours and bound diagnostic logs for conversions and live streams.

- Align file and API CORS with Host checks, restrict LAN origins, and default Compose to reduced capabilities and read-only media mounts.

- Restrict external resources in the app and HTML previews, and render player mark labels as plain text.

- Restrict legacy file moves to the source directory or configured media roots and reject unsafe links during deletion and image generation.

- Restricted public API exceptions by HTTP method, added per-IP limits to authentication endpoints and unified session revocation notifications.

- Enable Electron sandboxing for the main and player windows and explicitly enforce web security in all three app windows.

- With password protection on, a request whose path used a different capitalisation (`/API/...` instead of `/api/...`) no longer skips the login check, so a client on the network cannot turn the password off, read stored keys or call the library API without signing in.

- With password protection on, video streams and transcoding controls need a login like everything else. They could be opened without one. The separate player window gets the login from the main window.

- Changing the password, or turning protection on or off, logs out every other device. Older logins used to stay valid for up to a week.

- The library location and license details are no longer sent to clients that have not logged in.

- “Open file” requests over the network show programs, scripts and files without an extension in their folder instead of starting them.

- Requests to rename a file by its path only work for library files, and the file browser no longer renames a file into a type that would make a private file readable.

- Changing the password also disconnects other devices that were already connected for moving files and watching folders.

- The limit on wrong passwords also counts attempts sent at the same time.

### Upgrade notes

- **Back up first** — close MediaChips and copy the whole library folder before updating. 4.0.0 adds 6 database migrations.
- **No way back** — a library opened in 4.0.0 cannot be opened by 3.4.1 or older. To go back, restore the copy made before updating.
- **Password** — network, internet and Docker access require a password. Docker asks for one on first run.
- **Local AI** — the local language-model chat is removed. An already downloaded model (about 1 GB) is deleted automatically after the update. Semantic search, automatic tags, faces and video upscaling stay.
- **Interface** — the simplified view is gone; everyone sees the full interface. The control deck no longer pins to the top of the screen.
- **Player shortcuts** — B creates a bookmark and Shift + B creates a favorite mark, replacing the previous 2 and 1 shortcuts.

## [3.4.1] - 2026-12-10

### Fixed

- The notifications bell no longer opens two stacked panels on pages with a collapsed inspector.

## [3.4.0] - 2026-12-10

### Fixed

- Closing the Add media picker no longer stops an in-flight Cloud / Drive / NAS import (the host stays mounted while the remote import runs, and while Retry remaining is still available after the run finishes).

- The lazy-mounted image viewer still shows the first image when opened from a `viewImage` event (the payload is stashed until the shell mounts).

- Separate player window transparency uses a root `player-window` class instead of a page-wide `:has()` selector that forced style recalculation on every grid change.

- Responsive media grids take their first width from ResizeObserver only (no forced `clientWidth` layout on mount).

### Added

- When the in-app HTML player cannot decode a reachable video, Electron shows a prompt to open it in the separate mpv window, with an option to always use that window and close the HTML player.

- Database list sorting by name, creation date or size using the shared sort picker, with the active library kept first. Default order is newest created first (same as the backups list).

- Scene auto-scrape “not configured” toast offers Create video fields (quick meta mapping) and a link to Settings → Plugins → Data scraper, preselecting the video type — useful on a fresh library. When Tags / Girls / Websites / Release already exist, auto-scrape binds them silently and continues instead of showing that toast.

- Performer auto-scrape failures show the reason (not found / missing field mapping / missing API key / API error). Mapping and API-key issues offer Create performer fields and Open scraper settings; existing matching fields are bound silently before retrying.

- Scene and performer auto-scrape only need at least one mapped scraper field. Silent bind is conservative: scene requires the full already-pinned set; performer only remaps exact-name children already pinned under the category — never invents pins from unrelated library fields.

- After the first successful import, suggest a library profile (Adult / Movies / Photos) from path and media-type heuristics, apply the matching chip recipe only on confirm, and open adult scraper setup when Adult is chosen.

- Inline text auto-continue while typing in Global Search (ghost suffix from recent queries and current hits; Tab / ArrowRight / End accepts), and the same completion in sidebar tag search, All Tags, Folders search, and Settings search. In Global Search, Tab completes a suggestion (or pins a selected tag / opens Commands); Shift+Tab always switches to Commands so mode switching stays available while a suggestion is visible. Find scene stays on ⌘/Ctrl+Enter.

### Fixed

- Persistent player and image-viewer dialogs show Vuetify’s outside-click shake again (scrim still does not close them while blocked).

- System menu Sidebar item shows the dock-left icon again (`mdi-view-sidebar-outline` is not in the bundled MDI set).

- In the Windows separate player window (native OS title bar) the status chip top inset matches its left inset; the macOS in-app title-bar offset is no longer applied there.

- Windows caption buttons (minimize / maximize / close) use the same soft header-glass pills as AppBar actions (no opaque strip beside them) and stay above the page scrollbar at scrollTop 0.

- Hide history comparison rows when both previous and new values are empty, including empty chip values.

- Video hover previews use opaque letterbox bars so wide thumbnails no longer show around portrait videos.

- Scene batch scrape shows the specific failure reason (missing mapping, API error, save error with detail) instead of a generic “Failed to apply data”, and poster/marker/card-reload issues no longer fail the whole scene apply. Creating a scraper tag whose name is in Trash restores or clears it instead of aborting the apply.

- Bulk ThePornDB scraping no longer storms the API: outbound requests stay under ~90/min, a 429 / “Too Many Attempts” cools the whole queue for about a minute, and the batch retries the same item instead of immediately failing with a rate-limit error.

### Changed

- Player seek and volume tracks no longer draw a dark outline around the lane.

- Resolution badges on video cards keep a colored frame around the bottom height block (quality label and value text unchanged).

- Portrait (`Vert`) resolution badges use the same SD/HD/FHD/UHD colors as landscape, based on height tier (720p / 1080p / 4K).

- New Electron libraries open video in the separate mpv window by default (`open_player_in_separate_window`).

- Compact window header shows its soft frost fade under the content actions by default, not only after the page scrolls under it.

- Settings page top spacing matches Home and control-deck pages.

- History chips use field icons; tag additions and removals are distinguished by plus/minus tag icons and colors in Activity and the operation header.

- Tag assignment history shows “Tag added” or “Tag removed” with the tag chip instead of a boolean before/after comparison.

- Change history uses individual chips for field names in Activity, the selected operation header and field comparisons; Activity shows up to eight with a count of the rest.

- TMDB person search and auto-scrape buttons are joined in the tag editor header, matching the ThePornDB controls.

- Bulk ThePornDB scrape dialogs use Stop instead of Cancel while a batch is running.

- Bulk ThePornDB scrape toast stays neutral (not red) when nothing matched — “found 0” is a normal check result, not a failure.

- Bulk ThePornDB scrape status chips act as tabs: click Done / Not found / Failed / … to show only that group.

- Bulk ThePornDB scrape paces requests more strictly (~40/min, cool-down after every 429, no fingerprint stampede after a failed batch prefetch) so large runs are less likely to end with mass “rate limit reached” failures.

- Scene scrape again enriches newly created performers during bulk runs (paced; each tag once per batch), and can enrich newly created studios from ThePornDB sites (logo, URL, short name) via Settings → Plugins → Data scraper.

- Studio tags get the same ThePornDB auto-scrape entry in the context menu (single and bulk) and tag editor as performers.

- ThePornDB scrape failure toasts and batch rows show the concrete reason (server message / HTTP status), not only a generic “request failed”.

- Studio scrape uses ThePornDB posters for the card image (and logos for the header) so wide wordmark logos are no longer center-cropped into unreadable square thumbs.

- UI language (`locale`) is stored app-globally in `config.json`, same as zoom and the ThePornDB API key, so a new library keeps the language you already chose.

- Adult library setup after profile apply is a single coach (paste ThePornDB API key + Find scenes) instead of a multi-step settings tour. The ThePornDB API key stays app-global; the coach prefills it from the saved global key (including on a new library). Closing the coach (Later, Advanced, or X) shows a toast and keeps a sticky Notifications task until Find scenes finishes or you dismiss the task yourself.

- Sidebar tag categories start collapsed (search still reveals matching tags). Saved expand/collapse choices are unchanged.

- New Home layouts put theme colors and quick actions first, use tinted (tonal) widget cards by default, leave empty charts/calendar off by default, and show a dismissible tip for reordering or hiding widgets.

- Home welcome card matches the choose-folder banner layout (logo badge, eyebrow, stronger title) without Getting started, keeps Documentation as a quiet secondary link, and no longer auto-opens the welcome tutorial popup.

- Home widgets share one 8px corner radius on their outer cards.

- New libraries start with Advanced features on (full interface). Simplified view remains available in Settings → General.

- Backup count and total size share a row with sorting above the backup list, not beside Create in the toolbar. That bar (and the same one above the database list) is hidden when there is only one item.

- Backup database picker shows library icons, the active library badge, disk sizes and backup counts in both the selected value and menu.

- Database backup counts use an icon and number; compact card actions leave more room for library information and the disk-use bar spans the available width.

- History operation titles identify changed fields and custom chips directly in the activity list.

- All databases show backup counts, including zero, beside their size; only the active database has a backup management button among its actions.

- Change history groups fields by card, tag or marker, with compact before/after panels, readable localized dates and labeled marker properties instead of raw JSON.

- Database card actions are always visible. On narrow screens, the database icon and actions share a row with a gap between them, and library information sits below.

- Backup dialog controls stay fixed while only the backup list scrolls; sorting uses the same shared picker as the database list.

- A Manage backups button is available above the database list.

- Database creation dates show relative time, updating every minute, with the exact date and time on hover.

- Database settings put Add / Create backup / Manage backups on one row; the library count and total size sit with sorting above the list; card actions stay at the trailing edge.

- Empty libraries stay on Home with a choose-folder card (when there is no media and no watched folders) instead of being redirected to the media grid. Copy/move destination in the Folders browser always uses the built-in folder picker.

- Cards limit each metadata category to three values as well as applying the overall chip limit, with one toggle to reveal all hidden tags and fields.

- Toast overflow controls keep Show all as text, use an icon for Close all, and add an icon to hide all toasts while keeping them in notification history.

- HTML player transport controls use a slightly darker translucent glass background.

- Window resize and sidebar/inspector toggles are cheaper: while layout is changing, card shadows/transitions are off and the media grid keeps its width until the change settles, then reflows once.

- Native mpv is always used in the separate player window on macOS and Windows; the in-app player dialog always uses HTML5. The Native player (mpv) toggle was removed from Settings → Video Player. The main library window no longer attaches mpv or punches a video hole (that collapsed the sidebar under vibrancy).

- In the separate player window the top status chip uses the same left inset as its gap below the title bar.

- Player seek, volume, timeline hover/buffer/loading and the timed status chip progress use the theme primary color. System-menu palette picks update both Light and Dark colors so the always-dark player overlay tracks stay in sync with the status chip.

- Native mpv chrome (separate window and embedded) uses a darker charcoal tint with drop shadows instead of glass; transport buttons stay more translucent than menus, mark form, marks lane and sidebars. Seek/volume tracks keep a light translucent unplayed lane with a dark rim so they stay visible on both dark and bright video.

### Fixed

- Choose library folder on Home works after switching to a new empty database (dialogs stay mounted across the switch, and the free-tier size cache is refreshed for the new library).

- Home “Show documentation” opens the docs dialog again (the handler was only registered after documentation had been opened once).

- Database backup counts include automatic database copies shown in the backups dialog.

- HTML player seek and volume tracks no longer have a dark outline or drop shadow.

- Playing a video in the separate mpv window no longer races poster generation or re-fetches the wall card on every resume/view checkpoint, which could blank the card thumbnail and mark the file as unavailable.

- HTML player volume controls use one translucent background across the mute button and slider, matching the other grouped player buttons.

- Escape closes Markers Studio in the player even when focus is in the mark form fields.

- In-app player opens again on first play after lazy-mounting the Player tree: play requests stash and mount the dialog instead of emitting into a missing listener.

- Opening the in-app HTML player no longer toggles sidebar vibrancy off and on (that was only needed for embedded mpv), which had left Library / Tabs / Tags overlapping.

- Main window sidebar chrome is opaque again (no macOS vibrancy / Windows Acrylic and no wallpaper-slice frost). Clear glass kept collapsing Library / Tabs / Tags under dialogs and the HTML player.
- Opening a dialog no longer applies Vuetify's `html { position: fixed }` scroll lock (root overflow is already hidden). The in-app HTML player and image viewer use `scroll-strategy="none"`.

- Sidebar Library/Tabs menu item gaps match the footer and tag rows (2px), and Settings nav section gaps stay even when a group is expanded: Vuetify's nav `margin-top` no longer stacks on the custom spacing.

- Closing the in-app native mpv player no longer leaves `mpv-native-*` / `--mpv-hole` on the main window, which had collapsed the sidebar layout.

- Embedded native mpv punches the video hole through `.v-main` and the dialog scrim only, not `#app`, so the sidebar drawer is no longer clipped under vibrancy and stacked on itself.

- Sidebar tags list no longer uses the absolute `.scrollable-child` inset hack, which could paint the tag tree over Library and Tabs when the drawer height chain broke.

- Native mpv transport buttons keep a charcoal tint and light icons for every native session (separate window and embedded), so controls no longer vanish when backdrop blur cannot sample the video or a Light app theme leaks into the overlay.

- Timeline hover thumbnails work again with the native mpv player: scrubbing uses the library grid sprite instead of a second HTML video that cannot open mpv's filesystem path or unsupported codecs.

- Player timeline hover thumbs no longer show a 1px stripe of the next grid tile, and the mpv chrome tint no longer paints a full-width bar behind the time chip.

- Separate mpv window side panels (playlist and marks) use an opaque charcoal fill so the transparent window no longer shows the desktop through them.

- Native mpv no longer clears every overlay content background (player tooltips stayed blank), and playlist/marks sticky chips and mode toggles get the chrome button tint when backdrop blur is off.

- Unplayed seek/volume tracks use a light translucent lane again so the full bar stays visible on black video; the dark rim still outlines it on bright frames.

- Keep the separate native mpv window fully transparent after Light/Dark theme sync so the system fill cannot cover the video under Chromium; the player page shell stays clear too.

- The separate player window keeps a black system fill and dark video overlays (status, menus, control scrim) for contrast; app Light/Dark still syncs OS chrome and theme settings without washing out controls over the picture. Native mpv windows stay transparent so the video surface is not covered by that black fill.

- macOS sidebar vibrancy follows the app Dark / Light / System setting instead of staying on the OS appearance after the clear material landed.

- Windows 11 (22H2+) sidebar chrome uses the same clear system backdrop as macOS (Acrylic), with an opaque content column and a translucent drawer.

- Keep the separate player window theme synchronized with theme and palette changes in the main application, including menus and dialogs.

- Darken standalone mpv control surfaces and restore a lighter bottom video scrim across operating systems; use a dark timeline and marker lane with primary-colored playback progress, keep unplayed seek/volume tracks visible as light translucent bars, and paint the volume control on one shared surface.

- Use tinted player controls without browser or native backdrop blur during mpv playback to avoid invisible chrome in the transparent window.

- Keep macOS native mpv video composited below the HTML controls so a visible, clickable control panel cannot be painted over by the OpenGL surface.

- Restore native mpv fullscreen controls on mouse movement even when the transparent video surface swallows DOM pointer events; hide them again after inactivity.

- The enlarged favorite card next to the context menu no longer keeps its pink glow; the stage shadow covers the lifted card like any other.

- Player control chrome stays visible in the windowed Electron separate/native player (auto-hide only in fullscreen there); hover still uses the full control bar bounds, stays while settings/file menus are open, any mousemove or player hotkey brings chrome back once it has faded out, and the OS cursor poll also revives hidden chrome on the transparent native surface.

- Show a real icon for Automatic image tags in settings, search, background tasks and change history (`tag-auto-outline` is not in Material Design Icons).

- Keep the review mode title bar clear of the macOS window buttons.

- Keep Windows caption buttons visible and clickable above review mode, with chrome actions clear of them.

- Keep fullscreen dialog headers clear of the macOS window buttons and Windows caption controls.

- Keep dialog headers clear of the window buttons when dragged into the top corners.

- Use the same category settings label for the tag category app bar action and its dialog.

- Show the app bar review mode action only for media lists where it opens without navigating to another page.

- Media/tag wall cards refresh immediately after edits (name, synonyms, tags, values, path, duration, bulk and drag-drop tag changes) instead of staying memoized until a full list reload.

- Player and separate player-window edits (watch progress, tags, marks, thumbs, NAS duration, view counts) always merge into wall cards, even when the media list page is not mounted.

- Keep active settings categories stable on hover and order maintenance contents by their views and section layout.

- Keep playlist card playback controls above thumbnail collage images.

- Playlist covers show portrait thumbs with a blurred fill instead of a crushing center-crop, and still crop landscape thumbs to fill the collage.

- Prevent the playlist name save button from truncating its label inside the input; disable native thumbnail dragging in the playlist editor.

- Use `media` consistently for playlist and marker relations, fix playlist export, accept missing media relations, and use the correct media ID for marker thumbnail fallback.

- Restore media titles in the playlist editor and refresh its compact list, grid and inline name controls with a softly highlighted name field and embedded save button without changing the dialog header.

- Keep sidebar library items at the same height when editing the navigation menu.
- Keep the original LowDB library and nested backups after import; document precautions for upgrading old installations.
- Preserve legacy activation data during migration and recognize lifetime licenses (`0000-00-00`) consistently in the UI and server.

### Added

- Group maintenance contents links under localized tab headings.

- Highlight the current settings section in its contents list while scrolling.

- Show section contents under the active settings category, with links to jump to individual settings and plugin panels.

- Move playlist items directly to the first or last position from the editor; reveal item actions on hover or keyboard focus, keeping them visible on touch screens.

- Global Search remembers recent queries when reopened; the empty command palette shows a few example actions (settings, import…) and typing hints when nothing matches.

- First minimize-to-tray shows a one-shot toast that the app is still running in the tray.

### Changed

- Match separate mpv window chrome to its settings menu surface, without a shared control-panel background; keep embedded and HTML5 player backdrop filters unchanged.

- Cold Home keeps the CLIP search index cold: the Similar widget ranks by shared tags only, so opening Home no longer loads the full embedding matrix into the API process. CLIP hybrid ranking remains for Similar wall, Find scene and context-menu similar.
- Desktop shell mounts the player, image viewer and review mode on first use, and loads documentation / duplicate-review / Home TagsAdd dialogs only when opened.

- Video wall cards release decoded thumbnail bitmaps when they leave the preview band, so long infinite-scroll passes no longer keep every visited poster resident in the Electron renderer.

- Review mode quick keys Q–O suggest tags from similar media (CLIP, then visual neighbors) or top favorites, with a source toggle, loading indicator, and session-focus tags first when the tray is set.

- Review mode rating, favorite control and tag chips match card styling more closely: assigned chips use per-tag colors (and muted tones when that setting is on), while dock quick-tags keep a colored border only; the dock height stays stable and similar-tag suggestions are cached while switching sources.

- Keep settings search visible and pin the active category heading while scrolling desktop navigation.

- Remove tooltips from settings navigation sections and show descriptions only on hover on devices that support it, with animated expansion and fading, without reserving subtitle space when not hovered.

- Empty face results offer Match again and Open face settings; Markers Studio keeps a drag/snap hint once clips exist; PWA install is a Home/Settings banner for browser and NAS hosts, not only inside LAN phone hints; Plugins puts the catalog first and folds install steps into an expandable.

- The app bar selection ⋮ menu opens the same context menu as cards (nested flyouts, dividers, frosted panel).

- Confirm dialogs await async actions and keep buttons disabled until they finish, instead of closing immediately.

- Browser Back restores the main list scroll position (including while late grid content loads).

- Changing filters dims the media grid (not only the pagination bar) while results reload.

- The update snackbar uses an adaptive width and shows up to three “what’s new” bullets.

- Copy discovery in notifications shows a real percent when candidates exist, or a “working without %” status instead of a fake 0% bar; an active discovery job keeps its panel open instead of staying collapsed in `<details>`.

- Offline copy actions use a primary save/verify button with secondary remove/cancel and a single status block for download progress, errors and notices.

- Blocking process dialogs offer “Collapse to tasks” so a long wait can move into the notifications panel instead of trapping the UI.

- Manage originals groups safe vs destructive operations and keeps the submit button sticky while scrolling the form.

- Session focus actions say “session focus” instead of “tray”, so they are not confused with the OS tray.

- Tag-page quick filters keep a summary of active chips while collapsed; the profile banner control shows a labeled CTA; tag edit dialog titles use i18n; sidebar category nesting drag works only in edit mode; and changing tag tabs or tags resets scroll with a header skeleton while loading.

- Find scene shows loading/disabled while a semantic search is in flight, and CLIP/AI failures point to Settings instead of a generic “nothing found”.

- The inspector always opens editable fields; its notifications bell sits to the left of the panel toggle.

- Dragging selected media out of the app indexes fallback lists on demand instead of rescanning them for each unresolved selected ID.

- Opening the notifications bell no longer archives live toasts; they pause while the panel is open and resume when it closes.

- Folder and import browse tiles show a short right-click / long-press hint where the context menu is the only actions entry, and select controls use translated aria-labels.

- Image viewer frames expose an alt text from the file name.

- Active filter chips give custom meta field names more room before ellipsis, so long locale labels stay readable.

- Control-deck view buttons switch to icon-only with tooltips on narrow widths so long locale labels (e.g. Russian) no longer inflate the appearance row; simplified view exposes card size and grid kind from the deck without opening Settings; an active group-by mode shows its name on the compact button; Settings nav shows tab descriptions as subtitles (tooltips when compact); and activating another library confirms with the database name in the dialog.

- Tag name matching skips synonym parsing when the primary name already matches, including whitespace-insensitive matches.

- Inspector view mode lets you change rating and favorite without switching to edit; multi-select offers a Bulk edit button instead of an empty column; and remote/NAS items show source availability in the inspector. Unsaved inline edits are no longer auto-saved when switching cards (use Save).

- Date metadata fields clear with the X without opening the calendar; Cmd/Ctrl+click on a sidebar tag filters the current media grid (OS-aware key in the Tags ⋯ menu and tag tooltips).

- Network and cloud video cards show a source badge with a hover-preview hint; if a frame grid already exists, hover can still scrub that grid without streaming the remote file.

- Home empty media and marker widgets keep a short empty row instead of disappearing and jumping the feed; Getting Started stays one primary CTA with a text link in the welcome card.

- Folder breadcrumbs collapse the middle of long NAS paths behind an ellipsis menu.

- Playlist Play and Edit icon buttons expose aria-labels; Clip Studio on Markers hides the long hint wall on narrow screens.

- Global search group sorting indexes catalog positions once instead of scanning categories and media types for every comparison.

- Image viewer stays open on a scrim click while zoomed or panning, keeps one toolbar on narrow windows (no duplicate bottom dock), and its shortcuts appear in the keyboard cheat sheet.

- The Add media dialog shows a “release to add” drop overlay while dragging files, matching the home and image-edit drop feedback.

- Bulk edit keeps the change counter and reset action sticky while scrolling long field lists.

- The keyboard shortcuts dialog merges the duplicate T rows (tags search / tag tray) and lists image viewer keys.

- Filter empty states list the active conditions as chips, so it is clear what cut the results before clearing or editing filters.

- Select and Filters buttons show their S / F keyboard shortcuts in the UI, matching the sidebar and inspector hints.

- Favorite cards on the smallest grid size keep a filled heart instead of a pink corner dot, so favorites stay readable without hover.

- Enter in the sidebar tag search opens a single match or creates a tag only when nothing matches, reducing accidental near-duplicate tags.

- Batch media type detection indexes configured extensions once instead of reparsing every type for each file path.

- Tag category pickers reuse catalog indexes while building nested labels, avoiding full catalog scans for each option.

- Pinned metadata sorting indexes assignment orders once per sort instead of scanning assignments for every comparison.

- Media lookups for hover, editing and bulk actions reuse cached ID indexes instead of repeatedly scanning loaded lists.

- Notifications move to the far right of the open inspector header, after its action buttons, so the bell stays available while selecting items or with the inspector open.

- Selection mode keeps global search in the header and surfaces Edit and Delete with E / Delete hints.

- The inspector shows an explicit “N selected” state for multi-select instead of the first item’s metadata.

- Player loading and buffering share one status notification with a compact spinner, connection speed and source details.

- Tag categories sort custom field values through a unique-keyed LEFT JOIN instead of a scalar lookup per tag, reducing sorting overhead while retaining missing-value defaults and stable ordering.

- Date filters on custom media/tag fields evaluate calendar-day comparisons inside a single metadata lookup, avoiding a second fetch while preserving local-day and missing-value semantics.

- String filters on custom media/tag fields avoid repeated metadata lookups for empty checks, inequality and substring matching while preserving Unicode, literal wildcards and missing-value semantics.

- Tag pages with a banner use a clean edge into the page content without a gradient overlay.

- Numeric and rating filters on custom media/tag fields read each metadata value once instead of repeating its scalar SQL lookup for empty-value checks and comparison.

- Cold visual duplicate searches use exact Hamming-band candidate indexes and cached 32-bit hash words to avoid unrelated grid, frame and thumbnail comparisons, preserving groups, evidence and weak-match ordering. Historical thresholds and malformed fingerprints retain the existing fallback behaviour.

- Tag list totals skip assignment-count aggregation joins used only for sorting, avoiding a second scan of media/tag links when opening categories sorted by media, video, image or tag counts.

- Media country filters evaluate country lists once per tag and reuse the matching tag set while checking media links, reducing repeated country parsing in list counts and exact-country filters.

- FTS name search ranks and limits matching media IDs before loading image/video dimensions, avoiding metadata lookups for hits outside the result limit.

- Standard media grids release distant card components while retaining measured layout shells, reducing DOM and memory growth during long scrolling. Cards restore before entering the viewport; focused controls, expanded metadata and active context-menu targets stay mounted.

- Search counts for pinned-tag filters run as SQL aggregates instead of transferring every matching media name to JavaScript.

- Global text search prepares each query once per result list and skips word/CamelCase tokenization when substring matching already succeeds, preserving Unicode matching.

- Fallback filtering prepares text, extension and metadata-ID conditions once per request and stops checking an item as soon as an AND/OR result is decided.

- Tag lists and fallback filtering prepare database rows using an ID index instead of repeatedly scanning the growing list, reducing overhead for large tag catalogs.

- Automatic video storyboard generation remembers grids already found on disk within the current card window, avoiding repeated file-existence requests when revisiting visible cards.

- Viewport tracking materializes visible card IDs only when needed instead of copying the full list for every visibility notification, and skips unchanged windows to avoid redundant thumbnail prefetch work.

- Media cards start loading sooner: page settings, filters and pinned fields load in parallel, the existing media-type catalog is reused, and closed login, keyboard-shortcut and import dialogs load when opened. Startup catalog loading also overlaps machine identification.

- Bulk card refreshes and metadata edits reuse ID indexes for loaded lists and server responses instead of repeatedly scanning every card.

- Removed the virtual-scrolling Appearance setting and its search entry. Variable-height cards, lists and timelines use regular progressive rendering. The initial card batch fills the current viewport before mounting the rest of the loaded page; fixed-height minimal cards and chips automatically use virtual scrolling for large lists.

- Cards, folders, playlists and markers share a cached selection lookup instead of scanning every selected ID for each rendered item, reducing work when many files are selected.

- Home opens faster on big libraries: the year recap and created-at calendar reuse their results for a minute (cleared when media change), and library health counts generated previews with one indexed query instead of hundreds of chunked ones.

- The sidebar tag tree loads the saved tag order of all expanded categories with one request at startup instead of two requests per category.

- AI-index status updates counts from changed media/embedding rows instead of rescanning every preview folder and media row after each embedding write. Preview inventories refresh only when their directories change, with explicit and periodic full reconciliation; transaction rollbacks, library restoration and external database writes remain safe.

- CLIP text and similar-media searches use exact top-K selection in a persistent worker-owned vector index. Warm queries send only query vectors; embedding and media-type changes update individual index entries, with reloads after external writes or library changes.

- Cold start reaches first content sooner: the API answers `/api/ping` before Pro media counting and machine-id work, plugin bootstrap and machine identification no longer block the content-ready barrier, and dialogs plus inspector/review chrome mount with (or after) first content instead of with the empty shell. Shared `[startup]` phase marks and `scripts/bench-cold-start.mjs` record Electron → API → UI timings on one clock.

- Similarity grouping indexes exact-copy candidates by fingerprint, size and compatible media type instead of scanning every remaining card, preserving original selection, member order and match evidence.

- Visual duplicate searches reuse bounded per-library results and run clustering in a worker, keeping the server responsive. Cached results are invalidated after database changes, library restoration and library switches.

- Background processing of SFTP NAS files (metadata, posters, fingerprints, copy checks) reuses idle SSH connections shared with playback and browsing instead of opening a new one for every step and FFmpeg range read, cutting handshakes per file and leaving more of the NAS session limit to playback.

- Library sizes in Settings → Databases are measured at most two at a time and reused for 30 seconds, so opening the page no longer runs a disk walk over every library's generated files at once. Deleting, compacting, merging and clearing generated data refresh them.

- CLIP similarity keeps its in-memory index current when a single embedding is written instead of reloading every vector, so Home "Similar", visual search and automatic tagging no longer stall the server while CLIP indexing runs. The CLIP indexing status now tracks row changes incrementally and reuses unchanged preview inventories.

- The app starts with less code: the bundled changelog and version history load only when a changelog or "What's new" dialog opens or an update is offered.

- Libraries keep SQLite planner statistics up to date (a bounded `PRAGMA optimize` when a library opens and closes), so complex tag and metadata filters keep using the right indexes on large libraries. The desktop app also reads the library database through memory mapping; Docker/NAS servers keep plain reads.

- Change history keeps about the last 500,000 recorded field changes (roughly 100 MB). Older operations are removed whole in the background, and the newest operation is always kept, so the latest bulk edit stays undoable even on very large libraries. Before, every bulk edit grew the journal without limit (replacing 3 tags on 200,000 images adds about 1.2 million entries). Settings → Change history shows how much the journal holds and can clear it.

- Markers are indexed by video and by tag, so opening a video in the player, chapter detection, deleting many videos and deleting or merging tags no longer scan every marker of the library (about 1000× faster lookups on a library with 100,000 markers).

- The tag page opens its media grid sooner: the tag and its category load together, the checks for the tag's header, avatar and main photo go out as one request instead of four in a row, and the completeness lookups run side by side.

- Merging copies no longer waits for an offline NAS over and over: after two failed connects in a row the connection is skipped for 30 seconds, so the next merges, copy checks and preview jobs keep its files as unavailable copies at once instead of each waiting for the network timeout (in one library, about 1,500 merges took 5–10 s each, almost all of it waiting for an unreachable WebDAV server). Editing or reconnecting the NAS clears this at once.

- WebDAV copies start playing and seek faster. WebDAV connections are reused like SFTP ones instead of checking the root folder before every request, and a read right after its stat no longer asks for the file's details a second time: each Range request of a WebDAV file makes two fewer round trips to the server (2–3 instead of 4–5; logs showed about 0.95 s to the first byte on average, mostly spent on these round trips), and remote fingerprints need about half the requests.

- Tag grids with "Number of media" shown on cards ask for all visible counts in one request instead of one request per card, so the counts no longer hold up the tag photos. The server counts each tag once instead of twice and, for tags not set on folders, in a single SQL aggregate (40 cards on a 50,000-item library: about 90 ms of blocking server work and 40 requests before, about 35 ms and 1 request now).

- Card previews appear sooner when a grid loads. Image cards no longer send an extra existence request next to every thumbnail and download the same thumbnail once instead of twice (card and prefetch now use one URL); tag cards request their photo at once instead of waiting for a file check first. Checking whether media files are still on disk no longer delays thumbnails when a library sits on a slow or sleeping drive or NAS share: the server keeps more I/O threads and runs at most 4 such checks at a time (in a synthetic test with a 100 ms disk, the slowest thumbnails dropped from about 210 ms to under 2 ms).

- Image mosaic, squares and card grids no longer flash black rectangles while scrolling: image thumbnails paint as soon as the browser has them (a plain image instead of Vuetify's lazy image, which waited a few frames even for cached thumbnails), and a still-loading tile shows the neutral placeholder instead of black.

- Grid thumbnails load with less server and network work. The server reads a JPEG thumbnail's size from its header and serves it as-is when it already fits the card, without starting the image decoder (about 0.2 ms instead of 1 ms per card thumbnail). Video cards no longer send an existence request next to each thumbnail on a plain load; a missing poster is still created after it fails to load. Background warm-up of upcoming thumbnails skips the cards already on screen, starts with the ones ahead of the scroll direction and runs at low network priority, so it no longer downloads visible thumbnails a second time or delays them.

- The server remembers its on-the-fly thumbnail downscales per file version (up to 32 MB of resized images, plus a "no resize needed" note for every file), so a card thumbnail requested again — after the browser cache expires, by a second device, or by a card and its prefetch at the same moment — no longer runs the image decoder (96 card thumbnails: about 200 ms of server work before, under 1 ms when known).

- Quiet metadata backfill for cards (missing sizes, durations) no longer hangs on a sleeping, hung or unplugged network share or external drive: it asks the drive once per batch, waits at most 2 seconds, and skips that drive's files instead of checking and probing each of them (such batches took from 5 seconds to 19 minutes before). Slow or skipped batches are logged in `server.log`.

- Missing-file checks look at the drive or network share first (`/Volumes/…`, `/media/…`, `/mnt/…`, drive letters other than C:, `\\server\share`): when it is unplugged or offline, all of its files are marked missing with one check instead of one per card, and a hung share no longer ties up a check per file. Drive answers are reused for 10 seconds; the app also remembers up to 20,000 checked files instead of 2,000, so scrolling back through a large mosaic does not check them again.

- Home "Similar" checks whether the library has CLIP vectors by looking for one instead of counting them all (about 95 ms → under 1 ms on a library with 20,000 indexed previews).

### Added

- Optional automatic image tagging learns from existing library labels in selected categories, indexes available previews with the installed CLIP model, and adds only tags shared by at least three separate close examples. Background work is resumable, changes support history undo, removed predictions stay removed, and automatic assignments never become training examples.

### Fixed

- The grid “Playing” plaque follows the playlist cursor immediately on next/prev instead of staying on the previous card until metadata finishes loading, and the label is shorter so it fits the poster.

- The unread-dot badge on the notifications bell sits at the top-right of the icon instead of overlapping its left side.

- Player Escape leaves fullscreen before closing; idle chrome auto-hides in the windowed dialog too and fades out instead of vanishing; subtitles sit above the control bar; a scrim click no longer closes playback while the video is playing or fullscreen; the cursor stays while status or up-next overlays are visible; and XS grid cards show an icon-only “Now playing” plaque.

- Keep the floating quick-action menu anchored to the window corner when macOS scroll containment is enabled.

- macOS native mpv playback blurs the actual video frame on the GPU beneath frosted controls, panels, the window title bar and status messages, preserving sharp HTML content and rounded corners without sending video frames through IPC.

- Player controls stay visible while paused, hovered or editing even if a fullscreen hide timer was already pending. The central connection status uses a frosted surface below controls and menus, and native mpv controls have a denser tint for readability over the separate video surface.

- Media cards on the grid show a centered “Now playing” plaque on the poster of the video open in the player, including playback in a separate player window.

- macOS Electron sidebar chrome shows the clear system sidebar material instead of a tinted overlay.

- Global search opens tag pages without depending on the dialog's closing animation completing.

- macOS tray menus use native status-item menu tracking so they can open while another application occupies a fullscreen Space.

- macOS: Install update closes all windows and quits the app on its own even with minimize-to-tray on; if a window still refuses to close, the app quits after a few seconds so the update installs. Install requests are logged in `main.log`.
- The player names the exact source it streams from — the chosen copy or the offline copy — instead of listing every connection that holds the file.

## [3.3.0] - 2026-12-05

### Added

- Video editing and the inspector align the suggestion icon with field icons and fits as many suggested tags as the row allows, showing More only for overflow. It suggests tags shared by similar indexed videos in a compact row: accept individual tags into the form, see color-accented suggestions with a click-only explanation panel above the hint icon with a separate list of contributing videos with thumbnail previews and the specific tags each one supports, labelled as matches by video frames. Equal-height rows keep tags on one line with a hidden-tag count; previews use the card hover/live/big-preview settings and open playback over the editor without saving or closing it and more tags in a plain compact dropdown, with category icons in both the strip and the dropdown; dropdown rows show a colored icon and plain text and inspect the contributing video names. Suggestions do not start indexing or change saved metadata automatically.

- Appearance settings can disable the enlarged card and blurred background when opening a context menu.

- Tags can be dragged from the sidebar onto media and tag cards to assign them.

- The file menu of a card (or a selection) can detach all copies except each card's main one, after a preview. Files are not deleted.

### Changed

- The context menu closes when the window loses focus, e.g. after a click outside the app.

- The detach-copies-by-prefix dialog shows the plan as cards with removed and kept paths, and its detach button sits left of Check, showing the copy count once there is something to detach.

- The context menu of a tag on a card says «Убрать» in Russian instead of «Удалить», so taking a tag off a card no longer reads like deleting the tag.

- The player connection and buffering overlay shows the resource name and icon.

- The media context menu groups opening, card data, related media and file operations consistently for one card and a selection. Collection actions appear next to editing; specialized folder organization is under file operations. Copy titles, file names or full paths for one or several cards. A single selected card retains its opening and similarity actions; missing files offer a single locate command. Submenus respect disabled actions and support opening by click or keyboard. Bulk file operations check the selected originals and report skipped missing files instead of depending on the card used to open the menu.

- The sidebar Tags section header now has a single actions menu (all tags, expand/collapse, add category, edit) instead of four buttons, and the tag search highlights the matched letters in tag and category names.

- Scrolling the media grid is smoother: inserting a row no longer re-styles the whole page, and opening a context menu no longer makes later page changes slower.

- Dragging a tag is easier to follow: tags from the sidebar and the session focus tray show a clear pill preview with the tag color, icon and category; sidebar categories that can take the tag are marked while the others fade, and the hovered one is highlighted with a drop icon; media and tag cards show a quiet drop outline during the drag and an “Add” / “Move” label on the card under the cursor.

### Fixed

- Registering a license key failed with "Network Error": requests to the license site no longer carry the app's own session token and client header, which its CORS check refused.
- A background task no longer keeps the computer busy while MediaChips sits in the background: the task gear on the notifications bell no longer spins, and other spinners and progress bars pause until the window is focused again (an idle window with a running task spent about 30% of a CPU core redrawing the spinning gear).
- Dragging a file (for example a screenshot) from another app across the MediaChips window no longer brings MediaChips to the front: the window used to cover the app you were dragging to, so releasing the mouse added the file to MediaChips. Files are added only when you actually drop them on MediaChips.

- The Country filter on tag pages: "excludes" no longer hides tags without a country, and country names that contain a comma work ("only Korea, Republic of" finds those tags, "Congo" no longer also matches "Congo, The Democratic Republic of the").

- Lists opened from the home page and Session focus (added on a day or in a month, favorites, continue watching, with/without focus tags) always match all of their conditions: a media page left in "match any" mode showed the whole library for a day or month.

- The Markers page sorts marks into Bookmarks and Chapters the same way as the player: a bookmark whose icon was saved as `mdi-movie-open-outline` counts as a chapter, and a tagged bookmark with the chapter icon no longer disappears from both filters.

- Text filters treat a field saved as an empty string like a field with no value: "includes" with an empty search text no longer matches it, and "excludes" keeps it.

- Folder tags and the "under folder" filter treat `_` and `%` in folder names literally: a tag on `my_stuff` no longer also applies to files in `myXstuff`.

- File sizes use binary units consistently (1 KB = 1024 B): 1,000,001 bytes shows as 976.56 KB instead of 0.94 MB.

- An invalid regex in a filter row now blocks applying the filters, like other missing values, instead of silently matching nothing.

- Dates in the version history, changelog, library list, source refresh times and the media overview follow the app language instead of the system one.

- Reordering tag categories shows an error when saving the new order fails, instead of the order silently jumping back.

- After the upgrade, a one-time background task re-reads the size of local videos already in the library, so files affected by the cover-art and rotation fixes get correct resolution labels without a manual update. It runs a few files at a time, pauses while heavy tasks run, resumes after a restart and shows in the Tasks panel.

- The Errors tab of media adding says why each file failed instead of listing only its path, and a failure to link tags parsed from file paths is reported there instead of stopping the remaining import steps.

- Notifications about missing files, playlists without playable videos, paths that cannot be opened, and copying or moving entries in Folders are translated.

- Date filters take the day of stored timestamps in local time: media edited at 23:30 on Jul 6 matches "Jul 6" instead of "Jul 7" when you are east or west of UTC. Date fields stored without a time keep their day. On Docker/NAS servers this follows the container's `TZ` setting.

- Global search matches notes, text file content and tag names in any letter case for non-Latin queries too ("отпуск" finds "Отпуск"), without slowing down Latin searches.

- Toggling favorite or rating on a card, deleting a tag, reordering a playlist, creating a marker in the player studio, opening a tag in a new tab, hiding a tag category and pinning, reordering or hiding fields in a media type now show an error when the request fails. A failed playlist reorder reloads the saved order. The "tag deleted" notice is translated.

- Resolution labels and grouping account for wide and portrait frames: cinema-wide 4K (3840×1600) shows as 4K / UHD instead of 1600p / FHD, 1920×800 as 1080p, and a portrait 1080×1920 clip as 1080p instead of 1920p.

- Bitrates are shown in decimal units with one decimal below 10 Mbps, matching other players: 1.5 Mbps no longer reads "1 Mbps" and 800 kbps no longer reads "781 Kbps".

- Filter dates are formatted in the app language for Italian, Korean, Polish, Turkish and Traditional Chinese too.

- Failed requests now show an error instead of failing silently when renaming a playlist, smart playlist or tab, removing a video from a playlist, removing a tag from a card, opening a tag in a new tab, adding a tab or media type, deleting a marker, and saving filters or a named view. The tab editor stays open with your changes when saving fails, and filters are still applied when saving a filter row fails.

- Text filters and the marks search now ignore letter case in any language: "includes отпуск" finds "Отпуск", "equal über" finds "ÜBER". Before, only Latin letters were case-insensitive.

- The "regex" filter condition works again instead of failing the list; an invalid pattern now simply matches nothing.

- Text filters treat `%` and `_` literally, so "includes 50%" no longer matches "500" and "my_clip" no longer matches "myXclip".

- Pagination buttons in the media grid have translated tooltips and screen-reader labels.

- Date filters compare whole calendar days for every condition: "greater than Jul 6" no longer includes media edited later on Jul 6, and "less than or equal Jul 6" now includes them ([#146](https://github.com/fupdec/MediaChips/issues/146)).

- Videos with embedded cover art (common in MP4 files from Apple apps and in MKV) now report the real video resolution instead of the cover's size, for example 4K instead of 720p ([#157](https://github.com/fupdec/MediaChips/issues/157)); conversion and live playback no longer pick the cover image as the video. Videos already in the library are corrected automatically in the background.

- Portrait videos recorded on phones (stored as landscape frames with a rotation flag) now get portrait width and height, so cards, the vertical badge and orientation grouping match what the player shows. Videos already in the library are corrected automatically in the background.

- The Source filter's "only" condition now finds cards stored only on Google Drive, NAS or another remote source; before, it never matched a remote card because each one also carries its connection.

- Moving cards to Trash now warns when selected cards hold several file copies (for example a local file and a Google Drive copy) and offers to detach one source's copies from the selected cards instead, keeping the cards and their other files.

- Media cards and the thumbnail in the edit dialog no longer show a thin grey arc along the rounded top corners.

- Bulk duplicate merging no longer shows an extra toast listing unavailable backup files alongside the group summary.

- The app bar selection menu now shares bulk actions, submenus and availability rules with the card context menu.

- Date equality filters now match the entire selected day instead of only timestamps at midnight.

- The "connection to the server lost" banner no longer covers the window buttons (Windows caption buttons, macOS traffic lights) and the window can still be dragged by it.

- With "Sync dark mode with the system" on, the app now follows the OS switching between light and dark while it is running, not only right after the option is toggled.
- On macOS, "Install and restart" after an update download now actually quits and relaunches the app instead of leaving it open until it is closed by hand.
- The "What's new" and version history dialogs are readable in dark mode: their entries no longer show as white cards with white text.
- Scrolling a library with NAS (WebDAV, SFTP, FTP) media no longer stalls: reading metadata and covers from the NAS now runs fully in the background, pauses while you scroll and resumes shortly after, instead of holding up the cards and pages being loaded.
- The Openverse photo search dialog is translated into all languages instead of showing English outside English and Russian.
- "Update file info" on NAS media probes the file again and waits for the result, so it corrects size, duration, resolution and codec after a file was replaced on the NAS, even right after a failed attempt. NAS items in a selection are refreshed one at a time.

### Security

- Updated the WebSocket library used by the server (LAN and Docker) to fix a memory-exhaustion denial of service, along with other dependency fixes.
- With LAN access on (including the Docker image), the server only answers requests addressed to an IP address, a local name (`nas`, `*.local`, `*.lan`, …), this computer's name or `MEDIA_CHIPS_PUBLIC_HOST`, so a web page can no longer read the library through DNS rebinding. If you open MediaChips through your own domain behind a reverse proxy, add it to the new `MEDIA_CHIPS_ALLOWED_HOSTS` setting (comma-separated, `*.example.com` allowed); such domains are also accepted as browser origins now.
- Downloading a picture from a URL (tag photos, posters from TMDB and scrapers) refuses addresses on this computer and the local network, including through redirects, so the download cannot be used to read routers, NAS admin pages or cloud metadata services.
- Tag and media synonyms, tag names in the tag picker, filter values, marker times and confirmation and error dialogs are now escaped like other library text, so markup in imported metadata cannot inject content into the app. A test keeps every raw-HTML spot in the interface escaped or explicitly reviewed.
- The desktop app's main process only answers its own pages: requests from any other page or frame are refused. "Open" on a program, script or app bundle shows it in its folder instead of running it, and drag previews read image files only.
- The server hands out documents, text files, archives and other non-media files only when they belong to the library: an item, a verified copy, a file in a watched folder (or, in Docker, under the media roots). Pictures, video and audio still open from any folder, so previews before adding keep working; a text file outside the library can no longer be read through the app.

## [3.2.0] - 2026-12-05

### Added

- Tabs can be moved between the header and the sidebar from their context menu, and the Tabs section of the sidebar has a button that moves them back to the header.

### Fixed

- Settings scroll under the header like the rest of the app instead of being cut off at its lower edge, and start a little higher.
- The Source and Availability filters show translated names, and the Availability row is as compact as the others (its note about the last saved state is now a tooltip).
- Header buttons such as "Select visible" no longer stay highlighted as if pressed after a click, and the selection chip in the header shows just the item count (the size is in its tooltip) on a more opaque background.
- Tag page: the media grid shows right away instead of only after a filter is applied, and the pinned control deck sticks to the top of the page instead of covering the pagination and the first row of cards.
- Moving a whole page of media to Trash (select all visible, then delete) no longer leaves an empty grid: the page reloads with the remaining items, and a bulk delete that thins out a page refills it.
- Trash is a wider window whose list fills its height, with compact rows that show file size, deletion date and readable NAS/cloud paths (no more `%23`/`%20`).
- Trash shows every deleted item instead of only the newest 500, and has bulk tools to undo an accidental bulk delete: search by name or path, a "Deleted" filter that lists each delete operation with its time and size, Select all / Clear / Invert selection, Shift+click ranges, Cmd/Ctrl+A, a per-item button that selects everything deleted together, and Restore / Delete forever buttons that show how many items they affect. Large restores no longer time out, and "Empty trash" always empties the whole tab and says how many items it removes.

### Security

- A library saved by a newer version of MediaChips is no longer opened: the app shows a banner and refuses library requests (listing, filtering, deleting) instead of only logging the error, so older code cannot change the wrong items. Switching libraries and restoring backups still work. Folder watchers and catalog sync stand by too.

## [3.1.0] - 2026-12-04

### Added

- The player error card names the source the file is played from (NAS, Google Drive, OneDrive, Dropbox, web link or local files) with its icon.
- Optional tabs in the sidebar (Settings → Appearance → Navigation): open tabs are listed in a sidebar section with full names instead of the header, and can be reordered, closed and edited there. A one-time hint offers the option once a tab is open.

### Changed

- Tag pages now show the banner across the full width at its own proportions, above one unified profile card with avatar, portrait, media counts and metadata; without a banner the card starts right below the header. A banner button on the card opens the banner cropper directly. The metadata heading is a quiet label with a collapse arrow, and the total media count no longer repeats the per-type counts under the tag name.

- The live demo explains its unavailable features once per page load; the explanation remains available on the demo badge.

- The player timeline takes clicks and drags over its whole height: wherever the hover dot shows, the cursor turns into a hand and a press seeks there.
- Mark studio: the marks lane sits a little higher above the seek track, so pressing near the track seeks instead of starting a new mark.
- The 30-day Pro trial now allows unlimited media imports; the free 300-item limit resumes after the trial without removing existing media.

- New libraries no longer show rating and favorite in card descriptions by default (Settings → Appearance → Cards). Existing libraries keep their choice.
- Page actions in the header (open random, review mode, edit tag category, create tab) are buttons whenever they fit; only the ones that don't fit move into a "…" menu, which disappears on wide windows.
- Compact window header: the page now scrolls under a transparent header. Its buttons and tabs sit on dense, nearly opaque backgrounds (no blur, so scrolling stays smooth) so they stay readable, and a soft fade replaces the hairline once content passes beneath. The divider lines under the sidebar and inspector headers are gone.
- Compact window header stays one row: buttons never wrap, notifications are always visible, and tabs are as tall as the header buttons. In selection mode the count and total size show as one compact chip (full wording in its tooltip), and the "Please select items" hint is gone.
- Tag page: playing and exporting clips and finding similar moments moved from the panel on the page into one "Clips" menu in the header.
- The pink glow around favorite cards is shorter and no longer spills far onto neighbouring cards.
- Context menu opens instantly at the cursor and never moves when the enlarged card lands: the card takes the side of the menu where it shows biggest (over the sidebar too). The page behind the enlarged card is only blurred, no longer darkened, and the light shade around the target under the plain menu is gone. A right-clicked tag chip on a card is no longer enlarged and checked while its menu is open. The focus frame around the current card hides while the menu is open, and clicking a card description no longer plays a ripple.

### Fixed

- Smoother scrolling under the header, on the tag page and in the similar-media and face-results grids: header buttons, the tag-page header, fields and panels, and per-tile badges no longer blur what is behind them (each blur was redrawn on every scroll frame).
- Faster opening of media pages with large tag catalogs: cards look their chips up by id instead of scanning every tag, and the sidebar tag tree re-sorts only the category whose order just loaded.
- Grid cards no longer keep an empty row at the bottom for the "⋮" button; it floats over the card corner again.
- The shadow around the enlarged card next to the context menu no longer vanishes from its lower part when the details finish unfolding.
- Enforce Pro access on the server for paid operations and background duplicate auto-merging.

- Docker: built-in CLIP search and face detection no longer fail with `ld-linux-x86-64.so.2: No such file or directory`. The image is now based on Debian (glibc) instead of Alpine (musl), so the bundled ONNX runtime can load.
- **The media grid scrolls smoothly again** — the duration, resolution, rating, heart and menu chips on every card each had a live background blur, and once the blur started working in the desktop app the grid rendered hundreds of them on every scroll frame. The chips now use a denser tint without blur; marker cards too.
- **Cards update after editing a video in the separate player window** — saving the video's info, trimming it or changing its markers from the player window now refreshes its card in the main window right away instead of showing the old data until the list was reloaded.
- **The native player no longer shows "Buffering" over a video that plays on** — after a jump on a slow NAS or cloud stream the player could miss mpv's "seek finished" signal and keep the loading box on screen while the video ran normally.

## [3.0.0] - 2026-12-04

### Added

- **Drag photos onto a tag's main image, avatar or header** — in the tag edit panel, drop an image file or a photo from the tag's photo row onto the large preview or one of the Main / Avatar / Header tiles: it becomes that image at once, cut to the right shape around the centre of the picture (a new file is added to the tag's photos too).

- Search Openverse by tag name and import photos inside the app, preserving author, source and license alongside the local image. Search is available in the tag edit dialog header, including when the media panel is hidden; the search dialog uses compact controls, image cards and subtle status messages matching the metadata search dialogs. On imported photos the credit is a small © button over the picture: hovering or tapping it shows the author, source and licence links and a note that the image may have been cropped or resized.

- **Unified Windows header** — application menus with section icons move under the app icon alongside the toolbar and open instantly, including submenus, without an extra blurred frame; languages follow the same order as Settings; window buttons stay above the inspector at the right edge with a reserved drag area. The compact sidebar header shares the same row, including when the inspector is open. The sidebar toggle keeps the same position when the panel is shown or hidden, the labelled sidebar search has no redundant tooltip, and the floating sidebar shadow fades out as the panel slides away.

- **Compact window header** — Enabled by default unless explicitly disabled in Settings → Appearance → Navigation; hides the top app bar: search, notifications and other global controls move into the sidebar header, page actions and tabs sit in a header that stays above the scrolling content. The sidebar toggle moves to the top of the sidebar. On macOS the top of the sidebar is a title bar row shared with the window buttons, with the sidebar toggle right after them, notifications at the other end and search below; the content header lines up with that row, its empty part drags the window, and the room for the window buttons goes away in fullscreen (the collapsed sidebar widens to hold them centred). On macOS the sidebar uses the translucent system sidebar material (turned off while the player is open, so native video stays visible), the window greys out its selection and header when it is not active, and the content header gets a hairline and a soft shadow once the page scrolls under it. Buttons in the sidebar header are rounded squares like the navigation links, all their tooltips open to the right, and a more menu (change history, help) sits at the bottom of the sidebar next to Settings — or just a Help button when change history is hidden, so the top keeps only the sidebar toggle and notifications. With the bottom navigation bar the compact header stays too: search, notifications and the more menu (change history, help) sit in it, and on macOS it leaves room for the window buttons. `chromePreview=sidebar` in the route query still turns it on for one session.
- **Reorganized bottom of the sidebar** — Inbox and Trash are full rows above Settings (Trash moved out of the compact header's more menu). Inbox shows the number of new and lost files as soft green and red pills instead of two overlapping badges on a small icon. The collapsed sidebar keeps the same order — Inbox, Trash, Settings — marks new and lost files with small dots and lists the counts in the tooltip.
- **Window menu on Windows** — the app icon at the left of the Windows title bar opens a window menu (Restore, Minimize, Maximize, Close) like native programs; double-clicking the icon closes the window. System bar menus show their icons, keep one label indent and show shortcuts as flat keys; a check mark at the right marks the options that are on. The minimize, maximize and close buttons now look like the native ones of the Windows version the app runs on — rounded glyphs, a soft hover and a #C42B1C close on Windows 11, square glyphs, flat grey states and a #E81123 close on Windows 10 — and sit flush against the right edge of the window.
- **Open several tags in tabs at once** — in selection mode on a tag page the context menu has "Open in new tabs", which opens a tab for every selected tag in selection order.
- Optional compact toolbar preview (`chromePreview=compact` in the route query) groups trash, history and documentation under one menu while keeping search and notifications visible.

- **Website demo** — a separate static, read-only build with a generated sample library lets visitors explore the interface without installing the app.

- **Back up the current library in one click** — Settings → Storage has a "Create backup" button next to "Add new database" that backs up the active database: it makes a backup right there, shows a check mark and updates the backup count, without opening the backups dialog. Any backup (from this button or the backups dialog) now shows a notification when it starts and stays in the Tasks list until the archive is written, also in other windows and on other devices, so a long backup of a big library is not forgotten. Backups go through the task queue: only one runs at a time and none during a library reset.
- **The context menu shows its card** — right-clicking a card in a grid now lifts the card, enlarges it and places it next to the menu over a dimmed, blurred page, and the card unfolds into a detail view under its preview: name, path, rating, file information (resolution, duration, size, codec, dates…) and all tags and fields. Right-clicking a tag chip (on a card or in the quick filters of a tag page) a tag's tab, a home widget or a global search result grows that tag's card with its picture, counts and fields out of the chip. Media outside a grid (home widget, search result, folder browser list) gets its own card the same way. In select mode the other selected cards fan out behind the lifted one with the number of selected items, since the menu acts on all of them. The card flies back when the menu closes. When the window has no room for both (or in the list view), the menu opens at the cursor as before.
- **Context menu on tag page quick filters** — the chips in a tag page's quick filters have a context menu (edit, copy, add to the tray, open the page or a new tab).
- **Double-click the timeline to add a marker** — double-clicking the player's timeline opens the marker editor at that point (in library videos, outside trim mode). Double-clicking a marker on the timeline (also in the marker track) opens it for editing. Adding or editing a marker no longer opens the marker list panel. In the marker preview above the timeline, a narrow (portrait) preview shows only the start time, and a marker without a caption shows a round badge with its icon instead of an empty label.
- **Search forgives the wrong keyboard layout** — when the global search or the command palette finds nothing, it retries the query as if typed in another keyboard layout or input mode and says so above the results ("Showing results for “sfw” (keyboard layout corrected)"). Covers every interface language: Russian/Ukrainian ↔ English ("ыац" finds "SFW", "yfcnhjqrb" finds "настройки"), Korean 2-set, Japanese romaji ↔ kana ("firuta-" finds "フィルター"), Zhuyin, German QWERTZ, French AZERTY, Turkish Q, Spanish/Italian/Portuguese letter keys, full-width input, and Cyrillic spelling of Latin words ("сфв" → "sfw"). Turn it off with "Keyboard layout correction in search" in Settings → General.
- **Sort duplicate groups** — the duplicate review dialog can sort groups by match accuracy (the weakest match in a group decides, so doubtful groups end up together), number of files, total size, best resolution or name, in either direction. The choice is remembered; sorts that do not apply to the current search (accuracy when grouping by name) are not offered.
- **Photos of performers** — a tag page now has a Photos tab (always shown for performer categories, for other tags once they have a photo). Add pictures from files, by dropping them onto the tab or from a URL, open them in a full-screen viewer, reorder them by dragging, delete them, or make one the main image. They are copied when a tag is duplicated, follow it when tags are merged and are included in backups. Automatic ThePornDB performer lookups now save up to eight of the performer's other pictures as photos; running the lookup again adds only pictures the tag does not have yet.
- **Performer photos as face references** — when faces are remembered for a performer (and in the enrollment quality check), the added photos are used after the main image and avatar, favorites first and at most twelve. Only clear single-face photos that are not near-duplicates of an already remembered face are kept, and the limit of remembered faces per performer is unchanged. Rebuild the face library to pick up photos you added earlier.
- **Face readout on the Photos tab** — for performers of the face-recognition category the Photos tab shows the same A–D face-reference badge as the tag editor, and every photo that was checked gets a face icon coloured by how good a reference it is (favorites are checked first, at most twelve). The readout refreshes a moment after photos are added, removed or marked as favorites, so you can see which photos help recognition.
- **Tag photos in the header carousel** — the image carousel in the tag page header now shows the tag's photos (favorites first) after the main image; it has no dots, and its arrows appear on hover, so they are visible without opening the Photos tab.
- **Reworked images in the tag editor** — the image area of the tag editing dialog now shows the selected image large (click to open the viewer), a strip of labelled thumbnails for every slot (main, avatar, header; empty slots are dashed), and actions for the selected image: edit or replace, delete. Below it are the tag's photos: add them from files or by dropping, open them in the viewer, use one as the main image or delete it, without leaving the editor.
- **Photos from the tag card** — hovering a tag card now shows a photos button that opens the tag's photos (with their year and caption) in the viewer, without opening the tag page. The same "View photos" entry is in the tag's context menu.
- **Select several photos** — the Photos tab has a Select mode to mark many photos and make them favorites, remove them from favorites or delete them at once.
- **Add scraper pictures to the photos** — in the performer scraper's image step every picture has an "add to photos" button (and there is "All as photos"), independent of the main/alt/extra slots. The marked pictures are saved as photos of the tag when the data is transferred; ones that are already photos are skipped.
- **No duplicate photos** — adding a picture that already is one of the tag's photos (same picture from a file, a URL, the library or a scraper, even resized or re-saved) is refused instead of piling up copies; library images that are already photos are counted as "already added". Photos added earlier are compared too.
- **Photo slideshow on tag cards** — hovering a tag card in the grid view now cycles through the tag's photos (favorites first, only photos whose shape suits the card, up to eight). The photo list is loaded on the first hover, so opening a page of cards costs no extra requests. The button with the slideshow icon on the Photos tab turns it on or off.
- **More from performer photos** — photos can be marked as favorites (heart), get a caption and a year (pencil), and the Photos tab can show only favorites, only one year, or move the favorites to the start. A new "From library" button picks images that are already in your library (by default only those tagged with the performer) and copies them into the photos; the image context menu got "Add to photos of a tag…" for the same thing, also for several selected images. The same image is never added twice, originals are not touched, and captions, years and favorites are kept when a tag is duplicated or merged.
- **Hand-made galleries** — "New gallery" on the Galleries page creates a gallery from images you pick (searchable by file name or folder). In a hand-made gallery you can add more images, drag images into the order you want (or send one to the start), remove single images and delete the gallery without touching the image files. Folder and zip galleries keep following their folder, so their image list is not edited by hand; they can only be hidden.
- **Photos and cover** — a tag keeps all its pictures as photos; the main image, avatar and header are made from a photo plus a crop. On the Photos tab (and in the tag editor) a photo's "Use as main image, avatar or header" opens a crop dialog (drag the frame, zoom, or go back to the automatic crop); the photos a slot is made from are labelled. The original photo is never lost, so changing the card shape of a category cuts main images again from the photos. The old Alt and Extra 1/2 images are moved into the photos automatically (the first time the app starts, or when the tag is opened): the image file is copied and synced to disk first, and only then the old file is moved into a `.migrated` folder next to it (never deleted), pictures that already are photos are not duplicated, and the main image is linked to its photo (or kept as a photo when none matches). New pictures from scrapers, TMDB, CamGirlFinder, face crops, uploads and edits are added as photos and the main image, avatar or header is cut from them; a picture that already is a photo is reused. Duplicating a tag keeps the same links. The hover buttons "1" and "2" on tag cards are gone: the photo slideshow replaces them.
- **Gallery from tagged images** — the Galleries tab of a performer has "Gallery from tagged images", which collects every library image already tagged with that performer into one hand-made gallery.
- **Performers are linked to galleries automatically** — when a gallery is found, the performers (tags of person categories) that are on at least 80% of its images, or set on its folder or any folder above it, are linked to it. A performer you remove later is not added back by a normal scan; the Rescan button on the Galleries page also fills galleries that have no performers at all. Generic tags are never used.
- **Gallery performers also tag the images** — linking a performer to a gallery, or adding images to a gallery that has performers, now also puts the performer tag on the images (an option in the gallery viewer, on by default; "Tag images now" does it on demand). The images then show up in the performer's Images tab, tag filters and review mode like any other tagged file. Existing tags are kept, nothing is ever removed (unlinking a performer leaves the image tags), and each run is one step in the change history. A note under the performer field explains that only tags of categories of the "People" kind can be added, and that the kind is set in the category settings.
- **Photos and gallery images open in the built-in viewer** — clicking a performer photo (together with the main/alt/extra images) or a gallery image opens the regular image viewer with zoom, slideshow and filmstrip, and you can move through the whole gallery. The viewer's "could not get the image" message is now a compact centered box instead of sitting next to the arrow. The Photos and Galleries tabs got side padding.
- **Add to gallery** — the context menu of images (single or selected) has "Add to gallery…": pick one of your hand-made galleries or create a new one on the spot.
- **Galleries page** — a new Galleries section in the sidebar (it can be hidden or reordered like other sections, and is in the command palette) lists every gallery with search, a performer filter, sorting (newest, title, rating, image count, date), a favorites filter and a rescan button. Cards open the same gallery viewer as on a performer page.
- **Galleries of performers** — folders and zip archives of images in your library are found automatically as galleries (a folder or zip needs at least two images; hand-made galleries are described below). A performer page has a Galleries tab where you link galleries to the performer, open them in a viewer, rename them, choose the cover, add other performers and hide galleries you do not want (a hidden gallery is not brought back by the next scan). Your edits survive rescans, galleries follow a performer when tags are merged and they are included in backups.
- **Identification statistics** — Settings → Plugins → scraper shows how many videos were matched, not found or never checked, how the matches were found (fingerprint, file name, review, manual) and a histogram of the confidence of file-name and review matches, which helps judge whether automatic file-name matching can be trusted on your library.
- **Find files of the same scene** — a new "Same scene (ThePornDB)" mode in Settings → Find duplicates groups videos that were matched to the same ThePornDB scene (different encodes, copies on other disks). Groups are marked "possible" and are never merged in bulk, because a shared scene can also mean a multi-part file. It uses the recorded scene lookups, so it only lists files that were matched, and only appears when the adult plugin is on.
- **Keep your video covers during automatic lookups** — a new setting, "Use the scene poster as the cover automatically" (on by default, so nothing changes until you turn it off), controls whether automatic, review and background lookups replace the video cover with the scene poster. MediaChips cannot tell a cover you chose from an automatic one, so this is a switch rather than a per-file check. The manual dialog still lets you pick a poster.
- **"Videos not looked up yet" on Home** — a new Home widget (enabled by default, configurable in "Customize widgets") shows how many videos were never checked on ThePornDB, with a button that looks them up. It appears only when the adult plugin is on and the ThePornDB key is set, and disappears when nothing is left.
- **New performers get their profile automatically** — when a scene lookup creates a new performer, MediaChips now fetches the performer's ThePornDB profile (image, aliases, country, other mapped fields) for it. Only an exact name or alias match is used, so a performer without one stays a plain name instead of receiving a stranger's data. Configurable with "Enrich new performers automatically" (on by default); it needs the performer scraper fields configured for that category, as before.
- **Automatic scene lookups no longer overwrite what you entered** — a new setting, "Only fill empty fields automatically" (on by default), makes automatic, review and background lookups fill only empty fields and add new tags or performers. A card whose name is still the file name counts as empty, so new files still get their real title. Turn it off to keep the old overwrite-everything behaviour. The manual dialog is unchanged.
- **Remembering which videos were looked up** — the scene scraper now records, per video, whether it was matched on ThePornDB (and how: fingerprint, file name, review or manual) or not found. A new "Find the unchecked" button in Settings → Plugins → scraper runs the lookup only for videos that were never checked, so files you already curated are not touched again and misses are not retried blindly. The record lives in the library database (a new table, kept in backups).
- **Automatic identification of new videos** — an opt-in setting ("Identify new videos automatically", off by default) looks freshly added videos up on ThePornDB in the background, without opening a dialog. Files that need a decision wait in the review queue. File fingerprints and names are sent to ThePornDB, as with any scene lookup.
- **Smarter batch scene scraping** — when a file is not found by fingerprint, the scene scraper now reads the studio, date and title from the file name and ranks ThePornDB candidates by title, length, studio and date. Files with several or uncertain candidates get a "Needs review" status, and a new Review view in the batch dialog lets you pick the right scene with the keyboard (1–3 choose, Enter apply, S skip). A new setting, "Apply confident file-name matches automatically" (off by default), fills clear-cut matches without asking.
- **Suggest tag images from your library** — the tag image editor has a new "Suggest from library" button: the local CLIP model matches the tag name against your indexed images and video frames and shows the best matches; pick one to load it into the cropper (for videos, the exact matching frame). Needs AI search to have indexed the library; nothing new is downloaded.
- **Page number field in the pager is easier to use** — it now has a tooltip and widens as you type, so multi-digit page numbers fit even when the current page has one digit.
- **Two ways to pick a thumbnail image** — the thumbnail editor now has "Choose file…" (the system file dialog) and "Browse in MediaChips…" (the built-in file browser, showing only images). Only JPG, PNG, WebP, GIF, AVIF and BMP are accepted by every method (including drag-and-drop), and the file must actually decode as an image.
- **Previous / next card in the media edit dialog** — round buttons on both sides of the dialog (or Alt+←/Alt+→) switch to the neighbouring card of the current list without closing the dialog; unsaved changes are saved first.
- **Media counts on tag page tabs** — each media type tab on a tag page now shows how many of its media carry the tag (directly or through a tagged folder).
- **Category kind** — a tag category can now be marked as "People" (or left generic) in its settings under Built-in fields on tag pages. It prepares kind-specific details such as age; existing categories stay generic. For "People" you can pick the date field with the birth date, and the tag page then shows the age in its top strip.
- **Markers in the video edit dialog** — the edit dialog of a video now lists its markers (type icon, time or range, label) under the overview, so you can see them without opening the player.
- **"I feel like…" on Home** — a new widget (enabled by default, configurable in "Customize widgets") with one-click mood picks that open the video list pre-filtered and sorted: short and great, for a long evening, fresh and unwatched, unwatched favorites, only the best, a quick snack, a marathon, hidden gems.
- **Year in review on Home** — a new widget (enabled by default, configurable in "Customize widgets") summarizing a year of your library: files opened, content time, files added and their size, new tags, opened files by month with the busiest month and day, top tags (click to open) and the most watched files, with a year picker. Counted by the date each file was last opened.
- **Forgotten treasures on Home** — a new Home widget (enabled by default, configurable in "Customize widgets") with favorites and files rated 4+ that were added over a month ago and not opened for 3 months, with a shuffle button.
- **Rename files from scrapers** — the TMDB dialog can rename the file on disk after applying data (preview shown, template `{title} ({year})` with `{studio}` / `{id}` configurable in Settings → Plugins → TMDB). The adult/Stash scene auto-apply renames too when "Rename file by default" is on. Existing files are never overwritten.
- **File browser dialogs** — the built-in file browser (folder pickers, add media, etc.) now has keyboard control: arrows / Home / End / PageUp / PageDown move a cursor, Enter opens, Space toggles selection, Backspace goes up, F5 refreshes. For local folders it can also create folders and files (toolbar, Ctrl/Cmd+Shift+N, Ctrl/Cmd+Alt+N), rename (F2) and delete (Del) from the keyboard or a right-click menu.
- **Folders explorer** — rename (F2 or the context menu; the extension stays unselected), create empty files (button or Ctrl/Cmd+Alt+N), new folder via Ctrl/Cmd+Shift+N, and delete a focused folder or file with Delete.
- **A copy of the library before each upgrade** — when a new version is about to change the structure of an existing library database, it first saves a copy of the database to `backups/auto` inside the library folder (the two newest copies are kept). It is skipped, with a warning in the log, when the disk would be left with less than 2 GB free. To go back, close the app and put the copy in place of `db.sqlite`.
- **Automatic snapshots of the library database** — while the app runs, it saves a compressed copy of the open library's database to `backups/auto` every 6 hours, and right before emptying the trash, merging tags or categories, restoring a backup or importing a library from the old version (at most once every 10 minutes; the operation waits only a few seconds while the database is read). The newest 3 copies are kept, plus one per day for a week and one per week for four weeks. Copy-check listings and AI search vectors are left out, which keeps a copy of a 200,000-item library around 60 MB; nothing is written when the disk would be left with less than 2 GB free, and a copy that fails the integrity check is reported in the log and does not replace older ones.
- **Automatic copies in the backups list** — the backups dialog also lists the automatic copies of the database (snapshots and copies made before upgrades), labelled with what they are (an automatic copy, or a copy made before an update or a risky operation) and that they hold only the database. They can be restored, exported and deleted like other backups; restoring one replaces only the database and keeps the library's pictures and thumbnails.
- **Readable backups list** — each backup in the backups dialog is titled by its age ("5 minutes ago", "yesterday", "3 weeks ago") with the exact date and time in a chip next to it, and says what it is: a full backup, an automatic copy, or a copy made before an app update, emptying the trash, a merge, restoring a backup or importing a library. Backups with old and new names now sort by when they were made, and "Latest" marks the newest backup you made.
- **Compact a library database** — deleted rows leave unused space inside the database file, so a library stayed large on disk after cleanups (one library kept 1.5 GB after its copy-check history shrank to a fraction of that). When a library opens and more than a quarter of its file (at least 128 MB) is unused, it is compacted before use. Settings → Storage shows "Compact · frees …" on a library with unused space, to do it at any time. Compacting rewrites the file in one transaction, so a crash or power cut leaves the old file; the rows do not change. It needs free disk space for the live data and is skipped when there is not enough.

### Changed

- **Signed and notarized macOS builds** — the macOS app is now signed with an Apple Developer ID and notarized by Apple, so it opens without the "unidentified developer" warning and no right-click → Open or Terminal steps are needed. Updates install inside the app; coming from 2.2.0 or earlier, install this version from the DMG once.
- Use a compact, muted empty-photo hint in the tag editor with drag-and-drop and paste shortcuts; clipboard images can be added directly from the edit dialog (Ctrl+V / ⌘V).
- **Hidden sidebar peeks out on hover** — collapsing the sidebar now hides it completely instead of leaving a narrow strip of icons; the button that brings it back sits at the start of the header (right after the macOS window buttons). Resting the pointer on that button, or for a moment at the left edge of the window, slides the sidebar out over the page, and it hides again shortly after the pointer leaves; clicking the button (or pressing B) pins it open. Right after hiding the sidebar it does not slide back out under a pointer still resting on the button: move away and come back. The window can be moved by dragging any empty part of the top band: the content header, the sidebar header and the inspector header. When the tabs do not fit next to the header actions they move to a row below them.
- **Gear badge for running tasks** — the notifications bell shows a small spinning gear badge while a background task runs (grey and still when paused) instead of a progress ring around the button.
- **Tag search field in the sidebar** — the tag search matches the sidebar search button in height and corners, with a muted placeholder and a soft accent ring on focus instead of an outline.
- **Inspector button in the header** — the collapsed inspector is brought back with a button at the right end of the header, next to the notifications bell, instead of a tab stuck to the window edge that covered the toolbar and the filter badge.
- **One button style in the header** — every button in the top app bar and the compact content header is now the same 34px rounded square as in the sidebar header (text actions too, instead of pills next to 48px circles), with even spacing and the same icon size. The inspector is shown and hidden with the same dock-right icon in the header and in the inspector itself, mirroring the sidebar's dock-left toggle, and its header buttons got the matching rounded-square shape.
- **Sidebar and inspector collapse instantly** — hiding or showing the sidebar or the inspector no longer animates, and the content area follows at once.
- **No separate "last page" button in pagination** — the last page is already one click away as a page number or the "/ N" jump, so the extra arrow next to "next page" is gone.
- **Quick filters match the page width** — on the tag page the quick filters panel lines up with the header content instead of stretching across the whole window.
- **Nicer copy-name button on the tag page** — the button next to the tag name is now a small frosted pill that brightens when the name is hovered and briefly turns into a green check mark after copying.
- **Galleries open faster** — the Galleries page and a performer's Galleries tab show the saved list right away and scan folders in the background (the list refreshes only if the scan found something). A scan no longer rewrites galleries whose images did not change, and a page of galleries reads only each gallery's first image for the cover instead of all of them.
- **Card titles sit closer to the preview** — on media and tag cards in the grid the title now starts right under the image instead of leaving a gap above it.
- **Marker form in the player** — the form for adding and editing markers matches the trim panel: a neutral frosted surface instead of one tinted with the marker colour, start and end as labelled tiles with the length between them, times shown as 0:01:05 instead of 0:1:5, and the add button in the app's accent colour. The marker track under the timeline has a calm solid background instead of a dashed frame.
- **Card menu button** — the three-dot menu button on cards has a frosted, blurred backdrop so it stays readable over any image.
- **Galleries grid looks like the media and tag grids** — gallery cards use the same card as media and tags (favorite glow, rating badge, heart to toggle the favorite on hover), the grid has the card size slider (remembered separately for galleries), loads more galleries while you scroll instead of the "Load more" button, and shows the same loading placeholders, empty states and "Scroll to top" button.
- **Gallery dialog** — the title, folder, performers and the image-tagging option sit together in one card (performers as chips with an inline "Add performer" field, the option as a switch next to "Tag images now"), and the images get a heading with their count.
- **The image viewer loops** — the next arrow on the last image goes back to the first one and the previous arrow on the first image goes to the last one (keys, buttons, swipes and the trackpad alike). The slideshow still follows its own loop setting.
- **Same page header everywhere** — the Galleries and All Tags pages now use the same pinnable header card as Media, Folders, Markers and Playlists: icon, title and count on the left, actions on the right. On Galleries the header holds sorting, Rescan and a Filter button that opens search, performer and favorites (with a count of active filters, like on Media); "New gallery" moved to the app bar. While galleries are scanned a progress bar runs along the header and the grid shows placeholder cards. The sort control is the same on every one of these pages too (same width, the direction shown inside the field, and an icon button with a menu on narrow windows — Folders, Markers and Galleries used to keep the full field there).
- **Tag page header** — the background is a soft, darker colour wash that fades into the page, the metadata panel is denser with a thin border and shadow so labels stay readable, the name and avatar are a bit smaller, and the photo carousel gets the same border and shadow as the panel.
- **Favorite cards stand out again** — favorites get a pink shadow in every library view, in addition to the pink dot: around cards (grid, masonry and wide views), around the thumbnail in the image-only view, around tag chips and favorite galleries (media cards in the home widgets stay without it); list rows get a pink stripe and tint.
- **Batch scene scraping dialog** — the dialog has an icon, each row shows the video's thumbnail with a status badge, and the review view compares your file's thumbnail with the poster of the selected candidate side by side.
- **Scraper settings are easier to scan** — the plugin settings are one readable column of separate sections: CamGirlFinder, API key, Video, "Automation" (exact fingerprint matches, file-name matches, new videos), "What gets filled in" (only empty fields, cover, performers, markers) and Actors. The long list of switches no longer sits inside the Video card.
- **Faster batch scene scraping** — fingerprints of 25 files at a time are looked up on ThePornDB in one request instead of one request per file; files without a fingerprint hit go straight to the file-name search.
- **Locked NAS connection fields explained** — when editing a saved NAS connection, a hint under the locked server, port, root folder and user fields says to create a new connection to change them.
- **Italian, Korean, Polish, Turkish and Traditional Chinese fully translated** — these five interface languages were only partially translated and showed English for the rest of the app (settings, scraper, duplicates, sources, faces and more); every string is now localized, and the locale test requires complete key sets for all 13 languages.
- **Tinted Home widgets** — a new switch in "Customize widgets" tints the widget cards (statistics, charts, calendar, quick actions, year in review, tag spotlight, moods, recommended colors) with the accent colour. When it is off, the statistics, charts, calendar and quick actions widgets use the same outlined cards as the rest.
- **Random markers widget** — the title and the tag chip on marker cards share one even inner gutter.
- **Home widgets settings** — each widget row has "move to top", "move up" and "move down" buttons next to the drag handle, so reordering a long list no longer needs dragging.
- **Tag image editor** — an empty image slot shows a small "No image yet" placeholder instead of a large empty frame, and the edit and delete actions sit as compact buttons on the image. The crop dialog for the main image, avatar and header uses the same image cropper as the rest of the app.
- **Locked filter rows** — a locked filter row shows a small lock badge in its corner instead of a large disabled lock button.
- **No clashing heavy tasks** — a heavy operation (adding media, importing from a source, moving files, generating previews or chapters, hash and codec passes, face detection, batch scraping, library reset and others) can no longer be started twice, nor next to one that uses the same resources: imports and moves block each other, video processing passes block each other, AI passes block each other, batch metadata scrapers block each other, and a library reset blocks everything. The start buttons are disabled with a note naming the running task, and a start from elsewhere shows which task to wait for. Work on a single file and passes that do not compete (for example previews and scraping) still run side by side. The server enforces the same rules across windows, browser tabs and devices on the LAN: a task running elsewhere disables the start buttons here ("… is running in another window or on another device"), and the server refuses a conflicting start with HTTP 409. A closed tab frees its tasks within three minutes.
- **Image viewer** — the bottom thumbnail strip now fits its content instead of spanning the whole window, so a few images no longer leave a wide empty bar.
- **Extended statistics on Home** — restyled to match the other widgets: the heading sits outside an outlined card, the figures are tiles with icons that always split evenly, and media types and the largest files are ranked lists with bars.
- **Updates** — the update notification is larger and easier to read: it has an icon and a heading, version chips (current → new), a clearly readable "What's new" block instead of dim grey text, grouped action buttons and a coloured top stripe for the state instead of a fully tinted toast. Toasts get a larger, softer shadow so they float above the app.

### Fixed

- **No accidental actions from the context menu** — a menu item runs only for a full left click that starts and ends on it, and not in the first moment after the menu opens, so the release of the right button that opened the menu or a stray double click can no longer trigger an item under the cursor.
- The card lifted by the context menu no longer flashes square bottom corners just before its details finish unfolding.
- **Faster app bar on startup** — the header (compact or classic) appears together with the window instead of after plugins, session and library data finish loading; its chunks, search and notifications load in parallel during startup instead of one after another, so the buttons no longer pop in piece by piece.
- The TPDB performer transfer dialog loads the full profile and all available posters instead of the search preview; automatic photo imports remain limited to eight.
- **Select mode ignores rating and favorite on cards** — in select mode a click anywhere on a card, including its stars and heart, only selects or deselects it instead of changing the rating or favorite.
- **Square corners under the context menu card** — the lifted card no longer shows its square bottom corners past the rounded details under it. While the card is lifted, the Windows title bar stays above the dimmed page, so the window buttons can still be seen and used.
- **Video grid scrolls smoothly again** — each video card asked the server for a slightly smaller copy of its thumbnail, so scrolling re-encoded every thumbnail and kept all CPU cores busy (about 10 ms of CPU per card). Thumbnails that are already close to the card size are now sent as they are, and the remaining on-the-fly resizes use a faster JPEG encoder.
- **ThePornDB performer pictures** — performers whose ThePornDB entry has no posters but a profile picture now get that picture as the main image (in the automatic lookup and in the scraper's image step) instead of none. In the scraper dialog the first picture is preselected as the main image when the tag has none yet, so transferring the data without picking a picture no longer leaves the tag without one. Photos added from the scraper dialog appear in the open tag editor right away instead of only after it is reopened.

- The card shown next to the context menu now has the same size whatever the grid card size is, and tall pictures no longer push its details off screen.
- **Context menu cards stay beside the menu** — cards opened from wide widgets and rows sit next to the menu, and the closing animation stays behind newly opened dialogs.
- Tag widgets now show the same soft initials placeholder as the tag grid when an image is missing or fails to load.

- **Merging categories no longer deletes pictures** — after a merge the old category's folder was deleted whole, together with pictures that had been set aside (the old Alt/Extra images in `.migrated`), pictures of tags merged into same-named ones and anything else in it. Those files are now kept in the surviving category's `.migrated` folder. If the app stops in the middle of moving the pictures of a merged category or of tags moved to another category, the move is finished the next time the library opens.
- **Importing another library is all or nothing** — the import now runs as one database transaction while the library is held for it: closing the progress window, an error or a crash leaves the active library exactly as it was instead of half-imported. Other requests to that library wait with a "library is busy" message until it finishes, and a snapshot of the database is taken first. Pictures and thumbnails are copied once the import is saved.
- **Frosted glass works in the desktop app again** — the blur behind the player buttons and panels, image viewer controls, marker form, inspector panel, tag page header and other translucent surfaces was dropped from the production build for Chromium, so in the desktop app (and in Chrome) they showed as bare see-through panels. It only worked in Safari.
- **A damaged backup from the old version no longer wipes the library's pictures** — restoring an old (pre-SQLite) backup that could not be unpacked, or that lacked one of its data files, went on and deleted the current tag pictures and thumbnails first. It now checks the whole archive before changing anything and stops with an error otherwise.
- **Converting a video with "delete original" is crash-safe** — the converted file is flushed to disk and the card points at it before the original is deleted, so a crash or power cut in between leaves an extra file instead of a card whose file is gone.
- **Settings survive a crash or power cut** — the list of libraries (`config.json`), the Pro and trial state, cloud sign-ins and saved NAS passwords are now written to a temporary file, flushed to disk and only then put in place, so a sudden power-off leaves either the old or the new file, never an empty or half-written one. The `config.json.bak` backup is no longer overwritten by a damaged config, and a NAS key file cut short by a crash before any password was saved is created again.
- **Restoring a backup could delete current pictures** — restoring an archive that had no pictures folder removed the library's current pictures together with the old database. Now only what the backup contains is replaced.
- **A restore interrupted by a crash or power cut left an empty library** — the previous database waited in a hidden folder and the next start created a new, empty one. The app now puts the previous files back before opening the library.
- **Library database bloated by copy checks** — every automatic copy check (run after imports, reconnects and folder updates) kept a row for each file it listed, forever, so a library could grow by hundreds of megabytes to gigabytes. A finished check now keeps only the files that still need a decision (unclear matches, failures, linked copies) and counts for the rest, and only the 20 checks the list shows are kept. Existing history is cleaned up once in the background after updating; the database file stops growing and the freed space is reused. A selected folder is also rescanned in full at most once every 10 minutes: during an import session it used to be rescanned every few seconds.
- **Buffering overlay no longer stays over a playing video** — the "Buffering" box in the middle of the player now disappears as soon as playback actually moves on, even when the stream (NAS, cloud, live transcode or the native player) resumes without reporting it.
- **The desktop app showed the previous version right after an update** — a leftover web-app (PWA) cache in the desktop app's profile served the old interface on the first launch after updating, and the new one only on the next launch. The desktop app now clears that cache at startup; library data and settings are not touched.
- **No carousel for a tag with a single picture** — the tag page no longer shows the main image and the photo it was made from as two slides with arrows; a tag whose only photo is its main image shows just that image.
- **Clicks next to the marker form and the trim bar reach the video** — while the marker form or the trim bar is open, clicking the empty space to its left or right pauses and resumes the video again instead of doing nothing.
- **Uneven vertical spacing in the minimal grid** — the file name band under a card could grow taller than the row reserves for it, so the space below a card came out smaller than the space between cards side by side. The band now has exactly the reserved height and the gaps match.
- **"Go to page" box was hard to find** — the current page number in the pagination bar is an input you can type a page number into, but it looked like a plain number. It now has a visible field outline and a pencil mark, clicking anywhere on it focuses it, and while typing a button next to it jumps to the page (Enter still works).
- **Image viewer arrows did nothing** — the previous/next arrow buttons next to the image could ignore clicks because the viewer captured the mouse for dragging and swiping before the click finished. Pressing a button no longer starts that capture.
- **Image drop in dialogs on Windows** — dragging a file over the app no longer shows the page-level "drop media" overlay while a dialog is open, so the thumbnail editor now has its own drop area (FilePond was removed): drop an image anywhere on the dialog or paste it with Ctrl+V.
- **Marker pictures from the separate player window** — a marker image saved or refreshed in the standalone player now also refreshes the marker cards in the main window.
- **Saving a marker no longer moves the playhead, and its tag always lands on the media** — the player puts the position back if anything seeks while a marker is saved, and the server links a tag marker's tag to the media itself (also for the separate player window).
- **MPV player shows the opening file** — when the next file opens in the native player, its thumbnail is shown until the first frame appears, instead of the last frame of the previous video.
- **Tag page: country** — the tag country is now shown among the other metadata on the tag page (with flags) when the tag category has the country field enabled.
- **No tags in the tag marker picker in the desktop app** — the separate player window never loaded tag categories and tags, so the "Tag" marker select was empty (it worked in the browser).
- **Duplicate search over thousands of cards could stall with a network error while NAS/WebDAV and cloud files were being probed in the background** — background metadata and preview workers now hold off while a duplicate search is running, the same way they already do for video playback.

## [2.2.0] - 2026-11-29

### Added

- **Tabs** — tabs opened from a tag show the tag's avatar (or its main image when there is no avatar) instead of the shared category icon; tags without any image show their initials in the same soft style as the tag card, and tabs whose icon was changed by the user keep that icon, drawn on a contrasting round background. Tabs are narrower and more compact, fill the full height of the row, keep a fixed width on hover and have no outline except the active tab, which gets a primary-colour border and a lighter fill. Long names are cut with an ellipsis.
- **What's new highlights** — the post-update dialog now shows up to three "try it" cards (quick filters, the Pro trial) with a button that opens the feature, above the full changelog. The same cards stay on Home until opened or closed.
- **Quick filters** at the top of the filters panel for media and tags — search (everywhere or by name only), minimum rating, favorites, added within 7 / 30 days or a year, and for media also unwatched and a duration range slider. They combine with the other filters and stay out of presets and saved views; a chip shows them while the panel is closed. They are unavailable while two or more filters are joined with OR.
- **Pro features with a 30-day trial** — cloud and network (NAS) sources, Jellyfin/Plex/Emby import, AI search and assistant, face recognition, automatic duplicate merging and multiple libraries. Existing installs keep every feature; new installs get a 30-day trial, with a reminder chip in the last 7 days and a one-time notice when it ends. Pro access state is kept in `pro-access.json` next to `config.json`, so a lost or rebuilt config cannot restart the trial, and setting the system clock back does not extend it.
- The Markers page has an item size slider in its toolbar, the same one used for media and tags; marker cards now fill the row like the other grids.
- Duplicate review explains once per session when automatic merging is on but locked.
- The item counter in the page header counts up smoothly to the new number, and the badge stays in place while a list reloads instead of blinking out.

### Changed

- **Scraper dialogs** — compact TMDB search forms with Apply in the header; Enter in TPDB scene and performer search inputs starts a search.
- **The image viewer loops** — the next arrow on the last image goes back to the first one and the previous arrow on the first image goes to the last one (keys, buttons, swipes and the trackpad alike). The slideshow still follows its own loop setting.
- **Scraper image galleries use the built-in image viewer** — the ThePornDB / scraper image galleries now open in MediaChips' own viewer (zoom, rotate, filmstrip) instead of the third-party one, which has been removed from the app.
- **Inspector save button** — the disabled "Save" button is now neutral grey instead of a pale green, and uses the primary colour when there are changes to save. Category icons on media cards show the category name on hover.
- **Folders** — the item size is now a smooth slider like in media and tags (instead of XS–XXL buttons), and the grid always fills the full row width. The unused gap-size entries were removed from the app menu. Not-yet-added files in card view show a centered play button in place of the thumbnail, and the "Can be added" label is gone. While a folder is loading, the address bar already shows the requested path (and is locked) instead of an empty row. The header was reorganized: the path row always sits right under the title, and the All / In library / New switch moved into the filters block, which now has a top border.
- The sort and group-by menus now list their sections in the same order: preset meta, pinned meta, file, tag, video, image, audio, other.
- The free library limit is now 300 items (was 100).
- Importing from a NAS or cloud account requires Pro once the trial is over; accounts already connected stay listed.
- Duplicate merge errors that share a cause are folded into one line with a count.

### Fixed

- With the native player (mpv), a playback error no longer tells you to enable transcoding or that the browser cannot play the format; it names the file problem and shows mpv's reason. The transcoding setting notes that it is not used while mpv runs.
- **Tabs** — clicking or starting to drag a tab no longer scrolls the tab row to the right when there are more tabs than fit. "Close tabs to the right" now keeps the tab you right-clicked active when the active tab was among the closed ones, instead of falling back to the first tab, and the first tab is no longer highlighted as active when the current page is not one of the tabs.
- **Remote playback drops** — a network error while streaming a remote or NAS video now reopens the stream from the current position up to twice before showing an error, and the NAS stream gets 60 s (instead of 30 s) to deliver its first byte on slow links.
- **NAS playback while background work runs** — preview extraction, fingerprinting and copy search now pause while a NAS video is streaming (and a few seconds after), so a freshly added NAS library no longer starves the player.
- SFTP playback over long-distance connections is much faster: the NAS file is now read with many requests in flight instead of one at a time, so speed no longer collapses to a few hundred KB/s when the round trip is slow. Opening folders in the NAS file browser also reuses the SFTP connection instead of logging in again for every folder.
- Rating and favorite controls on video cards no longer disappear when the hover preview starts, so they can be reached and changed.
- Merging duplicates on a NAS no longer fails to find a copy whose path carries a revision suffix.
- NAS imports reuse one SFTP session instead of logging in again for every sample.
- If media statistics are unavailable at startup, the Pro access setup is retried instead of leaving every feature open.

### Security

- Dependencies updated to clear `npm audit` findings.

## [2.1.0] - 2026-11-22

### Added

- **Simple interface mode** — a reduced interface for new users.
- **Filter panel rework** — grouped add-filter picker with presets, simpler filter modes, unified applied-filter chips with a count of hidden tags, and collapsed sections that are remembered.
- **Duplicates** — a stop button for the duplicate search, progress for the search and the merge, faster merging, and checking the duplicates of all selected cards at once. Duplicate actions moved out of the app bar menu.
- **Background processes** — server processes show up in notifications and tasks; selected media is deleted in batches with progress and a stop button.
- **Network connections** are shown on the folders page, and copy availability is checked with a single request per grid view.
- **Copies as a source** — verified file copies are accepted as a source for cards and playback, with timeline hover previews and loading stripes for tracks played through a copy. The resume position of remote files is restored, and stall stripes appear only on real stalls.
- **Thumbnail editor** — crop area tools.
- **Tags** — "color from main image" in the tag context menu; the first-letter filter matches the real alphabet.
- **Themes** — a recommended default palette, used as the default theme.
- **Settings** — slider controls restyled, field pinning with a card preview, and experimental virtualized image grids (off by default).
- **Faster Google Drive import** — files are imported five at a time; thumbnails load from further off-screen and are served with stale-while-revalidate.
- **Diagnostic logs** — the server and the desktop shell now keep a rolling log in the data folder (`logs/server.log`, `logs/main.log`, about 2 MB each plus two older copies). Settings → About shows the latest lines and lets you copy or download them. Access tokens, passwords and your home folder name are masked before anything is written. Crashes of the GPU or renderer process and the display session (X11/Wayland) are recorded too, so a bug report can include real data.
- **Linux: `MEDIA_CHIPS_DISABLE_GPU=1`** now works on Linux as well as Windows, as an opt-in workaround for GPU driver problems. Nothing changes unless it is set.

### Changed

- Grid cards use adaptive gaps and fluid widths; the bottom navigation floats within the content area; the global search, All tags page, bulk edit dialog, meta assignment panel, notification cards and toasts are restyled.
- Legacy country names in the database and country lists are renamed.

### Fixed

- Hover video falls back to frame grids when it is unavailable.
- Missing `network_connections` and active-process translations were added.

## [2.0.0] - 2026-11-18

### Added

- **Remote sources** — browse and import Google Drive, SFTP, FTP and WebDAV files through shared source controls; keep library metadata editable while originals are offline.
- **Cloud accounts** — connect additional Google Drive, OneDrive and Dropbox accounts using your own OAuth app credentials; queue bounded background processing jobs. OneDrive and Dropbox are **beta**: covered by tests, live acceptance on real accounts is not finished.
- **File copies** — discover and verify alternate originals, retain multiple copies on one card, and restore missing file links.
- **Original management** — preview conflicts and run recoverable transfers across local, NAS and Google Drive storage.
- **Metadata history** — review changes, restore individual fields or operations, and preview conflicts before importing metadata from another library.
- **Cloud sign-in on NAS and Docker** — Google Drive, Dropbox and OneDrive sign-ins now run on the server; the browser or desktop app only opens the consent page and waits for the result. When the server is on another machine (NAS, Docker, LAN, reverse proxy), paste the final redirect link back into MediaChips and it finishes the sign-in itself.
- **Shared Google client** — extra Google Drive accounts added without their own Client ID reuse the main Google Drive OAuth client.
- **Duplicate levels** — copies are recognized at three fixed levels instead of adjustable weights: *exact copy* (same size and fingerprint, can be merged automatically), *awaiting check* (large files of exactly the same size whose fingerprint is still being computed in the background; never merged until confirmed) and *other version* (matching preview frames with loose, balanced or strict comparison; manual review only). Name, path and size alone never merge a pair. Before a copy is deleted it is verified in full with SHA-256, and files that differ are kept.
- **Duplicate check on add** — every newly added file (folders, Google Drive, cloud, NAS) is compared with the library in the background. Exact copies are merged automatically, other matches are reported in a notification you can click to review. The task shows what is left, found and merged, and can be paused or skipped.
- **Single-file duplicate review** — open the duplicates of one card, choose the primary file and merge the group; "Find duplicates" is also available by the maintenance settings.
- **Unavailable copies on merge** — new setting that lets unreadable files (unplugged disk, offline source) be kept as backup copies without a fingerprint; they are re-checked when the file returns.
- **Per-library backups** — create, browse and manage backup archives for any registered library, not only the active one.
- **Media server libraries** — Jellyfin, Plex and Emby libraries use the same import controls as local folders and cloud sources.
- **Copy discovery** — edit the source paths used to look for copies, see a summary of each discovery job, clear completed history, and fingerprint same-size local files as well as remote ones.
- **Neutral theme** — a neutral appearance option in the theme colors.
- **Player subtitles** — `.srt` and `.vtt` files next to local videos are found automatically, with a subtitle picker, delay and size settings.
- **Player A-B loop** — loop a range of the video, shown as a range marker on the timeline.
- **Player equalizer** — audio equalizer with Flat, Bass, Treble, Vocal, Rock, Pop and Classical presets.
- **Player picture controls** — aspect ratio (auto, preset ratios, stretch, crop to fill), rotate and flip, zoom with panning, zoom to a dragged area, grayscale, sepia and invert presets, and brightness, contrast, saturation, hue, gamma, sharpness and blur sliders.
- **Player hotkeys and gestures** — new hotkeys for aspect ratio, rotation, flips, zoom and the A-B loop; a zoomed picture is panned with one finger instead of switching to another video.
- **Muted card tag colors** — new setting, on by default, that softens tag colors on cards.
- **More languages** — Korean, Polish, Turkish, Italian and Traditional Chinese cover the core interface (about 1,500 strings; the rest falls back to English), and the existing translations now include every string from English.
- **Backfill prerequisites** — backfill tasks that need something first (for example video grids) show a button to run it.

### Changed

- **Import refresh** — update visible media after local and remote imports while preserving scroll position; refresh tagged web videos by ID.
- **Media probing** — reuse recent ffprobe results for unchanged files across import, metadata, thumbnails, and grids.
- **Large libraries** — improve virtual scrolling, list queries, sidebar counts and prioritization of visible preview work.
- **Remote playback** — refresh stream sessions, preserve the playhead, and show actionable source errors and download speed while buffering.
- **Settings** — sections and plugin destinations regrouped. Maintenance now has Overview, Files and paths, Duplicates, Tools and Faces tabs; clearing generated images and resetting the library moved there from Data and backups. Old links keep working, and settings search results and keyboard navigation are improved.
- **Editing dialogs** — media and tag editing is split into sections with a shared header, section navigation, field search with match highlighting, an All/Filled/Empty filter and a two-column property list. The inspector panel uses the same property list in view and edit modes, and the media editing sidebar can be collapsed.
- **Filters** — alphabet, color and saved-view chips moved into the filters panel under Presets; while the panel is closed, only active quick filters show, as removable chips.
- **Sidebar** — Library is pinned at the top, Library and Tags sections collapse, tag search and category headers stay in view while scrolling, and Settings, Inbox and Trash share a compact footer. Tags follow the sort order saved for their category page.
- **Global search** — faster, with paginated media results.
- **Player controls** — a playback settings menu, a reworked transport bar and marks panel, a timeline with loading stripes, muted mark dots and range bars above the track, previews that stay inside the player, a mark form with type tabs, and a mark-saved notification that shows the type, icon, color, title and video name. Previous and next buttons are hidden when there is no neighbour.
- **Cards** — rating, duration, resolution and favorite overlays use lighter glass chips that scale with the card size; the resolution label is a muted dot until the card is hovered; custom value chips use the same tonal look as tags.
- **Thumbnails** — media without a preview get a placeholder tile, and the inspector thumbnail is 16:9.
- **Pagination and sources** — the last page is clickable, and Originals and Refresh catalog moved into the connection action row.
- **Dialogs and cards** — dialog headers get a tinted icon tile, tones, a scroll shadow and a clearer button hierarchy. Hover cards, scraper dialogs and segmented controls are refreshed, the app bar is simpler in selection mode, and the home top tags widget uses the category image aspect ratio.
- **File serving and LAN access** — the server applies a file serve policy and updated authentication and LAN access handling to the files it delivers.

- **Password lock** — the password is stored as a salted scrypt hash and is never sent to the app; the settings field is now "New password". Existing passwords keep working and are converted at the first sign-in.
- **Forgotten password** — create an empty `RESET_PASSWORD` (or `RESET_PASSWORD.txt`) file in the data folder (next to `app_storage`; the lock screen shows the exact path). MediaChips removes the password of the active library, turns the lock off and deletes the file. Other libraries keep their passwords.
- **Starter fields** — new libraries create the performer field with portrait (5:8) cards; existing libraries are unchanged.

### Fixed

- **NAS thumbnails** — return cached covers immediately and generate missing covers in the background without holding image requests open.
- **Bulk import updates** — return all inserted media IDs even when the detailed import result is capped.
- **Library safety** — preserve legacy libraries and backups, migrate storage safely, and block concurrent writes during restoration.
- **E2E isolation** — run against a new temporary profile, refuse to reuse a running application server, and align source tests with the shared controls and safe error messages.
- **Packaged configuration** — exclude build-machine configuration and backups from static assets; initialize the interface from the running API, including custom Electron backend ports.
- **NAS video posters** — regenerated through authenticated range reads; missing posters are also created when playback starts.
- **Paged grid scrolling** — removed layout jumps and thumbnail flicker while scrolling non-virtual grids.
- **Player playlist** — the playlist is built from the visible grid when the navigation list is stale.
- **Remote mark frames** — frames saved for marks on remote videos are taken at the marker time.
- **Pinned values** — the tonal highlight no longer escapes the row card.
- **Saved views** — saved-view chips no longer clear every active filter when they unmount.
- **Download actions** — labels are translated in all supported languages.
- **Layout glitches** — long text buttons truncate with an ellipsis instead of overflowing, the category link on tag pages no longer stacks its icons vertically, and draggable dialogs stay inside the window.

### Known limitations

- **Web videos from dynamic pages** — embedded players and HLS streams rely on the installed yt-dlp and have not been verified live on every OS; treat this as conditional and report issues on GitHub.
- **OneDrive and Dropbox** — beta, see Cloud accounts above.
- **Cloud sign-in on Docker/NAS** — signing in by pasting the return link is covered by automated tests but has not been verified against a real provider; report issues on GitHub.

### Upgrade notes

- **Back up first** — close MediaChips and copy the whole library folder before updating, and keep the 1.12 installer. 2.0 adds 13 database migrations.
- **No way back** — a library opened in 2.0 cannot be opened by 1.12 or older. To go back, restore the copy made before updating; changes made in 2.0 will not carry over.
- **Password** — after the first sign-in on 2.0 the stored password is a hash, so 1.x cannot verify it. To go back to 1.x, turn off `passwordProtection` in the library's `settings` table, or restore the copy made before updating.
- **Connections** — NAS credentials and cloud tokens are stored on each computer outside the library and are not in backups. After moving a library, re-enter the credentials or sign in again on the existing connection instead of creating a new one, so cards keep their links.
- **Google Drive** — the original Google Drive connection (full access) and additional Google accounts (read-only) remain separate connections with their own permissions.

## [1.12.0] - 2026-09-02

### Added

- **Choose library folder** — empty libraries land on media with a primary “choose folder” CTA; import fills the library and registers the folder as watched (including unhiding media types that received files)
- **Import from another library** — merge another registered database into the active one (match-or-create media, remap tags/links/playlists) with a confirm warning and NDJSON progress
- **Watched folders → @parcel/watcher** — replace broken chokidar globs with a parcel native watcher, plus a risk gate before adding large folders
- **Empty states → next step** — empty media/playlists/inbox/home widgets offer one primary CTA instead of dead-end copy
- **Player touch gestures (LAN / PWA)** — swipe left/right for next/previous; double-tap left/right halves to seek ±10s
- **Multiline text metadata** — string meta fields auto-grow like bookmark notes in edit, bulk edit, and previews
- **Loading skeletons** — view-aware shimmer skeletons for folder browse and media library grids
- **Quiet post-import backfill** — after fast import, quietly probe missing image/video metadata and create missing thumbs (including home widgets)

### Changed

- **Onboarding** — single welcome dialog; after continue, empty libraries go straight to choosing a library folder
- **Folders / playlists / markers decks** — path-row folder actions, optional filter panels, mix-from-phrase in a dialog, create-smart-playlist action
- **Sidebar** — pin Settings / Inbox / Trash below the scrollable tags list; drop the System section header
- **Settings grouping** — clearer section labels (theme, cards, viewers, catalog, watching, paths)
- **Header gradient** — enabled by default instead of a solid color
- **Starter Gender tags** — only Male and Female
- **README** — lead with chips, tags, filters, and previews; scale as secondary proof

### Fixed

- **Large watched folders** — O(n) sync/diff and capped WS payloads so Downloads-sized trees no longer freeze Settings or the UI
- **Import process totals** — keep the full added count when the dialog list is capped; refresh sidebar counts after import
- **Timeline / video grids** — stop concurrent thumb+grid probes from cancelling each other and re-triggering createGrid; skip grids that already exist on disk
- **Atomic generated images** — temp-file + retry replace for thumbs, grids, marks, faces, and folder covers on all platforms
- **Inbox lost files** — stop watcher DB refresh from wiping filesystem paths (false “lost” entries)
- **Metadata pinning** — allow any metadata field to be pinned to media types; block only group tag categories
- **Tag category parent** — ignore accidental `parentMetaId: null` on non-category meta Apply payloads
- **Scroll-to-top** — show only when the list exceeds one viewport
- **Feedback** — send structured OS version via `systemVersion`
- **Country picker** — UK nations and missing ISO/extra entries
- **Watch-folder risk meter** — lighter background for contrast
- **Playlist tooltips** — hide when button labels are already visible

## [1.11.1] - 2026-08-30

### Added

- **Fast bulk media import** — import large libraries with a dedicated high-throughput path and progress in the tasks UI
- **Library size paywall** — freemium uses a 100-item library cap (replacing the older index-based limit) with clearer upgrade prompts

### Changed

- **Global search** — default text search uses name/tag FTS only; bookmark notes and text-file content scans are opt-in (`deep`) so large libraries no longer stall on the first keystroke
- **Database sizes in settings** — measure folder size via system `du` on macOS/Linux (much faster on huge generated-media trees) and load each database independently so smaller ones appear before the largest finishes
- **README** — repositioned around massive local libraries with a refreshed hero screenshot
- **Sidebar section actions** — shared edit tooltips for clearer section controls
- **UI copy tone** — clearer, less formal strings across locales

### Fixed

- **Scraped posters on Windows** — normalize path-browserify roots and write thumbs atomically with EPERM retries so TPDB/TMDB poster overwrites succeed while cards are open
- **License deactivate mismatch** — local “registered” status could disagree with the license server when fingerprints were stale; sync from the server on check/startup, and clear local registration if deactivate reports the device is already inactive
- **Inspector media refresh** — skip metadata/filesize re-probe when the source file is missing, so opening the side panel no longer spams ffprobe errors; show a file-missing icon instead of thumbnail replace actions
- **Linux black card thumbs** — reject empty/corrupt on-disk JPEG stubs (failed FFmpeg 6 writes) and regenerate on demand instead of serving them forever
- **Infinite-scroll thumb storms** — allow two concurrent ffmpeg thumb/preview jobs so appending a page is less likely to stall behind a single worker
- **Global search substrings** — match media names with LIKE substrings when FTS alone is too strict
- **Image card thumbs** — refresh image cards after on-grid thumb generation
- **Multi-select rating** — stop rating from leaking across selected cards

## [1.11.0] - 2026-08-29

### Added

- **Folders browser** — browse library and pending disk files together with back/forward history, filesystem operations, folder selection, and path synchronization after moves or renames
- **Tag hierarchy and organization** — nested tag categories, tag reparenting, globally unique active tag names, safe Trash restore, color swatch filtering, and improved tag suggestions/path matching including CJK
- **Library Reset** — clear media or tags from Database settings with progress and confirmation flows
- **Session Focus tag tray** — work with multiple focused tags and apply them to the current selection
- **Video editing** — trim videos in-player with copy/encode fallback and run cancellable video conversion jobs
- **Home Similar improvements** — frame-based match previews, reason badges, score filtering, and more varied source items
- **Navigation and menus** — mixed-grid keyboard navigation, unified selection controls, synced app menus, and Home widget context menus

### Changed

- **UI copy tone** — clearer, less formal strings across all locales (EN/RU/DE/ES/FR/PT/JA/CN): shorter prompts, toasts without “successfully”, and simpler confirmations
- **Browser and inspector UI** — unified bottom dock, refreshed folder controls, grid layouts, settings, dialogs, and media previews
- **Database and server startup** — database discovery, migration/schema repair, watched-folder stability, and LAN startup behavior were hardened
- **Media processing** — improved thumbnail validation, video previews, FFmpeg conversion, and filesystem safety checks

### Fixed

- **LAN / browser boot spinner** — `/api/config` is available as soon as the server listens and no longer requires a login session
- **Filesystem safety and consistency** — protect operations from symlink escapes, avoid overwrite conflicts, and keep watched-folder records stable when IDs are missing
- **Tag and filter behavior** — improve OR filtering, tag restoration, autocomplete, path matching, and category handling
- **Player and preview behavior** — restore timeline hover previews, keep edits synchronized, and prevent thumbnail flashing

## [1.10.0] - 2026-08-17

### Added

- **Markers Timeline Studio** — edit marks directly on the player timeline: drag to move, edge handles to resize, and draw a new range mark on empty track; a live draft clip mirrors the add/edit dialog while other marks dim
- **Compact List view** — dense single-column row list (thumbnail, name, one-line meta summary, rating/favorite, menu) alongside Card/Timeline/Masonry/Minimal; works for any media type and on the tag grid
- **Drag-to-copy tags** — drag a tag onto another media card to copy it (Shift moves); first-run feature hints
- **Library folder browse** — browse folders in a grid with a cinematic big-preview HUD (equal insets, click-to-seek timeline, Escape to close) and folder hotkeys
- **Library sidebar edit mode** — reorder and show/hide Home, media types, Folders, Playlists, and Markers via a pencil control
- **Theme & gradient editor** — derive theme colors; redesigned gradient editor with full-width preview, color swatch rows, and unified apply/cancel; refined theme color dialog

### Changed

- **Control deck** — updated appearance and pinned-meta icons; added Review mode to the app-bar menu
- **Grid view** — hide the image resolution overlay in card and masonry views; square 1:1 previews for non-video list items
- **Player sidebars** — pin mark/playlist filters over scrolling lists; glass mark form; compact autocompletes and chips
- **Markers Studio** — consolidate mark editing into the player inspector; merge favorite into the bookmark icon row; attach jump/sync controls to time fields
- **Dependencies** — update Pinia to v4 and override `sharp`/`esbuild` to clear high-severity npm audit advisories

### Fixed

- **Inspector tag chips** — show names instead of IDs after values hydrate; tighten country chip spacing
- **1.9.0 catalog bugs** — tabs, inspector, tag entry, path parse, thumbs, and hover keep their own state; player playlists load the full gallery instead of the current page
- **LowDB migration / restore** — 0.11.x allowed the same tag name in different categories; 1.5+ requires globally unique names. Restore now renames collisions instead of failing with `tags_name_normalized_unique` (which left videos imported and tags missing). Failed restores also show an error instead of appearing to do nothing.

## [1.9.0] - 2026-08-14

### Added

- **Review mode** — fullscreen keyboard cataloging: digits for rating, F for favorite, Q–O for pinned tags, arrows/HJKL to move; grid trailers, faces, and image originals; Inbox handoff (D = done & next)
- **New media Inbox** — Home widget and sidebar for recently added files that still lack tags/rating, plus lost files from watched folders
- **Inspector inline editing** — edit rating, favorite, tags, and pinned metadata in the browser inspector; view/edit toggle (header or Appearance); auto-save when switching items; full editor remains for thumbs and scrapers
- **Trash** — soft-delete with 30-day restore for media, tags, markers, playlists, and saved views; optional nav entry; permanent-delete in confirm dialogs
- **Saved views** — saved filters now also store sort, group-by, and card size
- **Session focus** — pin a tag/performer as a workspace: browse with or without it, apply to the selection
- **Home Similar** — CLIP-neighbor widget with hybrid ranking, series diversity, score floors, Continue exclusions, and a context-menu entry
- **Home calendar** — Media Created calendar widget and empty-state discovery CTAs
- **Tag spotlight** — one random tag on Home with tips for missing profile/media
- **Command palette** — ⌘/Ctrl+K command mode in global search (Inbox, Review, Trash, navigation, settings)
- **Library setup wizard** — Prepare library with phased steps and per-step ETA
- **Idle auto-lock** — optional lock after idle minutes when password protection is on
- **Media Created dates** — extract from EXIF/container/filesystem, then sort, filter, group, and backfill
- **Watched folders** — folder icons, exclude paths, Inbox-first nav, and manual rescan
- **Sticky control deck** — pin the sort/filter toolbar while scrolling
- **Filter OR join** — AND/OR between filter rows (saved with views)
- **Player → library** — jump to the current item in the library; persist volume/mute
- **Folder sidecars** — prefer `folder.jpg` / `cover.jpg` next to media for thumbs
- **Tag assignment counts** — inspector shows how many media vs nested tags use a tag
- **Bookmark text on cards** — show bookmark notes in the card description

### Changed

- **Database settings** — Essential / Search & AI / Experts around the prepare-library wizard; backups, cleanup, and progress polish
- **Settings** — grouped switches into panels; image viewer in its own card; clearer empty states
- **Dialogs** — shared xl cards, headers, and outlined fields; bulk path-edit preview table
- **Home widgets** — Vuetify skeletons while loading
- **Adult scraper** — clearer result cards
- **Filters / inspector** — denser chrome; clearer Find similar menu
- **Tray icon** — outer outline with filled inner U
- **Dependencies** — pin `tar` and `protobufjs` to clear critical CVEs

### Fixed

- **macOS Dock** — restore the main window when it is hidden or closed; Check for Updates works with the window closed
- **File-move WebSockets** — reconnect after a cold start
- **Windows Portable** — taskbar icon
- **OR filters** — tag-join queries use WHERE so mixed AND/OR filters return the right rows
- **Documentation tree** — expand/collapse plus a tooltip
- **Player control tips** — wording and layout
- **i18n** — French strings that broke the Vite dependency scan and saved-views copy

### Upgrade notes

- **Delete** now moves items to Trash for 30 days instead of removing them immediately; choose permanently delete in the confirm dialog to skip Trash
- Existing libraries migrate on first launch (Media Created dates, saved-view join, Trash)

## [1.8.1] - 2026-08-11

### Fixed

- **Windows Electron shell** — window minimize/maximize/close and Help → DevTools work again; the preload script no longer fails inside `app.asar` looking for `shared/electron/ipc`
- **System menu shortcuts** — accelerator labels are spaced and right-aligned in the Windows title-bar menus
- **Windows CI / postinstall** — bundle Electron preload via the esbuild JS API so `npm ci` no longer fails spawning the esbuild binary on Windows runners

## [1.8.0] - 2026-08-11

### Added

- **New database starter meta** — optional Tags category (parser-enabled, pinned to Videos/Images) when adding a database; on by default
- **Home chart stats widget** — line chart of media/tag activity (added, viewed, edited) with 7D/30D/90D/1Y/All ranges (enabled by default)

### Fixed

- **Library grid after API hiccups** — a failed list refresh no longer wipes an already-loaded page back to “Nothing here yet / add files”; file-existence check errors no longer mark cards as missing
- **Face recognition on Windows** — temp `mediachips-faces-*` cleanup no longer fails the scan with `EPERM: operation not permitted, unlink` (read-only / locked files after frame extract)
- **Release build** — fix `vue-tsc` errors in mixed-tag autocomplete menu props so the frontend CI/release build can ship

### Changed

- **Settings sidebar** — clearer section titles (e.g. Library & tags, Database & backups) with stronger nav label weight

### Removed

- **Video frame auto-tag / object recognition tagging** — removed Enhance “Auto-tag from what’s on screen”, Recognize objects, and related APIs; CLIP visual-search indexing and chapter labeling remain

## [1.7.1] - 2026-08-11

### Fixed

- **Release build** — restore missing `percent` on generation stream events so `vue-tsc` / frontend CI can ship again

## [1.7.0] - 2026-08-11

### Added

- **Player neighbor previews** — hover cards for previous/next playlist items; up-next card above the timeline in the last 5 seconds (timeline scrub preview disabled in that window)
- **AI model download progress** — streamed progress, consent prompts, and clearer status while downloading local models
- **Duplicate database** — copy a library database with an optional generated-cache copy
- **Duplicate tags / categories** — duplicate actions for tag categories and tags
- **System menus** — expanded tray / Dock / Jump List menus with locale sync and a Mac tray option

### Changed

- **Locales** — sync translations and replace remaining hardcoded English UI strings
- **Adult scene scraper** — stronger tag mapping and meta ensure/apply flow
- **Import / face / CLIP tooling** — download and tagging UX polish around model installs and face detect streams

### Fixed

- **Plugin settings** — persistence no longer drops values; edit-dialog thumbs stay fresh after updates
- **Tag autocomplete** — mid-string, synonym, and character-gap matching for tag categories
- **Tag hover cards** — no longer stale after editing a tag
- **Hover / big preview sound** — respects the play-sound setting again

## [1.6.1] - 2026-08-10

### Fixed

- **App exit** — App → Exit and force-quit paths reliably close the window and process (no hang when tray/minimize-to-tray interferes)
- **Open file folder** — reveal/open in the OS file manager no longer fails with “Command failed” under the Electron Node API child (especially Windows Explorer exit code 1)
- **Drag-and-drop add** — capture real file paths in preload so drops are not rejected as unmatched extensions
- **Library infinite scroll** — a failed page append no longer wipes the loaded list back to “add files”
- **View zoom** — use CSS zoom instead of Chromium zoom factor so nested settings scroll still works when zoomed

### Changed

- **Home widgets** — soft outlined cards for media, tags, and markers with clearer marker borders

## [1.6.0] - 2026-08-10

### Added

- **CLIP semantic search** — describe a scene to find media; query auto-translate for UI languages; play hits at the matching grid tile
- **Find scene** — visual search from a described moment; open hits near the matching timeline tile
- **Similar media wall** — explore CLIP neighbors with health tips and an explore loop
- **Post-add smart wizard** — path tags, grids, faces, CLIP index, chapters, neighbor-tag suggestions, organize, and TPDB scrape steps
- **Library health score** — safe fix queue and snoozeable alerts
- **Clip Studio** — select, export, and reveal clips; reels and multi-select for markers and playlists
- **NL → playlist mix** — build a mix from filters / CLIP from the filter bar and global search
- **Blind Person auto-tags** — optional Person N tags for unlabeled face clusters (off by default)
- **Auto chapters** — scene + silence detection with readable titles (heuristics / Local AI / CLIP-aware)
- **Any-tag player marks** — favorite, bookmark/chapter, or any library tag; no separate Marks in player flag
- **Stash / Jellyfin bidirectional sync** — pull metadata and push ratings/tags for already matched media
- **Media merge** — keep one item and remap linked metadata; duplicates review in Database settings
- **More like this** — visual-hash neighbors on the media list
- **Text / audio** — in-app text preview and search; audio covers from ID3
- **Zip galleries** — import images from zip archives; path tags from folder/zip paths
- **Chip recipes** — installable meta/chip presets for common library setups
- **Local AI assist** — filter goals and explicit assist in global search

### Changed

- **Playback** — prefer direct play before live transcode; safer hover preview remux/live fallback for layout-broken MP4s
- **Face match default** — new databases use Suggest only (not auto-apply)
- **Smart wizard** — **Enhance now** as the safe one-click default; CLIP / neighbor tags suggest for review instead of auto-applying
- **Path tag parser** — enabled by default for new/first-assigned tag categories (opt out in field settings)
- **Meta manager** — Capabilities tab renamed to Built-in fields; clearer category menus
- **Edit dialog** — compact tag color control and clearer value restore buttons
- **Settings** — compact vertical nav on mobile; remove obsolete app cache-clear UI
- **API recovery** — reconnect after local API disconnects without a full app restart
- **Browser layout** — sole library layout; mobile-friendly control deck; denser edit dialogs
- **Huge galleries** — virtual masonry for large image sets; infinite card grids stay non-virtual with throttled loads and less CLS
- **Performance** — Slim SQL projections, Sharp for hashes/faces, API in a separate Electron Node child, larger image data window with safer thumbs; faster auto chapters

### Fixed

- **Packaged app launch** — rewrite Electron `../api|app|shared` requires onto `.backend-build` so the asar finds modules after the packaging change (fixes missing `../api/types/errors` on startup); spawn the API child with a real directory `cwd` (asar path is a file → `ENOTDIR`); ship Drizzle SQL migrations in the asar for new databases
- **Hover preview** — wrong scrub-frame flash, sticky unavailable cache (TTL), leave fade / scroll guard
- **WebM duration** — probe packet PTS when container metadata is missing (live chunks / playability)
- **Find scene / mix playlists** — semantic seeks land on the matching tile instead of EOF or stolen resume
- **FFmpeg thumbs** — single-image thumbnail generation edge cases
- **Semantic index UX** — partial CLIP index no longer looks “ready”; locale strings for new features
- **Duplicates merge** — confirm before single-group merge, especially when deleting loser files
- **Locale switching** — image viewer chrome and related UI polish
- **Feedback bugs** — starter meta, shift-select, tag counts, relaunch, page settings, splash

## [1.5.0] - 2026-08-05

### Added

- **Browser layout** — Eagle-style library view with tags sidebar, inspector panel, compact control deck, and docked filters panel
- **Collapsible sidebar** — icon rail with library links, tag categories, settings, and tracked folders
- **All Tags page** — manage categories and move tags in bulk
- **Duplicate finder** — scoped duplicate search and visual grid fingerprinting
- **Grid multi-select** — keyboard range and shift selection in item grids
- **Path-regex tags** — extract tags from paths in array meta fields with multi-OS presets and regex builder UX
- **Mixed tag input** — combined tag entry UX
- **Native drag-out** — drag media cards to the desktop with a compact ghost
- **TPDB photo slots** — assign photos by size and resolution
- **Context menu** — copy tag name; move tags between categories

### Changed

- **Tag page** — auto full/minimal layout from hero images; remove compact mode and manual design switcher; polish quick filters and metadata panel
- **Inspector and filters** — collapsible inspector, compact filter chips, unified sort and group-by controls
- **Settings** — video preview settings, toast swipe-to-dismiss, reordered sections
- **Meta editing** — Basics/Pinning tabs on media types; improved field editing and path-regex UX
- **Tag names** — enforce global uniqueness; default category settings

### Fixed

- **Watched folders** — hide untracked or disabled folders in navigation; fix false active state on sidebar rail links
- **Big preview** — keep video alive on right-click for thumb capture; smoother blur and backdrop dismiss
- **openPath IPC** — failures that showed "reply was never sent"
- **Toasts** — leave animation, timeout progress, and pre-hide flash
- **Media drop overlay** — clear stuck state; resolve bundled preview images
- **Tag image upscale** — hardening and status UX
- **Settings nav** — icon alignment and locale strings
- **Update snackbar** — HTML preview and changelog dialog stacking
- **Build pipeline** — TypeScript, ESLint, test schema drift, and postinstall compile failures that blocked CI and Release
- **API errors** — correct HTTP status and JSON for tag name conflicts, LAN access locks, and other domain errors
- **Request validation** — body schemas on settings, tabs, playlists, saved filters, and watched-folder routes

## [1.4.0] - 2026-07-28

### Added

- **Face recognition** — detect faces in videos, enroll people from tag photos, match and auto-tag; enrollment quality checks, reference-photo tips, and CamGirlFinder-friendly review UX
- **Gender filter** — optionally keep only women or men when scanning video faces (InsightFace genderage, ~1.3 MB on demand)
- **Virtual folder tags** — folder tags with inheritance, manager UI, and compact settings lists
- **Player** — turn off live transcoding mid-playback and switch to direct play (or pick a quality to turn it back on); centered spinner while preparing/buffering
- **Connection recovery** — banner when the server is lost, with Electron auto-relaunch after prolonged downtime
- **Global search** — Tab-to-pin tags with filtered results

### Changed

- **Library chrome** — simpler first-run setup, shared SideBar/BottomBar nav, unified maintenance tools, decluttered edit dialogs (field search, unsaved-close guard)
- **Filters** — edit mode for add/reorder/delete, improved filter sets and category-style group dividers
- **App tabs** — align to the left and append new tabs at the end
- **Context menus** — regroup media actions (play/playlist, then folder/move/organize; copy near select); clearer separators and source-card highlight
- **Branding** — refresh chrome, derive page background from primary; remove logo/name from the app bar
- **Shell architecture** — route more UI/catalog sync off the global event bus onto typed app catalogs and commands
- **Locales** — catch up German, French, Spanish, Portuguese, Japanese, Chinese, and Russian for face recognition, CamGirlFinder, onboarding, and measurement units

### Fixed

- **Live transcode** — encode in short windows again (not to EOF) so scrubbing/seeking does not thrash the CPU; hand off on the actual playback position to avoid skipped frames; never upscale past the source resolution
- **Big preview** — soft drop shadow; do not open while a context menu is active
- **Tag page** — restore quick filters with co-occurrence API; offset header when filters are docked; compact mobile layout
- **Performer pictures** — stop reverting after replace due to get-file HTTP cache
- **Path parser** — match multi-word tags inside longer path chunks
- **Hover cards** — keep fully inside the viewport with cursor-aware placement
- **Select mode** — list totals and related Electron desktop chrome polish
- **Tag chips** — collapse long lists on media cards
- **Tag edit dialog** — no longer closes immediately on open
- **Context submenu spacing** — nested items align with regular list rows after divider fixes

## [1.3.4] - 2026-07-20

### Added

- **Image-only view mode** — for videos and tags
- **Global search context menu** — open the item context menu from search results
- **mpv / IINA launch** — play videos with MediaChips marks as chapters
- **Measurement units** — per-meta units with scrape conversion and type checks
- **Tag autocomplete** — load more options when scrolling the dropdown

### Changed

- **Fingerprints** — oshash-only hashing; drop full-file SHA-256 for faster add/dedup
- **Pinned meta chips** — hide empty values on media cards

### Fixed

- **Tag cards** — rating and favorite update after edit

## [1.3.3] - 2026-07-18

### Changed

- **Filters panel** — opaque background instead of glass transparency
- **README** — finish translating the troubleshooting section to English

## [1.3.2] - 2026-07-18

### Fixed

- **Docker arm64** — reuse the builder `better-sqlite3` binary instead of a second QEMU rebuild that could SIGILL

## [1.3.1] - 2026-07-18

### Fixed

- **Video wall titles** — keep library card names in sync after file rename and edit-dialog save
- **Play submenu** — MediaChips and external player actions work again from nested context menus
- **Tag profile images** — restore Edit for performer/avatar slots, including missing image types

## [1.3.0] - 2026-07-18

### Added

- **TMDB scraper plugin** — bundled movie and person scrapers with poster download and auto-color apply
- **Pinned tag auto-scrape** — TPDB/TMDB scrape actions on pinned tag-chip menus
- **Items list grouping** — group by letter, media fields, and pinned meta (server-side item groups)
- **Tag merge** — merge tags within a category and merge tag categories with same-name auto-merge; unique tag-link rows
- **Stash / Jellyfin / Plex / Emby import plugins** — library import modeled on Stash; distributable zip packages
- **Scraper meta auto-setup** — one-click creation of performer and scene scraper meta fields
- **Folder browser** — sortable name/size/modified columns; optional show-hidden toggle
- **Locales** — German, French, Japanese, and Brazilian Portuguese UI, docs, and CLIP tag localization
- **Aspect-ratio presets** — preset cards and custom inputs instead of radios
- **Add-media ETA** — show estimated time while adding media from Stash import

### Changed

- **Tag chip colors** — show colors only when explicitly saved
- **Empty number/rating meta** — keep blank instead of defaulting to 0
- **Home widgets** — collapse empty widgets; keep top-tag categories in menu order
- **Grouped chips** — enabled by default; preset card meta limited to size, views, and media count
- **Stash import** — performers image aspect ratio 5:8; extract Stash into bundled `mediachips.stash` plugin
- **Meta pinning UI** — clean up assignments on delete and refresh pinning
- **Docker Compose** — pull the published image by default
- **Translations** — catch up Spanish and Chinese for scene scraper and fingerprint keys
- **Select mode** — exit with Escape; harden context-menu i18n lookup

### Fixed

- **Card thumbs** — rating and favorite overlay visibility and styling
- **LowDB restore** — fail less often on duplicate media paths
- **LowDB migration** — avoid stack overflow on large bulk inserts

## [1.2.0] - 2026-07-17

### Added

- **Global search** — match media and tags via assigned tags, synonyms, and bookmark notes; server-side tag autocomplete for faster filters
- **Play clips by tag** — compile matching marker segments into a playable playlist from a tag page
- **In-app folder browser** — browse and pick folders when adding media; reuse across pickers with optional Electron native dialogs; fill side-panel height
- **Folder path filters** — browse library paths from filters and match media under a selected folder
- **Filter row reorder** — persistent drag-and-drop ordering for filter rows
- **Tag category field form preview** — live preview while editing meta field settings (renamed from “Tags”)
- **NAS Docker packaging** — container image and browser mount UX for network storage setups
- **Busy port prompt** — ask for an alternate listen port when Electron finds the default port in use
- **ThePornDB API key** — store the key in global app config (`config.json`) so it applies across all libraries

### Changed

- **Home favorites** — show favorite media in random order
- **Home library health** — faster health check
- **Infinite scroll** — correct title counts and raise the DOM window to 500 items
- **Electron scrolling / home widgets** — smoother scroll behavior and more stable widget layout
- **Localized filter dates** — show filter dates in the active locale and translate the date picker title
- **Video edit dialog** — clearer thumbnail action layout/labels; auto-refresh file info while editing
- **App bar tab arrows** — match scroll arrow backgrounds to the app bar color
- **Database settings** — remove the manual database size calculate button

### Fixed

- **TypeScript** — production `vue-tsc` build errors (config port, global search unions, meta preview hints, tag ids)
- **Scraper posters** — warn when poster downloads fail; stop scraped video posters from reverting to the original thumb; fix performer auto-scrape country, synonyms, and poster selection
- **Scene scrape cards** — refresh media card tags after applying a scene
- **Hover previews** — fix gray pillarboxes on vertical videos; disable card thumbnail zoom when video preview is enabled; fix big-preview context menus and watched-progress / playhead UI
- **Edit dialog** — more reliable file existence checks
- **Tag autocomplete** — prevent blur from clearing already selected chips
- **Context menus** — sibling submenus no longer stay open on hover
- **Windows system bar** — center the title and keep window controls non-draggable

## [1.1.2] - 2026-07-15

### Fixed

- **CI** — eslint scraper/`HeadersInit` failures; tests updated for `oshash` migration

## [1.1.1] - 2026-07-15

### Fixed

- **Scene/performer auto-scrape** — reuse newly created performers and tags across media instead of inserting duplicates on each item

## [1.1.0] - 2026-07-15

### Added

- **Plugin system** — install user plugins from folder or zip; SFW builds strip the adult plugin; Adult plugin zip for SFW installs; sample Hello plugin for testing
- **Adult scrapers as a plugin** — ThePornDB scene and performer scrapers moved into `@mediachips/plugin-adult` with direct API calls
- **Scene scraper** — manual and bulk scene scrape dialogs, settings wiring, marker import as meta marks, gender filter for performer search/import
- **Hybrid fingerprints** — dedup, backfill, and folder scan using media fingerprints / oshash storage
- **Library path tag parsing** — parse tags from paths library-wide with preview dialog and match precision controls
- **Plugins settings** — catalog UX with installed and planned sections; link to the official download site
- **Getting-started onboarding** — clearer copy, screenshots, reopen entry points; adult scraper setup guide
- **SideBar navigation** — section labels and rail tooltips
- **Markers shuffle sort** — random order option on the markers page
- **Synonyms meta setting** — toggle synonyms on tag category metadata fields
- **License device management** — deactivate other devices with live server status
- **MS Store licensing** — separate licensing path for store builds
- **Patreon sponsor link** via GitHub FUNDING.yml

### Changed

- **Grid video previews** — 3×3 sprite grids instead of timeline strips; improved hover/fullscreen big preview UX and start position
- **Scraper onboarding** — hash step merged into media setup; clearer scraper settings UX
- **Bulk scrape UX** — status counts, hideable tasks, clearer cancel handling
- **In-app documentation** — settings tree and articles match current tabs (Plugins, Database maintenance, items-per-page, fingerprint dedup, Adult scrapers)
- **Paginated media grids** — virtual row rendering stays off to avoid jumpy scroll at page sizes like 50
- **Electron LAN share** — keep UI offline from LAN discovery and copy a real share URL
- **Performer scraper transfer** — bio → bookmarks, country/synonym fields, aliases as tag synonyms on auto-apply

### Fixed

- **Array filter labels** — swap "excludes one of" / "excludes all" so they match include operators (and user expectations)
- **Filters panel blur** — restore `backdrop-filter` on the panel (pseudo-element + isolation broke the glass effect)
- **macOS Dock restore** — clicking the Dock icon after closing the main window shows the app again
- **Grid hover preview** — direct play without live cinema; clearer unavailable state; fix stuck big preview for missing files
- **Player** — audio leak on close; marker seek on live transcode; Chromium playback for pathological H.264 MP4 layouts
- **Bulk path edits** — stop turning media names into full Windows paths; relative shared imports for Electron path updates
- **Bulk edit** — selection persistence and stale tag display after edits
- **Migration** — LowDB empty-database false success; clearer API migration error messages
- **App bar** — tab clicks and scroll arrow styling
- **SFW packaged builds** — no crash when dotenv/adult routes are absent
- **TypeScript** — production build type errors unblocked
- **Tag UI** — refresh MetaInputArray labels after database tag updates; keep marks when deleting tags; poster import and tag card image hover
- **updatedAt** — bump media `updatedAt` when new tags are assigned
- **File drops** — skip redundant file scan on direct drops
- **Playability checks** — faster checks; hide big preview letterbox bars

## [1.0.11] - 2026-07-11

### Added

- **"Only" array filter condition** — match items whose tag set is exactly the selected values (no extras, no omissions); supported in client filters, media SQL, and tag SQL
- **Automated release notes** — GitHub Releases are populated from `CHANGELOG.md` during CI publish
- **In-app changelog** — view release notes from update notifications, on first launch after updating, and in version history (bundled from `CHANGELOG.md`)
- **Skip update version** — hide a specific offered update until a newer version is published

### Changed

- **Tag array filter SQL** — faster join-based queries instead of correlated subqueries
- **Array filter labels** — corrected "excludes all" / "excludes one of" icons and wording to match actual behavior
- **Filter panel** — hide value inputs for empty/not-empty and boolean conditions; align condition icons with labels
- **Hover preview cards** — softer shadow with wider diffusion
- **Version history** — recent versions are loaded from `CHANGELOG.md` instead of manual HTML entries

### Fixed

- **License API parsing** — tolerate null or malformed activate/info responses without crashing registration
- **Dev API routing** — route localhost requests through the Vite proxy to avoid CORS errors when loading thumbnails in Electron dev

## [1.0.10] - 2026-07-10

### Added

- **Performer scraper** — automated single and batch tag updates from external sources
- **Pinned metadata sorting** — sort media and tags by pinned fields; grouped sort options in the toolbar dropdown

### Changed

- **Toolbar sort dropdown** — highlight the active sort option
- **Card descriptions** — improved visibility of empty rating and favorite icons

### Fixed

- **Tag deletion** — refresh the items list and filtered total after removing a tag
- **Ungrouped card chips** — icon and text spacing in metadata chips
- **ToolbarSort TypeScript errors** — restore CI type-check

## [1.0.9] - 2026-07-10

### Added

- **Tag page image carousel** — browse tag images in a carousel on tag pages
- **Compact hover previews** — tag and media hover previews shown as item cards
- **Windows portable release** — publish a portable build alongside the installer

### Changed

- **Metadata chip padding** — tighter spacing in media and tag grid cards
- **Virtual grid** — re-enabled for paginated lists while infinite scroll stays fully rendered
- **Grid memory use** — reduced memory consumption during long infinite scroll sessions

### Fixed

- **Player seek hotkeys** — use store time correctly during transcode playback
- **Tag thumbnails and scraper transfer** — refresh edge cases after data transfer

## [1.0.7] - 2026-07-10

### Added

- **Grid video previews** — inline playback timeline and thumb refresh on hover

### Changed

- **Player status overlays** — progress and playback labels on the video player

### Fixed

- **Windows install** — Electron fallback and HTTP model download when bundled assets are missing

## [1.0.6] - 2026-07-09

### Added

- **Big video preview size** — configurable preview dimensions with global persistence

### Changed

- **Global drag-and-drop** — improved file drop handling and tag suggestions after import
- **Drop zone overlay** — dismiss, styling, and re-drag hover state fixes

## [1.0.5] - 2026-07-09

### Fixed

- **Filters panel** — blur, search, and list styling
- **Electron startup** — relative shared imports in API repos
- **Checkbox meta values** — correct boolean handling; removed unused `nameSingular`
- **Auto-color migration** — updated migration count expectations
- **Find missing media** — nullable missing count type in search results

## [1.0.4] - 2026-07-09

### Added

- **Tag color from cover** — pick tag color from `main.jpg` with category auto-color setting
- **On-demand video thumbnails** — generate missing thumbs when serving thumb files
- **Website capture scripts** — Playwright-based screenshot capture from a running app
- **Database icons** — visual database identifiers in settings
- **Tag page design hint** — compact info alert for layout options

### Changed

- **Tag category settings** — simplified configuration; layout switching moved to tag pages
- **Tag page layout switcher** — restored button-toggle design
- **Video timeline thumbs** — per-frame timestamp instead of file duration

### Fixed

- **Database settings** — responsiveness and maintenance status loading
- **Video static preview** — switching from grid to thumb view
- **Legacy backup repair** — schema repair and favorite heart display
- **Schema null normalization** — TypeScript build compatibility

## [1.0.3] - 2026-07-08

### Fixed

- **Windows console validation noise** — API response schemas accept SQLite `null` values for media timestamps, totals, and meta names
- **Tag suggestions on import** — accept plain file path strings in `suggestTagsFromPaths` requests
- **Open file/folder on Windows** — prefer native Electron IPC for `openPath` instead of the HTTP task endpoint
- **Electron IPC crashes** — ignore malformed `getItemsFromDb` / `removeEntitiesFromState` payloads in preload
- **Transcode defaults** — read transcode settings from `config.json` when keys are missing from server config

## [1.0.2] - 2026-07-08

### Fixed

- **Media metadata and previews on add** — restore synchronous ffprobe metadata and video thumbnail generation during import so files appear in the library with previews immediately

### Changed

- **Duplicate detection on import** — keep fast basename/filesize checks with background content hashing instead of blocking on full-file hashes

## [1.0.1] - 2026-07-08

### Fixed

- **Server hang after adding media** — queue background post-processing (ffmpeg, ffprobe, content hash) with concurrency limits so bulk imports no longer freeze the API
- **Phantom scrollbar in navigation sidebar on Windows**
- **Flaky E2E navigation** blocked by the onboarding overlay

### Changed

- **Windows system menu** — simplified menu order; removed Edit and Window menus

## [1.0.0] - 2026-07-07

First stable release of the Vue 3 rewrite.

### Added

- **LowDB migration wizard** — auto-detects legacy `dbs.json` on startup and opens the migration dialog
- **Onboarding wizard** — first-launch setup guide with resumable progress stored in `config.json`
- **Tag page layouts** — switchable designs per tag category (profile, grid, and more)
- **Metadata field pinning** — drag-and-drop boards for assigning and reordering pinned fields
- **Windows system tray** — optional minimize-to-tray on close (Settings → General)
- **Windows Window menu** — Minimize, Zoom, and Full Screen in the system menu bar
- **FTS search** — full-text search for tags and media with lazy ML model loading
- **Video codec backfill** — maintenance task for videos missing ffprobe metadata
- **Copy to clipboard** — tag names and file paths from the tag page header
- **E2E test suite** — expanded from smoke tests to 16 scenarios (API auth, health, backups, navigation)
- **Coverage thresholds** in CI to prevent test coverage regression

### Changed

- **Vue 3 rewrite** — first stable release on the `master` branch
- **Machine-level settings** — global options (zoom, LAN access, transcode, tray) moved from the database to `config.json`
- **License registration** — stored in `config.json` instead of the database
- **Backend** — migrated to ESM imports; Drizzle ORM with performance indexes for duplicates and filters
- **Startup performance** — deferred heavy modules, lazy-loaded home widgets, trimmed packaged logs, smaller installers
- **Library browsing** — server-side tag pagination, grid thumb prefetch, stabilized infinite scroll
- **Watched folders** — faster imports, improved scan reliability, menu badge refresh after adding files
- **Tag list loading** — `find_duplicates` no longer forces the legacy JS filter path for tag pages
- **API error responses** — task controllers return structured `{ message }` instead of raw error objects
- **Production logging** — removed debug console output from Electron bootstrap and server startup
- **Bundle loading** — country flags and material icon data load lazily in separate chunks

### Fixed

- **Production builds** — tags and media lists empty in packaged installers (server imported from excluded `src/`)
- **Global search** — filtering for non-ASCII media and tag names; hover preview aspect ratio
- **Tag and media editing** — FTS sync on save; dialogs stay open until pinned meta save completes
- **Database switching** — home widgets refresh after activation
- **Drag-and-drop overlay** — confined to main content area; respects app chrome offsets
- **PageTag** — API failures now show notifications and an error alert instead of failing silently
- **DialogMigration** — restore backup errors are surfaced to the user
- **Timeline and player** — hover preview positioning; frame images for scrub preview
- **Tag previews** — `unavailable.png` fallback when thumb files are missing
- **Filter panel** — dropdown positioning and overlay z-index
- **Windows** — folder drag-and-drop via `webUtils.getPathForFile`; Task API routes in packaged builds
- **Media insert** — normalized SQLite bind values for `better-sqlite3`

### Upgrade notes

- **From v0.14.x-beta:** in-app auto-update should deliver v1.0.0; otherwise install manually once
- **From v0.13.1 or older:** install the latest beta or v1.0.0 manually first
- **Portable Windows** builds do not support in-app auto-update
- **macOS** builds are unsigned; see [INSTALLATION.md](./INSTALLATION.md) for Gatekeeper steps and manual DMG update flow

## [0.14.2-beta] - 2026-06-26

### Fixed

- **Windows folder drag-and-drop** — use `webUtils.getPathForFile` in preload so dropped folders resolve correctly in Electron
- **Drag-and-drop overlay** — confined to the main content area below the app bar instead of covering the entire window
- **Media insert failures** — normalize SQLite bind values for `better-sqlite3` so new media records save reliably

### Upgrade notes

- **From v0.14.1-beta:** in-app auto-update should deliver this beta; otherwise install manually once
- **From v0.14.0-beta or older:** install the latest v0.14.x-beta manually first
- **Portable Windows** builds do not support in-app auto-update
- **macOS** builds are unsigned; see [INSTALLATION.md](./INSTALLATION.md) for Gatekeeper steps and manual DMG update flow
- This is a **beta** — report issues on GitHub before the stable v0.14.0 release

## [0.14.1-beta] - 2026-06-26

### Added

- **Global search UX** — virtual scrolling and keyboard navigation for faster browsing through large result sets

### Changed

- **Electron 42 and Vite 8** upgrade with Rolldown-compatible build configuration
- **Database layer** — replaced `sqlite3` with `better-sqlite3` and a Sequelize dialect adapter; separate Node/Electron rebuild scripts for dev server and packaged app
- **Image processing** — replaced `sharp` with Jimp for metadata, thumbnails, and batch image generation
- **Video processing** — replaced `fluent-ffmpeg` with spawn-based helpers; ffmpeg binaries unpacked from asar on Windows
- **Separate player window** — title synced with the current file, playback stops when the window closes, improved Windows window chrome
- **Dependency cleanup** — removed unused `lodash-es`, `vue-drag-drop`, and `vuewordcloud`; consolidated on `lodash`
- **rimraf v6** — callers migrated to the promise API
- **Native module rebuild hooks** (`preelectron` / `preserver`) so `better-sqlite3` matches the active Node or Electron runtime

### Fixed

- **Windows packaged builds** — Task API routes missing because `fs-extra` and `rimraf` were not bundled; improved route load diagnostics
- **Windows packaged builds** — video image generation, timeline generation, and file resolution on Windows paths
- **Windows license registration** — device ID lookup via Electron IPC and fallback HTTP endpoints; activation no longer fails with 404 when the local API base URL is wrong
- **Electron API calls using LAN IP instead of localhost** — API requests stay on the page origin so `config.ip` no longer breaks local desktop sessions on Windows
- **License fingerprint in dev mode** — no longer falls back to Vite HTML; validates a real hex device ID
- **Global search** — hover preview aspect ratio for video results
- **Task API registration on Electron** — lazy-loaded image modules and video-core fallback when native image processing fails to load on Windows

### Upgrade notes

- **From v0.14.0-beta:** in-app auto-update should deliver this beta; otherwise install manually once
- **From v0.13.1 or older:** install v0.14.0-beta or v0.14.1-beta manually first
- **Portable Windows** builds do not support in-app auto-update
- **macOS** builds are unsigned; see [INSTALLATION.md](./INSTALLATION.md) for Gatekeeper steps and manual DMG update flow
- This is a **beta** — report issues on GitHub before the stable v0.14.0 release

## [0.14.0-beta] - 2026-06-25

### Added

- **Redesigned home page** with configurable widgets (stats, extended stats, continue watching, favorites, top views, markers, health alerts, top tags, quick actions)
- **Audio** and **text** media types with full backend and UI support
- **SFW mode** — optional blur for images in the main content area
- **Persistent interface zoom** with keyboard shortcuts and settings
- **Markers page** — filtering, sorting, infinite scroll, and thumbnail generation
- **Settings → Video** tab; **field pinning** with drag-reorder
- **Database maintenance tools** and batch video image generation
- **Mute toggle** on fullscreen video hover preview

### Changed

- **Settings** reorganized into General, Appearance, Library, Files, Video, and About tabs
- Improved **items pagination**, infinite scroll, smart playlists, and saved filters UI
- Settings lists show **database sizes**; filters drawer readability improved
- **Item context menu** labels localized across all locales

### Fixed

- **Production builds (DMG/installers)** — tags and media lists empty because server code imported from excluded `src/`
- API routing gaps; macOS auto-update for unsigned builds
- License activation, tag page tabs, player error layout, import duplicates
- System player on Windows 11; country flags with commas in names
- Image viewer, list pagination regressions, settings scroll layout

### Upgrade notes

- **From v0.13.1:** in-app auto-update should deliver this beta if you are already on v0.13.1; otherwise install manually once
- **From v0.13.0 or older:** install v0.13.1 or v0.14.0-beta manually first
- **Portable Windows** builds do not support in-app auto-update
- **macOS** builds are unsigned; see [INSTALLATION.md](./INSTALLATION.md) for Gatekeeper steps and manual DMG update flow
- This is a **beta** — report issues on GitHub before the stable v0.14.0 release

## [0.13.1] - 2026-06-20

### Added

- **In-app auto-update** for Windows (NSIS), macOS (ZIP), and Linux (AppImage) via GitHub Releases
- **GitHub Actions** — CI workflow and multi-platform release pipeline (Windows, macOS, Linux)
- **In-app version history** entry for the v0.13.0 Vue 3 rewrite

### Changed

- **macOS releases** — separate `arm64` and `x64` DMG/ZIP builds instead of a universal binary

### Fixed

- Release publish workflow — single publish job, installer-only uploads, retries, git checkout for `gh release create`

### Upgrade notes

- **From v0.13.0:** install v0.13.1 manually once; in-app auto-update works starting from this version (Windows/Linux fully; macOS checks for updates and opens DMG)
- **Portable Windows** builds do not support in-app auto-update
- **macOS** builds are unsigned; see [INSTALLATION.md](./INSTALLATION.md) for Gatekeeper and manual update steps

## [0.13.0] - 2026-06-19

Major release: full Vue 3 rewrite on Vite, Vuetify 3, Pinia, Electron 39, and Express 5.

See [release notes](https://github.com/fupdec/MediaChips/releases/tag/v0.13.0) and in-app version history for details.
