import type Database from 'better-sqlite3'

export type ClipIndexRevision = {schema: number; external: number; value: number}
const installed = new WeakMap<object, number>()
const names = ['clip_insert', 'clip_update', 'clip_delete', 'clip_media_insert', 'clip_media_update', 'clip_media_delete', 'clip_media_conflict_insert', 'clip_media_conflict_update']

/** Connection-local change journal: no migration or persistent user-schema changes. */
export function readClipIndexRevision(sqlite: Database.Database): ClipIndexRevision {
  const schema = Number(sqlite.pragma('schema_version', {simple: true}))
  if (installed.get(sqlite) !== schema) {
    for (const name of names) sqlite.exec(`DROP TRIGGER IF EXISTS temp.mc_${name}`)
    sqlite.exec(`CREATE TEMP TABLE IF NOT EXISTS mc_clip_revision (value INTEGER NOT NULL);
      INSERT INTO mc_clip_revision SELECT 0 WHERE NOT EXISTS (SELECT 1 FROM mc_clip_revision);
      CREATE TEMP TABLE IF NOT EXISTS mc_clip_changes (id INTEGER PRIMARY KEY, revision INTEGER NOT NULL);`)
    const record = (id: string) => `INSERT INTO mc_clip_changes VALUES (${id}, (SELECT value FROM mc_clip_revision))
      ON CONFLICT(id) DO UPDATE SET revision = excluded.revision;`
    const trigger = (name: string, event: string, body: string, when = '') => sqlite.exec(`CREATE TEMP TRIGGER mc_${name} ${event}
      ${when} BEGIN UPDATE mc_clip_revision SET value = value + 1; ${body} END`)
    trigger('clip_insert', 'AFTER INSERT ON main.mediaClipEmbeddings', record('NEW.mediaId'))
    trigger('clip_delete', 'AFTER DELETE ON main.mediaClipEmbeddings', record('OLD.mediaId'))
    trigger('clip_update', 'AFTER UPDATE OF mediaId, embedding, dims, model ON main.mediaClipEmbeddings', record('OLD.mediaId') + record('NEW.mediaId'),
      'WHEN NEW.mediaId IS NOT OLD.mediaId OR NEW.embedding IS NOT OLD.embedding OR NEW.dims IS NOT OLD.dims OR NEW.model IS NOT OLD.model')
    trigger('clip_media_insert', 'AFTER INSERT ON main.media', record('NEW.id'),
      'WHEN EXISTS(SELECT 1 FROM mediaClipEmbeddings WHERE mediaId = NEW.id)')
    trigger('clip_media_delete', 'AFTER DELETE ON main.media', record('OLD.id'),
      'WHEN EXISTS(SELECT 1 FROM mediaClipEmbeddings WHERE mediaId = OLD.id)')
    trigger('clip_media_update', 'AFTER UPDATE OF id, mediaTypeId ON main.media', record('OLD.id') + record('NEW.id'),
      'WHEN (NEW.id IS NOT OLD.id OR NEW.mediaTypeId IS NOT OLD.mediaTypeId) AND EXISTS(SELECT 1 FROM mediaClipEmbeddings WHERE mediaId IN (OLD.id, NEW.id))')
    // REPLACE can silently delete another row through a unique path/oldId constraint without DELETE triggers.
    const columns = sqlite.pragma('table_info(media)') as {name: string}[]
    const unique = ['path', 'oldId'].filter(name => columns.some(column => column.name === name))
    if (unique.length) {
      const conflict = unique.map(name => `media.${name} = NEW.${name}`).join(' OR ')
      const where = `id IS NOT NEW.id AND (${conflict})`
      const conflicts = `INSERT INTO mc_clip_changes SELECT id, (SELECT value FROM mc_clip_revision) FROM media WHERE ${where}
        ON CONFLICT(id) DO UPDATE SET revision = excluded.revision;`
      trigger('clip_media_conflict_insert', 'BEFORE INSERT ON main.media', conflicts, `WHEN EXISTS(SELECT 1 FROM media WHERE ${where})`)
      trigger('clip_media_conflict_update', `BEFORE UPDATE OF ${unique.join(',')} ON main.media`, conflicts, `WHEN EXISTS(SELECT 1 FROM media WHERE ${where})`)
    }
    installed.set(sqlite, schema)
  }
  const row = sqlite.prepare('SELECT value FROM temp.mc_clip_revision').get() as {value: number}
  return {schema, external: Number(sqlite.pragma('data_version', {simple: true})), value: row.value}
}

export function clearClipIndexTracking(sqlite: Database.Database) {
  if (!sqlite.open || sqlite.inTransaction) return
  for (const name of names) sqlite.exec(`DROP TRIGGER IF EXISTS temp.mc_${name}`)
  sqlite.exec('DROP TABLE IF EXISTS temp.mc_clip_changes; DROP TABLE IF EXISTS temp.mc_clip_revision')
  installed.delete(sqlite)
}
