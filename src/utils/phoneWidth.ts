/** Vuetify's `xs`, for code outside components: below it the context menu is a bottom sheet. */
export const PHONE_MAX_WIDTH = 600

export function isPhoneWidth(): boolean {
  return typeof window !== 'undefined' && window.innerWidth < PHONE_MAX_WIDTH
}
