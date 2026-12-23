/** Dialog widths: sm = question, md = form, lg = form with a list or preview, xl = workspace. */
export const DIALOG_WIDTHS = {sm: 420, md: 600, lg: 880, xl: 1200} as const

export type DialogSize = keyof typeof DIALOG_WIDTHS
