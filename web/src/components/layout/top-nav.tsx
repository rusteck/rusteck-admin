import { ChevronDown, Ellipsis } from 'lucide-react'
import { useLayoutEffect, useRef, useState } from 'react'
import { Link, useLocation, useNavigate } from 'react-router'
import { buttonVariants } from '@/components/ui/button'
import {
  DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuSub, DropdownMenuSubContent, DropdownMenuSubTrigger,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu'
import { menuTitle, useT } from '@/i18n'
import { MenuIcon } from '@/lib/icons'
import { isExternal, menuHref, useMyMenus } from '@/lib/queries'
import type { MenuNode } from '@/lib/types'
import { cn } from '@/lib/utils'
import { activeRoot, firstPage, visible } from '@/lib/menus'

const itemClass = (active: boolean) =>
  cn(
    buttonVariants({ variant: 'ghost' }),
    'h-9 gap-1.5 px-3 font-normal text-muted-foreground hover:text-foreground',
    active && 'bg-accent font-medium text-foreground [&>svg:first-child]:text-primary',
  )

function useOpen() {
  const navigate = useNavigate()
  return (node: MenuNode) => {
    if (isExternal(node)) window.open(node.link!, '_blank', 'noreferrer')
    else navigate(menuHref(node))
  }
}

function MenuEntries({ nodes, pathname }: { nodes: MenuNode[]; pathname: string }) {
  const t = useT()
  const open = useOpen()
  return visible(nodes).map((node) => {
    const children = visible(node.children)
    if (children.length) {
      return (
        <DropdownMenuSub key={node.id}>
          <DropdownMenuSubTrigger>
            <MenuIcon name={node.icon} /> {menuTitle(t, node.title)}
          </DropdownMenuSubTrigger>
          <DropdownMenuSubContent className="min-w-44">
            <MenuEntries nodes={children} pathname={pathname} />
          </DropdownMenuSubContent>
        </DropdownMenuSub>
      )
    }
    return (
      <DropdownMenuItem key={node.id} onClick={() => open(node)} className={cn(node.path === pathname && 'bg-accent/60 font-medium')}>
        <MenuIcon name={node.icon} /> {menuTitle(t, node.title)}
      </DropdownMenuItem>
    )
  })
}

/**
 * How many items fit in `nav`, leaving room for a "more" button when some don't.
 * Widths come from an invisible copy of the row (`measure`), so hidden items still count;
 * `signature` changes when the labels do (menus loaded, language switched).
 */
function useFitting(nav: React.RefObject<HTMLElement | null>, measure: React.RefObject<HTMLElement | null>, signature: string) {
  const [fit, setFit] = useState(Infinity)
  useLayoutEffect(() => {
    const el = nav.current
    if (!el) return
    const update = () => {
      const widths = [...(measure.current?.children ?? [])].map((c) => (c as HTMLElement).offsetWidth + 2)
      const more = widths.pop() ?? 0
      const room = el.clientWidth
      let used = 0
      let n = 0
      for (const w of widths) {
        if (used + w > room) break
        used += w
        n++
      }
      if (n < widths.length) {
        while (n > 0 && used + more > room) used -= widths[--n]
      }
      setFit(n)
    }
    update()
    const ro = new ResizeObserver(update)
    ro.observe(el)
    return () => ro.disconnect()
  }, [nav, measure, signature])
  return fit
}

/**
 * Menus in the header. `full` (horizontal mode) opens groups as dropdowns; otherwise (top-mix)
 * only the top level shows, a group leads to its first page and the sidebar lists the rest.
 */
export function TopNav({ full, className }: { full: boolean; className?: string }) {
  const t = useT()
  const { pathname } = useLocation()
  const { data: menus = [] } = useMyMenus()
  const roots = visible(menus)
  const active = activeRoot(roots, pathname)
  const open = useOpen()
  const nav = useRef<HTMLElement>(null)
  const measure = useRef<HTMLDivElement>(null)
  const items = roots.map((root) => {
    const title = menuTitle(t, root.title)
    const isActive = root.id === active?.id
    const hasChildren = visible(root.children).length > 0
    if (full && hasChildren) {
      return (
        <DropdownMenu key={root.id}>
          <DropdownMenuTrigger className={itemClass(isActive)}>
            <MenuIcon name={root.icon} /> {title} <ChevronDown className="size-3.5! opacity-60" />
          </DropdownMenuTrigger>
          <DropdownMenuContent align="start" className="min-w-44">
            <MenuEntries nodes={root.children} pathname={pathname} />
          </DropdownMenuContent>
        </DropdownMenu>
      )
    }
    const target = hasChildren ? firstPage(root) : root
    if (!target) return null
    return isExternal(target)
      ? <a key={root.id} href={target.link!} target="_blank" rel="noreferrer" className={itemClass(false)}><MenuIcon name={root.icon} /> {title}</a>
      : <Link key={root.id} to={menuHref(target)} className={itemClass(isActive)} aria-current={isActive ? 'page' : undefined}><MenuIcon name={root.icon} /> {title}</Link>
  })
  const fit = useFitting(nav, measure, `${full}:${roots.map((r) => menuTitle(t, r.title)).join('|')}`)
  const rest = roots.slice(fit)
  const moreTrigger = (
    <>
      <Ellipsis /> {t.layout.more}
    </>
  )
  return (
    <nav ref={nav} aria-label={t.layout.menu} className={cn('relative flex min-w-0 flex-1 items-center gap-0.5 overflow-hidden', className)}>
      {/* Invisible copy of the row, for measuring. */}
      <div ref={measure} aria-hidden inert className="pointer-events-none invisible absolute flex gap-0.5">
        {roots.map((root) => (
          <span key={root.id} className={itemClass(false)}>
            <MenuIcon name={root.icon} /> {menuTitle(t, root.title)} {full && visible(root.children).length > 0 && <ChevronDown className="size-3.5!" />}
          </span>
        ))}
        <span className={itemClass(false)}>{moreTrigger}</span>
      </div>
      {items.slice(0, fit)}
      {rest.length > 0 && (
        <DropdownMenu>
          <DropdownMenuTrigger className={itemClass(rest.some((r) => r.id === active?.id))}>{moreTrigger}</DropdownMenuTrigger>
          <DropdownMenuContent align="end" className="min-w-44">
            {full ? <MenuEntries nodes={rest} pathname={pathname} /> : rest.map((root) => {
              const target = firstPage(root)
              return target && (
                <DropdownMenuItem key={root.id} onClick={() => open(target)} className={cn(root.id === active?.id && 'bg-accent/60 font-medium')}>
                  <MenuIcon name={root.icon} /> {menuTitle(t, root.title)}
                </DropdownMenuItem>
              )
            })}
          </DropdownMenuContent>
        </DropdownMenu>
      )}
    </nav>
  )
}
