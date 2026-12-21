import { beforeEach, describe, expect, it } from 'vitest'
import { parseSiteDefaults, presetPatch, sanitizeSettings, useSettings } from './settings'

describe('sanitizeSettings', () => {
  it('keeps known keys with valid values', () => {
    expect(sanitizeSettings({ accent: 'blue', radius: 0.75, showTabs: false, maxTabs: 10, contentWidth: 'fixed', watermarkText: 'ACME' }))
      .toEqual({ accent: 'blue', radius: 0.75, showTabs: false, maxTabs: 10, contentWidth: 'fixed', watermarkText: 'ACME' })
  })

  it('drops unknown keys, wrong types and values outside the choices', () => {
    expect(sanitizeSettings({
      accent: 'pink', radius: 0.3, layoutMode: 'grid', showTabs: 'yes', maxTabs: -1, idleLockMinutes: 2.5, extra: 1, set: 'x',
      __proto__: { accent: 'blue' },
    })).toEqual({})
  })

  it('takes nothing from non-objects', () => {
    for (const v of [null, 3, 'x', [1], undefined]) expect(sanitizeSettings(v)).toEqual({})
  })
})

describe('parseSiteDefaults', () => {
  it('reads valid JSON and ignores broken or missing values', () => {
    expect(parseSiteDefaults('{"accent":"green","bogus":1}')).toEqual({ accent: 'green' })
    expect(parseSiteDefaults('{not json')).toEqual({})
    expect(parseSiteDefaults(undefined)).toEqual({})
  })
})

describe('presetPatch', () => {
  it('leaves the personal settings alone', () => {
    const patch = presetPatch('classic')
    expect(patch).toMatchObject({ accent: 'blue', sidebarInverted: true })
    for (const k of ['watermark', 'grayscale', 'persistTabs', 'maxTabs', 'idleLockMinutes']) expect(patch).not.toHaveProperty(k)
  })
})

describe('site defaults', () => {
  beforeEach(() => {
    useSettings.setState({ siteDefaults: {} })
    useSettings.getState().reset()
  })

  it('apply to settings nobody changed, and become what reset returns to', () => {
    useSettings.getState().applySiteDefaults({ accent: 'rose', layoutMode: 'top-mix' })
    expect(useSettings.getState()).toMatchObject({ accent: 'rose', layoutMode: 'top-mix' })
    useSettings.getState().set({ accent: 'blue' })
    useSettings.getState().reset()
    expect(useSettings.getState().accent).toBe('rose')
  })

  it('never override what the user chose', () => {
    useSettings.getState().set({ accent: 'blue' })
    useSettings.getState().applySiteDefaults({ accent: 'rose', showFooter: false })
    expect(useSettings.getState()).toMatchObject({ accent: 'blue', showFooter: true, siteDefaults: { accent: 'rose', showFooter: false } })
  })

  it('follow a later change of the defaults while the user still has the previous ones', () => {
    useSettings.getState().applySiteDefaults({ accent: 'rose' })
    useSettings.getState().applySiteDefaults({ accent: 'green' })
    expect(useSettings.getState().accent).toBe('green')
  })
})
