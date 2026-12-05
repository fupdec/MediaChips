import {describe, expect, it} from 'vitest'
import {duplicateMergeNotifications} from './duplicateMergeNotifications'

describe('duplicateMergeNotifications', () => {
  it('leaves bulk merges with unavailable backup copies to the summary toast', () => {
    expect(duplicateMergeNotifications([
      {unavailableCopyPaths: ['/missing.avi']},
      {unavailableCopyPaths: ['nas://backup/missing.avi']},
    ], true)).toEqual([])
  })

  it('still explains unavailable backup copies when merging a single group', () => {
    expect(duplicateMergeNotifications([{unavailableCopyPaths: ['/missing.avi']}]))
      .toEqual([{type: 'info', title: 'media.dialogs.duplicate_review_unavailable_copies', text: '/missing.avi'}])
  })

  it('preserves file deletion warnings in bulk merges', () => {
    expect(duplicateMergeNotifications([
      {unavailableCopyPaths: ['/missing.avi'], fileWarnings: ['/copy.avi: source_read_only']},
      {fileWarnings: ['/other.avi: sha256_mismatch']},
    ], true)).toEqual([{
      type: 'warning', title: 'duplicateSimilarity.filesRetained',
      text: '/copy.avi: source_read_only\n/other.avi: sha256_mismatch',
    }])
  })
})
