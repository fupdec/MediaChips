import { integer, sqliteTable, text } from 'drizzle-orm/sqlite-core'

/** What the archive says about a comic, plus the reader's own state (user*, currentPage, finished, readAt). */
export const comicMetadata = sqliteTable('comicMetadata', {
  mediaId: integer('mediaId').primaryKey(),
  format: text('format').default(''),
  fileStamp: text('fileStamp').default(''),
  pageCount: integer('pageCount').default(0),
  coverPage: integer('coverPage').default(0),
  title: text('title'),
  series: text('series'),
  number: text('number'),
  volume: text('volume'),
  year: integer('year'),
  publisher: text('publisher'),
  writer: text('writer'),
  artist: text('artist'),
  genre: text('genre'),
  language: text('language'),
  summary: text('summary'),
  direction: text('direction').default('ltr'),
  userDirection: text('userDirection'),
  userLayout: text('userLayout'),
  currentPage: integer('currentPage').default(0),
  finished: integer('finished').default(0),
  readAt: text('readAt'),
})
