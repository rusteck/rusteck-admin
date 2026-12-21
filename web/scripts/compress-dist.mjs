#!/usr/bin/env node
// Writes <file>.br and <file>.gz next to the text assets in dist/assets, which the server sends
// to browsers that accept them (server/src/web.rs) instead of compressing on every request.
// index.html is left alone: it is small and its CSP hashes the uncompressed file.
import { readdirSync, readFileSync, writeFileSync } from 'node:fs'
import path from 'node:path'
import { brotliCompressSync, constants, gzipSync } from 'node:zlib'

const dir = path.resolve(import.meta.dirname, '../dist')
const TEXT = /\.(js|mjs|css|svg|json|txt|map)$/
const MIN = 1024

let saved = 0
for (const entry of readdirSync(dir, { recursive: true, withFileTypes: true })) {
  if (!entry.isFile() || !TEXT.test(entry.name)) continue
  const file = path.join(entry.parentPath, entry.name)
  const raw = readFileSync(file)
  if (raw.length < MIN) continue
  const br = brotliCompressSync(raw, { params: { [constants.BROTLI_PARAM_QUALITY]: 11, [constants.BROTLI_PARAM_SIZE_HINT]: raw.length } })
  const gz = gzipSync(raw, { level: 9 })
  // Only worth keeping when it saves something real.
  if (br.length < raw.length * 0.9) {
    writeFileSync(`${file}.br`, br)
    saved += raw.length - br.length
  }
  if (gz.length < raw.length * 0.9) writeFileSync(`${file}.gz`, gz)
}
console.log(`compress-dist: brotli saves ${(saved / 1024).toFixed(0)} KiB`)
