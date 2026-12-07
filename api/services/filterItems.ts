import uniqBy from 'lodash/uniqBy'
import isEmpty from 'lodash/isEmpty'
import groupBy from 'lodash/groupBy'
import shuffle from 'lodash/shuffle'
import orderBy from 'lodash/orderBy'
import type {DbItemRow, ParsedItem, ParsedItemTags} from '../../app/types/items'
import type {FilterLike} from '../types/db'
import {parseCountries} from '../utils/country'
import {normalizeExt, parseExtList} from '../utils/ext'
import {getItemSortIteratee} from '../utils/metaValueSort'
import {resolveMetaId} from '../utils/metaId'
import {catalogSourceOnlyMatch} from '../utils/catalogSourceFilterValues'
import {matchesFilterRegex} from '../db/textFunctions'
import {normalizeFiltersJoinMode, type FiltersJoinMode} from '../utils/filtersJoinMode'

export function parseItemsFromDb(items: DbItemRow[]) {
  const parseTagsAndValues = (item: DbItemRow): ParsedItemTags => {
    const data: ParsedItemTags = {
      tags: [],
      values: [],
      key: `${item.id}_${Date.now()}`,
    }

    const item_tags = item.media_tags || item.tag_tags;
    const item_values = item.media_values || item.tag_values;

    if (item_tags) {
      const tagRows = item_tags.split(/,(?=[^,]*\^)/).map((entry) => entry.split('^'));
      for (const row of tagRows) {
        data.tags.push({
          tagId: Number(row[0]),
          metaId: Number(row[1]),
        });
      }
    }
    if (item_values) {
      const valueRows = item_values.split(/,(?=[^,]*\^)/).map((entry) => entry.split('^'));
      for (const row of valueRows) {
        data.values.push({
          value: row[0],
          metaId: Number(row[1]),
        });
      }
    }
    return data;
  }

  const parsed: ParsedItem[] = []
  const indexById = new Map<DbItemRow['id'], number>()
  for (const item of items) {
    const parsedData = parseTagsAndValues(item);

    // удаляем ненужные ключи из предметов, где была строка с айдишниками
    delete item.media_tags;
    delete item.media_values;
    delete item.tag_tags;
    delete item.tag_values;

    const index = indexById.get(item.id)
    if (index !== undefined) {
      const existing = parsed[index]
      let tags = [...existing.tags, ...parsedData.tags]
      let values = [...existing.values, ...parsedData.values]
      tags = uniqBy(tags, 'tagId')
      values = uniqBy(values, 'metaId')
      const replaced: ParsedItem = {...existing, tags, values}
      parsed[index] = replaced
    } else {
      const merged: ParsedItem = {...item, ...parsedData};
      indexById.set(item.id, parsed.length)
      parsed.push(merged);
    }
  }
  return parsed;
}

const isTruthyValue = (value: unknown) => (
  value === '1' || value === 1 || value === true || value === 'true' || value === 'TRUE'
)

/** Stored timestamps without a zone ("2026-07-06 23:30:00", from CURRENT_TIMESTAMP) are UTC, as SQLite reads them. */
export function parseStoredDate(raw: unknown): Date {
  const text = String(raw ?? '').trim()
  const naive = /^(\d{4}-\d{2}-\d{2})[ T](\d{2}:\d{2}(?::\d{2}(?:\.\d+)?)?)$/.exec(text)
  return new Date(naive ? `${naive[1]}T${naive[2]}Z` : text)
}

export function filterItems(
  filters_all: FilterLike[],
  type: string,
  items: ParsedItem[],
  sortBy: string,
  direction: string,
  find_duplicates: boolean,
  duplicates_by = 'filesize',
  sortMetaType?: string | null,
  filtersJoin: FiltersJoinMode = 'and',
) {
  // отсеиваем неактивные и без условий (в случае бага)
  const filters = filters_all.filter((i: FilterLike) => {
    const isActive = i.active === true || i.active === 1 || i.active === '1'
    return isActive && i.cond
  }).map((filter) => {
    let val = filter.val
    if (filter.type === 'string' && typeof val === 'string') val = val.toLowerCase().trim()
    if ((filter.type === 'array' || filter.type === 'select') && filter.param === 'ext') {
      val = parseExtList(val as string | string[] | null | undefined)
    }
    return {...filter, val, metaId: resolveMetaId(filter.param)}
  })
  const joinMode = normalizeFiltersJoinMode(filtersJoin)

  const filterItem = (item: ParsedItem) => {
    const compareNumber = (sign: string | undefined, filterValue: unknown, itemValue: unknown) => {
      const a = Number(filterValue)
      const b = Number(itemValue)
      if (Number.isNaN(a) || Number.isNaN(b)) return false

      if (sign === 'equal' || sign === '=') return b === a
      if (sign === 'not equal' || sign === '!==') return b !== a
      if (sign === 'greater than' || sign === '>') return b > a
      if (sign === 'less than' || sign === '<') return b < a
      if (sign === 'greater than or equal' || sign === '>=') return b >= a
      if (sign === 'less than or equal' || sign === '<=') return b <= a
      return false
    }

    for (const filter of filters) {
      const by = filter.param
      const cond = filter.cond
      const val = filter.val
      const type = filter.type
      let is_match = false;
      const metaId = filter.metaId
      let item_val

      if (metaId !== null) {
        const found = item.values?.find((entry) => Number(entry.metaId) === metaId)
        item_val = found?.value
      } else if (typeof by === 'string' || typeof by === 'number') {
        item_val = item[by as keyof ParsedItem]
      }

      if (type === 'boolean') {
        is_match = isTruthyValue(item_val)
        if (cond === '!=') {
          is_match = !is_match;
        }
      } else if (type === 'date') {
        const itemDate = parseStoredDate(item_val)
        const filterDate = new Date(String(val ?? ''))
        if (Number.isNaN(itemDate.getTime()) || Number.isNaN(filterDate.getTime())) {
          is_match = false
        } else {
          const compareDay = typeof val === 'string' && /^\d{4}-\d{2}-\d{2}$/.test(val)
          // Same rule as buildDateComparison: timestamps count by their local day.
          const dayTime = (date: Date, raw: unknown) => String(raw ?? '').trim().length > 10
            ? Date.UTC(date.getFullYear(), date.getMonth(), date.getDate())
            : Date.UTC(date.getUTCFullYear(), date.getUTCMonth(), date.getUTCDate())
          is_match = compareNumber(cond,
            compareDay ? dayTime(filterDate, val) : filterDate.getTime(),
            compareDay ? dayTime(itemDate, item_val) : itemDate.getTime())
        }
      } else if (type === 'number' || type === 'rating') {
        if (item_val === null || item_val === undefined || item_val === '') {
          is_match = false
        } else if (val === null || val === undefined || val === '') {
          is_match = false
        } else {
          is_match = compareNumber(cond, val, item_val)
        }
      } else if (type === 'string') {
        const itemText = String(item_val ?? '')
        const filterText = Array.isArray(val) ? String(val[0] ?? '') : String(val ?? '')
        if (cond == 'includes' || cond == 'like') {
          is_match = itemText ? itemText.toLowerCase().includes(filterText) : false
        } else if (cond == 'excludes' || cond == 'not like') {
          is_match = itemText ? !itemText.toLowerCase().includes(filterText) : true
        } else if (cond == 'under folder') {
          const folder = filterText.replace(/[\\/]+$/, '')
          if (!folder || !itemText) {
            is_match = false
          } else {
            const lowerItem = itemText.toLowerCase()
            const lowerFolder = folder.toLowerCase()
            is_match = lowerItem.startsWith(`${lowerFolder}/`) || lowerItem.startsWith(`${lowerFolder}\\`)
          }
        } else if (cond == 'starts with') {
          is_match = itemText ? itemText.toLowerCase().startsWith(filterText.toLowerCase()) : false
        } else if (cond == 'is null') {
          is_match = !item_val;
        } else if (cond == 'not null') {
          is_match = Boolean(item_val);
        } else if (cond == 'regex') {
          // An invalid pattern typed by the user matches nothing instead of failing the whole list.
          is_match = matchesFilterRegex(filterText, itemText)
        }
      } else if (type === 'array' || type === 'select') {
        let tags: Array<number | string> = []
        if (by === 'country') {
          if (!isEmpty(item.country)) {
            tags = parseCountries(String(item.country))
          }
        } else if (by === 'ext') {
          const normalizedExt = normalizeExt(item_val as string | null | undefined)
          if (normalizedExt) tags = [normalizedExt]
        } else if (by === 'source') {
          const tokens = typeof item.sourceTokens === 'string' ? JSON.parse(item.sourceTokens) : item.sourceTokens
          tags = Array.isArray(tokens) ? tokens : []
        } else if (by === 'availability') {
          tags = [String(item.availability || 'unknown')]
        } else if (metaId !== null) {
          tags = item.tags
            .filter((entry) => Number(entry.metaId) === metaId)
            .map((entry) => entry.tagId)
        }

        const filterValues = Array.isArray(val) ? val : []

        if (cond === 'is null') { // пусто
          is_match = isEmpty(tags);
        } else if (cond === 'not null') { // не пусто
          is_match = !isEmpty(tags);
        } else if (cond === 'not in') {
          is_match = !tags.some((tagId) => filterValues.includes(tagId))
        } else if (cond === 'not in all' && by === 'ext') {
          // A file has one format, so "excludes all" means none of them (same as SQL).
          is_match = !tags.some((tagId) => filterValues.includes(tagId))
        } else if (cond === 'not in all') { // excludes all (missing at least one)
          if (!filterValues.length) {
            is_match = !isEmpty(tags);
          } else {
            is_match = !filterValues.every((entry) => tags.includes(entry))
          }
        } else if (cond === 'in only' && by === 'source') {
          is_match = catalogSourceOnlyMatch(tags, filterValues.map(String))
        } else if (cond === 'in only') {
          is_match = !isEmpty(filterValues)
            && tags.length === filterValues.length
            && filterValues.every((entry) => tags.includes(entry))
        } else if (!isEmpty(filterValues) && !isEmpty(tags)) { // если есть значения
          if (cond === 'in') { // включая один из
            is_match = tags.some((tagId) => filterValues.includes(tagId))
          } else if (cond === 'in all') { // включая все
            is_match = filterValues.every((entry) => tags.includes(entry))
          }
        }
      }
      if (joinMode === 'or' && is_match) return true
      if (joinMode === 'and' && !is_match) return false
    }
    return !filters.length || joinMode === 'and'
  }

  let result: ParsedItem[] = items

  if (find_duplicates) {
    const groupKey = duplicates_by === 'path' ? 'path' : 'filesize'
    const grouped_items = groupBy(result, groupKey);
    let items_dups: ParsedItem[] = []
    for (const key in grouped_items) {
      if (grouped_items[key].length > 1) {
        items_dups = [...items_dups, ...grouped_items[key]];
      }
    }
    result = items_dups;
  } else {
    result = result.filter((item) => filterItem(item));
  }

  if (sortBy === 'shuffle') {
    result = shuffle(result);
  } else {
    const iteratee = getItemSortIteratee(sortBy, sortMetaType)
    result = orderBy(result, [iteratee], [direction as 'asc' | 'desc']);
  }

  return result;
}

