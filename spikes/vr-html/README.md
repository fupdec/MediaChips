# VR video in HTML5 spike

An ordinary `<video>` decodes the file, WebGL 2 projects one eye of a 180°/360° equirectangular frame onto
a flat view. The main question: does this stay smooth with 5-8K files? See `docs/player-hdr-vr-plan.ru.md`.

```bash
npm run spike:vr-html -- /path/to/vr180_sbs.mp4 [more files]   # without a path it asks for files
node --test spikes/vr-html/spike.test.mjs
```

Drag to look around, wheel to zoom. If the picture looks bent or doubled, choose another projection.
Fisheye files (MKX200, RF52 and similar) are not supported and look distorted.

**Measure** plays the same 15 seconds twice: as plain video, then through WebGL while the view keeps turning.
Leave the window visible and do not touch it. The report is printed to the terminal, and "Copy report" copies it:

- `decoderDropped`: frames the browser dropped. High in both runs means decoding is the limit, not the projection.
- `missedByPage`: frames the browser showed but the page did not draw in time.
- `longGaps`: gaps of more than 1.5 frame periods. When `sourceFps` is close to or above the display rate, or
  does not divide into it, compare the two runs rather than reading the number alone.
- `playbackSpeed`: 1 is real time.
- `uploadMs` / `gpuMs`: CPU time to hand a frame to WebGL, and GPU time of a frame (null if the GPU does not report it).

Files are served from a loopback HTTP server, because WebGL may only read same-origin or CORS-approved video.
Remote sources that redirect to another host are not covered here.

Delete the folder and the `spike:vr-html` script to remove the prototype.
