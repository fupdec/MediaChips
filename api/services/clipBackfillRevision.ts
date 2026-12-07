import type Database from 'better-sqlite3'

const triggerNames = ['embedding_insert', 'embedding_delete', 'embedding_update', 'media_insert', 'media_delete', 'media_update',
  'type_insert', 'type_delete', 'type_update', 'conflict_insert', 'conflict_update']
type Installed = {schema: number; temp: number; epoch: number}
const installed = new WeakMap<object, Installed>()
let epoch = 0

export type ClipBackfillRevision = {schema: number; external: number; epoch: number; value: number; reset: number; floor: number}

/** Independent status journal also tracks media without embeddings. Nothing is persisted to the library schema. */
export function readClipBackfillRevision(sqlite: Database.Database): ClipBackfillRevision {
  const schema = Number(sqlite.pragma('schema_version', {simple: true}))
  const temp = Number(sqlite.pragma('temp.schema_version', {simple: true}))
  let previous = installed.get(sqlite)
  if (!previous || previous.schema !== schema || previous.temp !== temp) {
    const ownObjects = sqlite.prepare("SELECT count(*) AS n FROM sqlite_temp_master WHERE name GLOB 'mc_clip_status_*'").get() as {n: number}
    if (!previous || previous.schema !== schema || ownObjects.n !== triggerNames.length + 2) {
      for (const name of triggerNames) sqlite.exec(`DROP TRIGGER IF EXISTS temp.mc_clip_status_${name}`)
      sqlite.exec(`CREATE TEMP TABLE IF NOT EXISTS mc_clip_status_revision (value INTEGER NOT NULL, reset INTEGER NOT NULL, floor INTEGER NOT NULL);
        INSERT INTO mc_clip_status_revision SELECT 0,0,0 WHERE NOT EXISTS(SELECT 1 FROM mc_clip_status_revision);
        CREATE TEMP TABLE IF NOT EXISTS mc_clip_status_changes (id INTEGER PRIMARY KEY, revision INTEGER NOT NULL);`)
      const record = (id: string) => `INSERT INTO mc_clip_status_changes VALUES (${id},(SELECT value FROM mc_clip_status_revision))
        ON CONFLICT(id) DO UPDATE SET revision = excluded.revision;`
      const trigger = (name: string, event: string, body: string, when = '') => sqlite.exec(`CREATE TEMP TRIGGER mc_clip_status_${name}
        ${event} ${when} BEGIN UPDATE mc_clip_status_revision SET value = value + 1; ${body} END`)
      trigger('embedding_insert', 'AFTER INSERT ON main.mediaClipEmbeddings', record('NEW.mediaId'))
      trigger('embedding_delete', 'AFTER DELETE ON main.mediaClipEmbeddings', record('OLD.mediaId'))
      trigger('embedding_update', 'AFTER UPDATE OF mediaId,embedding,dims,model ON main.mediaClipEmbeddings', record('OLD.mediaId') + record('NEW.mediaId'),
        'WHEN NEW.mediaId IS NOT OLD.mediaId OR NEW.embedding IS NOT OLD.embedding OR NEW.dims IS NOT OLD.dims OR NEW.model IS NOT OLD.model')
      trigger('media_insert', 'AFTER INSERT ON main.media', record('NEW.id'))
      trigger('media_delete', 'AFTER DELETE ON main.media', record('OLD.id'))
      trigger('media_update', 'AFTER UPDATE OF id,mediaTypeId ON main.media', record('OLD.id') + record('NEW.id'),
        'WHEN NEW.id IS NOT OLD.id OR NEW.mediaTypeId IS NOT OLD.mediaTypeId')
      const reset = 'UPDATE mc_clip_status_revision SET reset = value;'
      trigger('type_insert', 'AFTER INSERT ON main.mediaTypes', reset)
      trigger('type_delete', 'AFTER DELETE ON main.mediaTypes', reset)
      trigger('type_update', 'AFTER UPDATE OF id,type ON main.mediaTypes', reset, 'WHEN NEW.id IS NOT OLD.id OR NEW.type IS NOT OLD.type')
      // REPLACE through a unique path/oldId can remove a pending item without firing DELETE triggers.
      const columns = sqlite.pragma('table_info(media)') as {name: string}[]
      const unique = ['path', 'oldId'].filter(name => columns.some(column => column.name === name))
      // Keep the same trigger inventory even on minimal schemas used by benchmarks.
      const where = unique.length ? `id IS NOT NEW.id AND (${unique.map(name => `media.${name} = NEW.${name}`).join(' OR ')})` : '0'
      const conflicts = `INSERT INTO mc_clip_status_changes SELECT id,(SELECT value FROM mc_clip_status_revision) FROM media WHERE ${where}
        ON CONFLICT(id) DO UPDATE SET revision = excluded.revision;`
      trigger('conflict_insert', 'BEFORE INSERT ON main.media', conflicts, `WHEN EXISTS(SELECT 1 FROM media WHERE ${where})`)
      trigger('conflict_update', `BEFORE UPDATE OF ${unique.length ? unique.join(',') : 'id'} ON main.media`, conflicts,
        `WHEN EXISTS(SELECT 1 FROM media WHERE ${where})`)
      previous = {schema, temp: 0, epoch: ++epoch}
    }
    previous = {...previous!, temp: Number(sqlite.pragma('temp.schema_version', {simple: true}))}
    installed.set(sqlite, previous)
  }
  const row = sqlite.prepare('SELECT value,reset,floor FROM temp.mc_clip_status_revision').get() as {value: number; reset: number; floor: number}
  return {...row, schema, epoch: previous!.epoch, external: Number(sqlite.pragma('data_version', {simple: true}))}
}

export function acknowledgeClipBackfillRevision(sqlite: Database.Database, value: number) {
  sqlite.prepare('DELETE FROM temp.mc_clip_status_changes WHERE revision <= ?').run(value)
  // Another independent consumer with an older snapshot must rebuild rather than miss pruned changes.
  sqlite.prepare('UPDATE temp.mc_clip_status_revision SET floor = max(floor,?)').run(value)
}
