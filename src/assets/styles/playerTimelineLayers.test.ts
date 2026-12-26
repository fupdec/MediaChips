import {readFileSync} from 'node:fs'
import path from 'node:path'
import {describe, expect, it} from 'vitest'

describe('player timeline layers', () => {
  const scss = readFileSync(path.join(__dirname, 'player.scss'), 'utf8')

  it('paints the hover dot above a mark range and under the mark dot', () => {
    const hover = scss.slice(scss.indexOf('.timeline-hover {'), scss.indexOf('.timeline-skip-chip {'))
    const mark = scss.slice(scss.indexOf('  .mark {'), scss.indexOf('  .marks-track {'))

    expect(hover).toMatch(/z-index:\s*3/)
    expect(mark).toMatch(/\.timeline\s*\{[\s\S]*?z-index:\s*2/)
    expect(mark).toMatch(/\.mark-dot\s*\{[\s\S]*?z-index:\s*4/)
    expect(mark.slice(0, mark.indexOf('.timeline {'))).not.toMatch(/z-index:/)
  })

  it('does not blur the video behind the seek track', () => {
    const start = scss.indexOf('.timeline.v-card-actions {')
    const timeline = scss.slice(start, scss.indexOf('  .mark {', start))
    expect(timeline).toMatch(/\.v-slider-track\s*\{\s*margin:\s*0;\s*\}/)
    expect(timeline).not.toMatch(/\.v-slider-track\s*\{[^}]*backdrop-filter/)
  })

  it('gives the lane and mark ranges the thickness of the progress fill', () => {
    const start = scss.indexOf('.timeline-slider {')
    const slider = scss.slice(start, scss.indexOf('&--transcode', start))
    expect(slider).toMatch(
      /\.v-slider-track,\s*\.v-slider-track__background,\s*\.v-slider-track__fill\s*\{\s*height:\s*\$player-track-thickness;/,
    )
    const hover = scss.slice(scss.indexOf('.timeline-hover {'), scss.indexOf('.timeline-skip-chip {'))
    const mark = scss.slice(scss.indexOf('  .mark {'), scss.indexOf('  .marks-track {'))
    expect(hover).not.toMatch(/&__range/)
    expect(mark).toMatch(/\.timeline\s*\{[^}]*?height:\s*\$player-track-thickness;/)
    expect(mark).not.toMatch(/&:hover \.timeline\s*\{[^}]*height:/)
  })

  it('hangs every overlay on one fixed track line', () => {
    expect(scss.match(/--player-timeline-track-offset:[^;]+/g)).toEqual([
      '--player-timeline-track-offset: #{$player-track-offset}',
    ])
    for (const name of ['.timeline-hover {', '.timeline-skip-chip {', '.timeline-ab-loop {', '.timeline-trim {', '  .mark {']) {
      const start = scss.indexOf(name)
      const block = scss.slice(start, scss.indexOf('z-index', start))
      expect(block, name).toMatch(/bottom: (calc\()?var\(--player-timeline-track-offset\)/)
    }
    const mark = scss.slice(scss.indexOf('  .mark {'), scss.indexOf('.mark-dot {'))
    expect(mark).toMatch(/top: calc\(\$player-track-thickness \/ -2\)/)
    expect(mark).not.toMatch(/translateY/)
  })

  it('keeps the same contrasting seek background in HTML5 and mpv', () => {
    const timeline = readFileSync(path.join(__dirname, '../../components/app/player/PlayerTimeline.vue'), 'utf8')
    expect(scss.match(/--player-seek-track-lane:[^;]+/g)).toEqual([
      '--player-seek-track-lane: rgba(144, 144, 150, 0.86)'
    ])
    expect(scss).toMatch(/\.timeline-slider \.v-slider-track\s*\{\s*box-shadow: 0 0 0 1px rgba\(0, 0, 0, 0\.16\)/)
    expect(scss).not.toMatch(/\.v-slider-track__background\s*\{\s*box-shadow: inset/)
    expect(timeline).toContain('track-color="var(--player-seek-track-lane)"')
  })
})
