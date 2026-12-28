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

App popup menus (context menu, selects) also turn solid under `html.mpv-native-active`;
see `--menu-surface-opacity` in `src/assets/styles/app.scss`.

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

Seek and volume **fills** use `color="white"`, as does the timeline hover
dot; hovering does not tint the track. The unplayed seek lane uses a medium gray fill
(`--player-seek-track-lane`) in both HTML5 and native mpv; a muted edge is drawn outside the whole track. The unplayed volume lane stays a light
translucent `track-color` (`rgba(255,255,255,0.38)`) because it sits on the volume
button. The seek track, its background, the progress fill and marker
ranges all use `$player-track-thickness` (6px) and stay centred on the seek track.
The volume lane is 6px too.
Vuetify’s default `.v-slider-track__background--opacity` (0.38) is forced back to
`1` in the player. Buffer, loading stripes and stream remainders use the same
white accent as the seek fill. The seek track itself has no backdrop blur, so the picture stays sharp along the bar.
The seek bar stays in normal flow inside the timeline;
marks, mark ranges, hover, the A-B loop, trim and the skip chip are vertically
centred on it through `--player-timeline-track-offset`. That offset is a constant
derived in `player.scss` from the control height and the bottom gap; it is not
measured at runtime, because a measure taken while the player animates is wrong. The hover
dot paints above a mark range and under the mark dot. The gap
under the track matches the gap under the transport buttons. Arrow-key seeks
put a white skip-seconds chip on the timeline; volume changes put a white percent
chip on the volume track.

## Bottom scrim

In native mpv the control-bar gradient is off (`transparent`): pills carry their own
tint and shadow. HTML5 players keep the soft gradient on `.controls.v-card`.

In native mpv the bar also switches without a fade: an `opacity` / `transform` transition
gives it its own compositor layer over the transparent window.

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
