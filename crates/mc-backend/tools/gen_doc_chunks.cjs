// Regenerates crates/mc-backend/data/doc_chunks.json from the compiled Node
// docRetrieval (buildDocChunks per catalog locale). Run from the repo root
// after `.backend-build` is up to date:  node crates/mc-backend/tools/gen_doc_chunks.cjs
const path = require('path')
const fs = require('fs')
const root = path.resolve(__dirname, '../../..')
const t = require(path.join(root, '.backend-build/shared/documentation/translations.js'))
const r = require(path.join(root, '.backend-build/shared/docRetrieval.js'))
const catalogs = t.default || t
const out = {}
for (const locale of Object.keys(catalogs)) {
  out[locale] = r.buildDocChunks(locale).map((c) => ({id: c.id, title: c.title, text: c.text}))
}
fs.writeFileSync(path.join(__dirname, '../data/doc_chunks.json'), JSON.stringify(out))
console.log('locales', Object.keys(out).join(','))
