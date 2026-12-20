import { Search } from 'lucide-react'
import { useEffect, useMemo, useState } from 'react'
import { useNavigate } from 'react-router'
import { Button } from '@/components/ui/button'
import {
  Command, CommandDialog, CommandEmpty, CommandGroup, CommandInput, CommandItem, CommandList,
} from '@/components/ui/command'
import { Kbd } from '@/components/ui/kbd'
import { menuTitle, useT } from '@/i18n'
import { MenuIcon } from '@/lib/icons'
import { modKey } from '@/lib/platform'
import { isExternal, isPage, menuHref, useMyMenus } from '@/lib/queries'
import type { MenuNode } from '@/lib/types'

/** Pages reachable by the user, with their parent titles for grouping. */
function pages(nodes: MenuNode[], parent = ''): { node: MenuNode; group: string }[] {
  return nodes.flatMap((n) => [
    ...(isPage(n) || isExternal(n) ? [{ node: n, group: parent }] : []),
    ...pages(n.children, n.title),
  ])
}

/** ⌘K / Ctrl+K page search. */
export function CommandSearch() {
  const t = useT()
  const [open, setOpen] = useState(false)
  const navigate = useNavigate()
  const { data: menus = [] } = useMyMenus()
  const groups = useMemo(() => {
    const map = new Map<string, MenuNode[]>()
    for (const { node, group } of pages(menus)) map.set(group, [...(map.get(group) ?? []), node])
    return [...map.entries()]
  }, [menus])

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key.toLowerCase() === 'k' && (e.metaKey || e.ctrlKey)) {
        e.preventDefault()
        setOpen((o) => !o)
      }
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [])

  return (
    <>
      <Button variant="outline" size="sm" className="hidden w-40 justify-start text-muted-foreground md:flex xl:w-52" onClick={() => setOpen(true)}>
        <Search />
        <span className="flex-1 text-left">{t.layout.searchMenus}</span>
        <Kbd>{modKey('K')}</Kbd>
      </Button>
      <Button variant="ghost" size="icon" className="md:hidden" onClick={() => setOpen(true)} aria-label={t.layout.searchMenus}>
        <Search />
      </Button>
      <CommandDialog open={open} onOpenChange={setOpen} title={t.layout.searchMenus} description={t.layout.searchPlaceholder}>
        <Command>
        <CommandInput placeholder={t.layout.searchPlaceholder} />
        <CommandList>
          <CommandEmpty>{t.layout.noResults}</CommandEmpty>
          {groups.map(([group, items]) => (
            <CommandGroup key={group || '_'} heading={group ? menuTitle(t, group) : undefined}>
              {items.map((m) => (
                <CommandItem
                  key={m.id}
                  value={`${menuTitle(t, m.title)} ${m.title} ${m.path}`}
                  onSelect={() => {
                    setOpen(false)
                    if (isExternal(m)) window.open(m.link!, '_blank', 'noreferrer')
                    else navigate(menuHref(m))
                  }}
                >
                  <MenuIcon name={m.icon} />
                  {menuTitle(t, m.title)}
                  <span className="ml-auto font-mono text-xs text-muted-foreground">{m.path}</span>
                </CommandItem>
              ))}
            </CommandGroup>
          ))}
        </CommandList>
        </Command>
      </CommandDialog>
    </>
  )
}
