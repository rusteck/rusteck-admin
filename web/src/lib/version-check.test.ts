import { describe, expect, it } from 'vitest'
import { entryScript, newVersionDeployed } from './version-check'

const html = (src: string) =>
  `<!doctype html><html><head><script>var x</script><script type="module" crossorigin src="${src}"></script></head><body><div id="root"></div></body></html>`

const serve = (body: string, status = 200) => (async () => new Response(body, { status })) as unknown as typeof fetch

describe('entryScript', () => {
  it('finds the module entry of a built index.html', () => {
    expect(entryScript(html('/assets/index-abc.js'))).toBe('/assets/index-abc.js')
    expect(entryScript('<html><body>maintenance</body></html>')).toBeNull()
  })
})

describe('newVersionDeployed', () => {
  it('is true only when the served entry differs', async () => {
    expect(await newVersionDeployed('/assets/index-abc.js', serve(html('/assets/index-def.js')))).toBe(true)
    expect(await newVersionDeployed('/assets/index-abc.js', serve(html('/assets/index-abc.js')))).toBe(false)
  })

  it('ignores error pages and pages without an entry', async () => {
    expect(await newVersionDeployed('/assets/index-abc.js', serve(html('/assets/index-def.js'), 502))).toBe(false)
    expect(await newVersionDeployed('/assets/index-abc.js', serve('<p>restarting</p>'))).toBe(false)
  })
})
