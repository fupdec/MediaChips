import type {LocationQuery, RouteLocationNormalizedGeneric, Router} from 'vue-router'

/** Query keys that change how a list is shown, not which list it is. */
const PRESENTATION_QUERY_KEYS = new Set(['page', 'limit', 'size', 'view', 'sortBy', 'sortDir', 'groupBy'])

export function routeScopeKey(route: {path: string; query: LocationQuery}): string {
  const query = Object.keys(route.query).filter(key => !PRESENTATION_QUERY_KEYS.has(key)).sort()
    .map(key => [key, route.query[key]])
  return JSON.stringify([route.path, query])
}

type LeaveCheck = () => boolean | Promise<boolean>
let leaveCheck: LeaveCheck | null = null

/** The inspector registers here while it is on screen; returns the unregister function. */
export function registerLeaveCheck(check: LeaveCheck): () => void {
  leaveCheck = check
  return () => { if (leaveCheck === check) leaveCheck = null }
}

/** False when the user wants to stay with unsaved edits. Call it before changing any state of the current list. */
export async function confirmLeave(): Promise<boolean> {
  return leaveCheck ? leaveCheck() : true
}

/** Install before guards that reset the list, so that a cancelled navigation leaves everything as it was. */
export function installLeaveCheck(router: Router): void {
  router.beforeEach((to: RouteLocationNormalizedGeneric, from: RouteLocationNormalizedGeneric) => {
    if (!leaveCheck || routeScopeKey(to) === routeScopeKey(from)) return true
    return confirmLeave()
  })
}
