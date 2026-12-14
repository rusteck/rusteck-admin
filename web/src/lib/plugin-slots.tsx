import type { ComponentType } from 'react'

/** Places in the shell a plugin can render into. */
export type SlotName = 'dashboard.top'

/** What `web/src/plugins/<name>/index.tsx` exports. */
export interface PluginModule {
  slots?: Partial<Record<SlotName, ComponentType>>
}

const modules = import.meta.glob<PluginModule>('../plugins/*/index.tsx', { eager: true })

/** Renders every plugin component registered for `name`, in plugin-name order. */
export function PluginSlot({ name }: { name: SlotName }) {
  const components = Object.keys(modules)
    .sort()
    .map((path) => modules[path].slots?.[name])
    .filter((c): c is ComponentType => !!c)
  return (
    <>
      {components.map((Component, i) => <Component key={i} />)}
    </>
  )
}
