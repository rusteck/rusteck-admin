#!/usr/bin/env node
// Fails when the production build contains test code: chunks named after test files, or
// chunks that bundle testing-library / vitest. Run after `vite build` (CI web job).
import { readdirSync, readFileSync } from 'node:fs'
import path from 'node:path'

const dir = path.resolve(import.meta.dirname, '../dist/assets')
const NAME = /\.(test|spec)-[^/]*\.js$/
const CONTENT = ['@testing-library', 'TestingLibraryElementError', '@vitest/']

let files
try {
  files = readdirSync(dir).filter((f) => f.endsWith('.js'))
} catch {
  console.error(`check-dist: ${dir} not found; run \`pnpm build\` first`)
  process.exit(1)
}

const problems = []
for (const f of files) {
  if (NAME.test(f)) problems.push(`${f}: named after a test file`)
  const code = readFileSync(path.join(dir, f), 'utf8')
  const hit = CONTENT.find((m) => code.includes(m))
  if (hit) problems.push(`${f}: contains ${hit}`)
}

if (problems.length) {
  console.error('check-dist: test code in the production bundle:\n  ' + problems.join('\n  '))
  process.exit(1)
}
console.log(`check-dist: ${files.length} chunks, no test code`)
