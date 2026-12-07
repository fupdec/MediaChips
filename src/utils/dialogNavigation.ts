import {nextTick, type Ref} from 'vue'

export async function navigateAfterDialogClose(dialog: Ref<boolean>, action: () => void) {
  dialog.value = false
  // Navigation must also work when the dialog's leave transition is interrupted.
  await nextTick()
  action()
}
