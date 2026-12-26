# Player chrome (overlays over video)

Short guide for the dark surfaces that sit on top of the picture: transport buttons,
menus, mark form, marks lane, sidebars, tips and status chips.

Player overlays stay dark for contrast over video (`resolvePlayerOverlayTheme` always
returns `dark`). App Light/Dark still syncs the window fill and OS chrome.

## Two materials

| Mode | When | Material |
| --- | --- | --- |
| Glass | HTML5 player (in-app dialog always) | Translucent fill + `backdrop-filter` blur. Each surface may use its own alpha. |
| Tint | **Native mpv** in the separate player window only (`html.mpv-native-active`) | No backdrop sampling of native video. One shared CSS tint. |

The in-app dialog never prefers mpv (`shouldPreferNativePlayer` / Electron `mpv:init`):
punching a video hole through the main window broke the sidebar under vibrancy.
The separate window always prefers mpv when the native backend is available.

`PlayerSurface.vue` toggles `mpv-native-active` / `mpv-native-window` only for a
native session in the standalone player window. It never sets `mpv-native-embedded`
or `--mpv-hole` on the main library window.

Tint tokens and transport-button fills live under `html.mpv-native-active`. The
separate window needs the opaque panel token so sidebars do not show the desktop
through a clear Electron frame.

## Shared tint (native mpv)

Defined in `src/assets/styles/player.scss` under `html.mpv-native-active`:

| Token | Role |
| --- | --- |
| `--player-chrome-surface` | Dark charcoal overlay fill (menus, mark form, marks lane, tips) — may be translucent over video |
| `--player-chrome-panel` | Opaque charcoal for side panels (playlist / marks) that sit beside the picture over a clear window |
| `--player-chrome-button` | Lighter transport-button tint (same RGB, lower alpha) |
| `--player-chrome-surface-hover` | Same family, slightly lighter (marks lane hover) |
| `--player-chrome-edge` | Shared hairline border |
| `--player-chrome-well` / `--player-chrome-well-hover` | Nested lifts (tabs, time wells, kbd chips) — soft white, not black |
| `--player-chrome-shadow` / `--player-chrome-shadow-lg` | Drop shadows for pills vs larger panels (form, sidebar, menus) |
| `--trim-surface` / `--mark-form-surface` | Remapped to the panel fill |

Keep **one** panel alpha. Nested controls only use the well tokens (or lighter white
tints). Do not invent a second panel opacity or dig near-black pits into the surface.

Transport buttons (`.buttons` only) use `--player-chrome-button`. Icons/content there are
forced to light ink so a leaked Light app theme cannot blank them on charcoal. Buttons
inside a `v-btn-group` stay transparent so the group paints once. Do not paint `.controls`
broadly — the mark form / trim dock also live there and must keep theme CTAs
(Add/Save uses success).

## Seek / volume track

Seek and volume **fills** use `color="white"`, as does the timeline hover range
and dot. Unplayed lanes use a light translucent `track-color` on the dark player
overlay (`rgba(255,255,255,0.38)`), so the full lane stays visible on black
frames; the light overlay theme uses `rgba(0,0,0,0.4)`. Matching 6px thickness
keeps the lane readable without a rim outline. Vuetify’s default
`.v-slider-track__background--opacity` (0.38) is forced back to `1` in the player.
Independent of chrome tint. Buffer, loading stripes and stream remainders keep
the primary accent. The seek bar stays in normal flow inside the timeline;
marks, mark ranges, hover and the skip chip are vertically centred on the
measured track. The gap under the track matches the gap under the transport buttons. Arrow-key seeks
put a white skip-seconds chip on the timeline; volume changes put a white percent
chip on the volume track.

## Bottom scrim

In native mpv the control-bar gradient is off (`transparent`): pills carry their own
tint and shadow. HTML5 players keep the soft gradient on `.controls.v-card`.

## Checklist for new player UI

1. Prefer `var(--player-chrome-surface)` (or `--mark-form-surface` / `--trim-surface`)
   instead of a hard-coded `rgba(18, 18, 20, …)`.
2. If the overlay must look correct with native mpv, add its selector to the
   `html.mpv-native-active` list in `player.scss` (or inherit a remapped CSS variable).
3. Do not re-enable `backdrop-filter` under `html.mpv-native-active`.
4. HTML5 glass can keep blur and local alphas; no need to match the mpv tint.
5. `html.mpv-native-window` clears page shells (`.v-application`, `.player-standalone`)
   so native video shows through the separate window. Do not bring back main-window
   hole punch (`mpv-native-embedded` / `--mpv-hole`) — it collapsed the vibrancy
   sidebar. Never blank all `.v-overlay__content`, or tooltips/menus attached to
   `#player` lose their fill.
6. Sticky controls inside side panels (mode toggle, chips) need
   `--player-chrome-button` / `--player-chrome-panel` when blur is off; they sit over
   a transparent sticky strip above the scrolling list.
