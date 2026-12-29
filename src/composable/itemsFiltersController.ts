import type { FilterObject } from '../../shared/entities/filter'

export type ItemsFiltersController = {
  apply: () => void | Promise<void>
  applySaved: (filters: FilterObject[] | unknown) => void | Promise<void>
  deactivate: (filter: FilterObject) => void
  deactivateAll: () => void | Promise<void>
}

let active: ItemsFiltersController | null = null

export function registerItemsFiltersController(api: ItemsFiltersController) {
  active = api
  return () => {
    if (active === api) active = null
  }
}

/** True once Filters.vue has mounted and registered (after items page init). */
export function isItemsFiltersControllerRegistered(): boolean {
  return active != null
}

export function useItemsFiltersController(): ItemsFiltersController {
  return {
    apply: () => active?.apply(),
    applySaved: (filters) => active?.applySaved(filters),
    deactivate: (filter) => active?.deactivate(filter),
    deactivateAll: () => active?.deactivateAll(),
  }
}
