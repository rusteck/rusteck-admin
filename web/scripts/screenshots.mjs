// Reshoots docs/screenshots/ (README) against a running server: `pnpm screenshots`.
//
// Start a fresh server with the built UI first, for example (SQLite, release build):
//   cd web && pnpm build
//   cd ../server && DATABASE_URL='sqlite:///tmp/rusteck-shots.db?mode=rwc' STATIC_DIR=../web/dist \
//     SETUP_TOKEN=screenshots CODEGEN_ROOT=/srv/rusteck cargo run --release
// The script finishes the setup wizard if it is pending, seeds neutral demo data (example.com
// users, departments, positions, a few files), then shoots every page in English and Chinese at
// 1440×900 @2x in the installed Google Chrome (playwright-core, no browser download). The server
// monitor shows a stub host (DEMO_HOST) so the machine that ran it stays out of the docs.
//
// Env: SHOTS_URL (http://127.0.0.1:8080), SHOTS_USER (admin), SHOTS_PASSWORD (rusteck-demo),
// SETUP_TOKEN (screenshots), SHOTS_OUT (../docs/screenshots), SHOTS_ONLY (comma-separated names),
// SHOTS_CHANNEL (chrome; Linux/Windows), SHOTS_CHROME (the Chrome binary on macOS).
import { chmod, mkdir, mkdtemp, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { chromium } from 'playwright-core'

const BASE = (process.env.SHOTS_URL ?? 'http://127.0.0.1:8080').replace(/\/$/, '')
const USER = process.env.SHOTS_USER ?? 'admin'
const PASSWORD = process.env.SHOTS_PASSWORD ?? 'rusteck-demo'
const SETUP_TOKEN = process.env.SETUP_TOKEN ?? 'screenshots'
const OUT = process.env.SHOTS_OUT ?? fileURLToPath(new URL('../../docs/screenshots/', import.meta.url))
const ONLY = process.env.SHOTS_ONLY?.split(',').map((s) => s.trim())
const VIEWPORT = { width: 1440, height: 900 }

async function api(method, path, { token, json, form } = {}) {
  const res = await fetch(`${BASE}/api${path}`, {
    method,
    headers: {
      ...(token ? { authorization: `Bearer ${token}` } : {}),
      ...(json ? { 'content-type': 'application/json' } : {}),
    },
    body: json ? JSON.stringify(json) : form,
  })
  const body = await res.json().catch(() => ({}))
  if (!res.ok || body.code !== 0) throw new Error(`${method} ${path}: ${res.status} ${body.msg ?? ''}`)
  return body.data
}

async function setupAndLogin() {
  const status = await api('GET', '/setup')
  if (status.required) {
    await api('POST', '/setup', {
      json: { site_name: 'rusteck', username: USER, nickname: 'Administrator', password: PASSWORD, email: 'admin@example.com', keep_demo: true, demo_password: 'rusteck-demo-user', token: SETUP_TOKEN },
    })
  }
  return (await api('POST', '/auth/login', { json: { username: USER, password: PASSWORD } })).token
}

/** A list endpoint's rows, paged or not. */
const list = (data) => (Array.isArray(data) ? data : data.list)

/** Every node of a list or tree response. */
const flat = (nodes) => nodes.flatMap((n) => [n, ...flat(n.children ?? [])])

const DEPARTMENTS = ['Engineering', 'Operations', 'Customer Support']
const POSITIONS = [
  { name: 'Engineer', code: 'engineer' },
  { name: 'Editor', code: 'editor' },
  { name: 'Auditor', code: 'auditor' },
]
const USERS = [
  { username: 'ops', nickname: 'Operations', email: 'ops@example.com', dept: 'Operations', position: 'engineer' },
  { username: 'editor', nickname: 'Content Editor', email: 'editor@example.com', dept: 'Operations', position: 'editor' },
  { username: 'auditor', nickname: 'Auditor', email: 'auditor@example.com', dept: 'Engineering', position: 'auditor' },
  { username: 'support', nickname: 'Support Desk', email: 'support@example.com', dept: 'Customer Support', enabled: false },
]

/** Small solid-and-checkered PNGs drawn by the browser, so the file grid has thumbnails. */
async function drawPng(page, colors) {
  const data = await page.evaluate(([a, b]) => {
    const c = document.createElement('canvas')
    c.width = c.height = 240
    const g = c.getContext('2d')
    for (let y = 0; y < 8; y++) for (let x = 0; x < 8; x++) {
      g.fillStyle = (x + y) % 2 ? a : b
      g.fillRect(x * 30, y * 30, 30, 30)
    }
    return c.toDataURL('image/png').split(',')[1]
  }, colors)
  return Buffer.from(data, 'base64')
}

async function seed(token, page) {
  let depts = flat(list(await api('GET', '/departments', { token })))
  for (const [i, name] of DEPARTMENTS.entries()) {
    if (!depts.some((d) => d.name === name)) await api('POST', '/departments', { token, json: { name, sort: i + 1 } })
  }
  depts = flat(list(await api('GET', '/departments', { token })))
  let positions = list(await api('GET', '/positions?page=1&page_size=100', { token }))
  for (const [i, p] of POSITIONS.entries()) {
    if (!positions.some((x) => x.code === p.code)) await api('POST', '/positions', { token, json: { ...p, sort: i + 1 } })
  }
  positions = list(await api('GET', '/positions?page=1&page_size=100', { token }))

  const users = await api('GET', '/users?page=1&page_size=100', { token })
  const roles = await api('GET', '/roles?page=1&page_size=100', { token })
  const userRole = list(roles).find((r) => r.code === 'user')
  for (const u of USERS) {
    if (list(users).some((x) => x.username === u.username)) continue
    const { dept, position, ...fields } = u
    await api('POST', '/users', {
      token,
      json: {
        ...fields,
        password: 'example-password',
        role_ids: userRole ? [userRole.id] : [],
        dept_id: depts.find((d) => d.name === dept)?.id ?? null,
        position_id: positions.find((p) => p.code === position)?.id ?? null,
      },
    })
  }

  const files = await api('GET', '/files?page=1&page_size=100', { token })
  if (list(files).length === 0) {
    const form = new FormData()
    const add = (name, type, bytes) => form.append('file', new Blob([bytes], { type }), name)
    add('logo.png', 'image/png', await drawPng(page, ['#2563eb', '#bfdbfe']))
    add('banner.png', 'image/png', await drawPng(page, ['#16a34a', '#bbf7d0']))
    add('cover.png', 'image/png', await drawPng(page, ['#ea580c', '#fed7aa']))
    add('inventory.csv', 'text/csv', 'sku,name,stock\nA-100,Notebook,42\nA-101,Pen,310\n')
    add('handbook.pdf', 'application/pdf', '%PDF-1.4\n% rusteck demo file\n%%EOF\n')
    add('release-notes.txt', 'text/plain', 'Example release notes.\n')
    await api('POST', '/files', { token, form })
  }

  // One run of the token cleanup, so the jobs page shows a last result.
  const jobs = await api('GET', '/jobs?page=1&page_size=100', { token })
  const cleanup = list(jobs).find((j) => j.handler === 'clean_revoked_tokens')
  if (cleanup && !cleanup.last_run_at) await api('POST', `/jobs/${cleanup.id}/run`, { token })
}

const GiB = 1024 ** 3
/** What the server monitor screenshot shows in place of this machine: a 4-core, 8 GB Linux VM. */
const DEMO_HOST = {
  host: { hostname: 'rusteck-demo', os: 'Ubuntu', os_version: '24.04', kernel: '6.8.0-51-generic', arch: 'x86_64', uptime_secs: 12 * 86400 + 5 * 3600 + 42 * 60, load_average: [0.42, 0.35, 0.31] },
  cpu: { brand: 'Intel Xeon Processor (Icelake)', cores: 4, usage: 12.4, per_core: [15.2, 9.8, 13.1, 11.5] },
  memory: { total: 8 * GiB, used: 2.9 * GiB, swap_total: 2 * GiB, swap_used: 0.1 * GiB },
  disks: [{ name: '/dev/vda1', mount_point: '/', file_system: 'ext4', total: 80 * GiB, available: 61 * GiB }],
}

/** Opens `path` and waits for the page to settle. */
async function open(page, path) {
  await page.goto(`${BASE}${path}`)
  await page.waitForLoadState('load')
  await page.locator('main, [data-slot="sidebar-inset"]').first().waitFor()
  await page.waitForTimeout(1200)
}

async function shot(page, name, locale, options = {}) {
  const file = `${OUT}${name}${locale === 'en' ? '' : `.${locale}`}.png`
  await page.mouse.move(0, VIEWPORT.height - 1)
  // Toasts ("Read 6 fields from the table") would cover the header.
  await page.addStyleTag({ content: '[data-sonner-toaster] { display: none !important; }' })
  if (options.tall) {
    // A taller window instead of a full-page capture, which repeats the sticky header and sidebar.
    await page.setViewportSize({ width: VIEWPORT.width, height: options.tall })
    await page.waitForTimeout(500)
    await page.evaluate(() => window.scrollTo(0, 0))
  }
  await page.screenshot({ path: file, animations: 'disabled', caret: 'hide' })
  if (options.tall) await page.setViewportSize(VIEWPORT)
  console.log('wrote', file)
}

const want = (name) => !ONLY || ONLY.includes(name)

/** Each shot: [file name, steps that leave the page ready]. */
const SHOTS = [
  ['dashboard', (p) => open(p, '/dashboard')],
  ['users', (p) => open(p, '/system/users')],
  ['menus', async (p) => {
    await open(p, '/system/menus')
    // The users menu with its buttons, as in the README's description.
    await p.locator('tr', { hasText: '/system/users' }).first().locator('button').first().click()
    await p.waitForTimeout(500)
  }],
  ['role-permissions', async (p) => {
    await open(p, '/system/roles')
    // The limited "user" role: its menu tree shows what a grant looks like.
    await p.locator('tr').filter({ has: p.getByRole('cell', { name: 'user', exact: true }) }).getByRole('button', { name: /Permissions|权限/ }).click()
    await p.waitForTimeout(1000)
  }],
  ['codegen', async (p) => {
    await open(p, '/system/codegen')
    await p.getByRole('combobox').first().click()
    await p.getByRole('option', { name: 'plugin_notices' }).click()
    await p.waitForTimeout(500)
    await p.getByRole('button').filter({ hasText: /^\s*(Preview|预览代码)\s*$/ }).click()
    await p.waitForTimeout(1000)
  }, { tall: 1721 }], // the form, the file tabs and the start of the generated code
  ['apis', (p) => open(p, '/system/apis')],
  ['jobs', (p) => open(p, '/system/jobs')],
  ['plugins', (p) => open(p, '/system/plugins')],
  ['files', (p) => open(p, '/system/files')],
  ['dicts', (p) => open(p, '/system/dicts')],
  ['logs', (p) => open(p, '/system/logs')],
  ['server', (p) => open(p, '/system/server')],
  ['settings', (p) => open(p, '/system/settings')],
  ['dashboard-dark', async (p) => {
    await p.evaluate(() => localStorage.setItem('theme', 'dark'))
    await open(p, '/dashboard')
  }],
]

/**
 * Chrome in `lang`. `--lang` works on Linux and Windows; macOS Chrome takes its language from
 * Cocoa's `-AppleLanguages (xx)`, which Playwright won't pass (a bare `(xx)` looks like a URL to
 * it), so a throwaway wrapper adds it.
 */
async function launch(lang) {
  const channel = process.env.SHOTS_CHANNEL ?? 'chrome'
  if (process.platform !== 'darwin') return chromium.launch({ channel, args: [`--lang=${lang}`] })
  const chrome = process.env.SHOTS_CHROME ?? '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome'
  const dir = await mkdtemp(join(tmpdir(), 'rusteck-shots-'))
  const wrapper = join(dir, 'chrome')
  await writeFile(wrapper, `#!/bin/sh\nexec "${chrome}" "$@" -AppleLanguages "(${lang})"\n`)
  await chmod(wrapper, 0o755)
  return chromium.launch({ executablePath: wrapper })
}

await mkdir(OUT, { recursive: true })
const token = await setupAndLogin()
for (const locale of ['en', 'zh-CN']) {
  // Chrome's own language sets native controls (date inputs), so each language gets its own browser.
  const browser = await launch(locale === 'en' ? 'en-US' : 'zh-CN')
  try {
    const context = await browser.newContext({
      viewport: VIEWPORT,
      deviceScaleFactor: 2,
      locale: locale === 'en' ? 'en-US' : 'zh-CN',
      colorScheme: 'light',
      timezoneId: 'UTC',
    })
    // The server monitor would show the machine that ran this (its name, CPU, memory, swap and
    // disks); show a typical small Linux server instead. Only the rusteck process row stays real.
    await context.route('**/api/system/server', async (route) => {
      const res = await route.fetch()
      const body = await res.json()
      if (body.data) Object.assign(body.data, DEMO_HOST)
      await route.fulfill({ response: res, json: body })
    })
    // Every load starts with no saved tabs, so each shot shows only its own page tab.
    await context.addInitScript(() => sessionStorage.removeItem('rusteck-tabs'))
    const page = await context.newPage()
    await page.goto(`${BASE}/login`)
    await page.evaluate(() => localStorage.setItem('theme', 'light'))
    if (locale === 'en') await seed(token, page)
    await page.reload()
    await page.getByRole('button', { name: /^(Sign in|登录)$/ }).waitFor()
    if (want('login')) await shot(page, 'login', locale)

    await page.locator('input').nth(0).fill(USER)
    await page.locator('input[type=password]').fill(PASSWORD)
    await page.getByRole('button', { name: /^(Sign in|登录)$/ }).click()
    await page.waitForURL(/\/dashboard/)

    for (const [name, prepare, options = {}] of SHOTS) {
      if (!want(name)) continue
      await prepare(page)
      await shot(page, name, locale, options)
    }
    await context.close()
  } finally {
    await browser.close()
  }
}
