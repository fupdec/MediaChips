/** Horizontal angle of a VR video and how the two eyes share the frame. */
export const VR_MODES = ['off', '180-sbs', '180-tb', '180-mono', '360-mono', '360-tb', '360-sbs'] as const
export type VrMode = typeof VR_MODES[number]
