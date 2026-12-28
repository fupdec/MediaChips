import {expect, it} from 'vitest'
import {reactive} from 'vue'
import {mediaIpcPayload} from './mediaIpcPayload'

it('makes nested reactive card fields cloneable and keeps explicit clears', () => {
  const tags = reactive([{tagId: 1}, {tagId: 2}])
  const patch = {tags: tags.slice(1), values: reactive([]), rating: undefined}
  expect(structuredClone(mediaIpcPayload(patch))).toStrictEqual({tags: [{tagId: 2}], values: [], rating: undefined})
})
