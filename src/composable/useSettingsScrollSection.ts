import {onBeforeUnmount, onMounted, ref, watch, type Ref} from 'vue'
import {currentSettingsSection} from '@/utils/settingsContents'

/** Track the content scroll area, including the outer page scroller on narrow screens. */
export function useSettingsScrollSection(
  content: Ref<HTMLElement | null>,
  sections: Ref<Array<{section: string; elementId?: string}>>,
) {
  const activeSection = ref('')
  let frame = 0
  let mutations: MutationObserver | undefined
  let resize: ResizeObserver | undefined

  function update() {
    frame = 0
    const root = content.value
    if (!root) return
    const style = getComputedStyle(root)
    const container = ['auto', 'scroll'].includes(style.overflowY)
      ? root : root.closest<HTMLElement>('.main-scroll')
    if (!container) return
    const bounds = container.getBoundingClientRect()
    const offset = parseFloat(getComputedStyle(container).scrollPaddingTop) || 0
    const entries = sections.value.flatMap(section => {
      const element = section.elementId ? document.getElementById(section.elementId) : null
      if (!element || !root.contains(element) || !element.getClientRects().length) return []
      return [{section: section.section, top: element.getBoundingClientRect().top - bounds.top - offset}]
    })
    const atBottom = container.scrollHeight > container.clientHeight + 1
      && container.scrollTop + container.clientHeight >= container.scrollHeight - 2
    activeSection.value = currentSettingsSection(entries, atBottom)
  }

  function schedule() {
    if (!frame) frame = requestAnimationFrame(update)
  }

  watch(sections, schedule, {flush: 'post'})
  onMounted(() => {
    document.addEventListener('scroll', schedule, true)
    window.addEventListener('resize', schedule)
    mutations = new MutationObserver(schedule)
    if (content.value) {
      mutations.observe(content.value, {childList: true, subtree: true, attributes: true, attributeFilter: ['style', 'class', 'open']})
      resize = new ResizeObserver(schedule)
      resize.observe(content.value)
      if (content.value.firstElementChild) resize.observe(content.value.firstElementChild)
    }
    schedule()
  })
  onBeforeUnmount(() => {
    document.removeEventListener('scroll', schedule, true)
    window.removeEventListener('resize', schedule)
    mutations?.disconnect()
    resize?.disconnect()
    if (frame) cancelAnimationFrame(frame)
  })
  return activeSection
}
