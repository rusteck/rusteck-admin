import { ChevronRight, ExternalLink, Hexagon } from 'lucide-react'
import { useState } from 'react'
import { Link, useLocation } from 'react-router'
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from '@/components/ui/collapsible'
import {
  DropdownMenu, DropdownMenuContent, DropdownMenuGroup, DropdownMenuItem, DropdownMenuLabel, DropdownMenuSub, DropdownMenuSubContent,
  DropdownMenuSubTrigger, DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu'
import {
  Sidebar, SidebarContent, SidebarFooter, SidebarGroup, SidebarHeader, SidebarMenu, SidebarMenuButton,
  SidebarMenuItem, SidebarMenuSkeleton, SidebarMenuSub, SidebarMenuSubButton, SidebarMenuSubItem, SidebarRail, useSidebar,
} from '@/components/ui/sidebar'
import { menuTitle, useT } from '@/i18n'
import { useSite } from '@/lib/site'
import { MenuIcon } from '@/lib/icons'
import { isExternal, menuHref, useMyMenus } from '@/lib/queries'
import { activeRoot, holdsPath, menuLink, visible } from '@/lib/menus'
import type { MenuNode } from '@/lib/types'
import { useSettings } from '@/stores/settings'
import { cn } from '@/lib/utils'

/**
 * Classes for what a collapsed (icon-only) sidebar hides: labels, chevrons, external marks. They
 * stay on one line and fade out instead of wrapping while the width animates, and keep their text
 * for screen readers (the tooltip or flyout shows it to everyone else).
 */
const LABEL = 'min-w-0 flex-1 truncate whitespace-nowrap transition-opacity duration-200 ease-linear group-data-[collapsible=icon]:opacity-0'
const TRAILING = 'shrink-0 transition-opacity duration-200 ease-linear group-data-[collapsible=icon]:opacity-0'

function ExternalMark({ node }: { node: MenuNode }) {
  return isExternal(node) ? <ExternalLink className={cn('ml-auto size-3.5! opacity-50', TRAILING)} /> : null
}

/** A collapsed sidebar shows icons only: groups then open a flyout instead of folding out in place. */
function useIconOnly() {
  const { state, isMobile } = useSidebar()
  return state === 'collapsed' && !isMobile
}

function NavItem({ node, pathname }: { node: MenuNode; pathname: string }) {
  const t = useT()
  const iconOnly = useIconOnly()
  const children = visible(node.children)
  const title = menuTitle(t, node.title)
  if (children.length === 0) {
    return (
      <SidebarMenuItem>
        <SidebarMenuButton isActive={pathname === node.path} tooltip={title} render={menuLink(node)}>
          <MenuIcon name={node.icon} title={title} />
          <span className={LABEL}>{title}</span>
          <ExternalMark node={node} />
        </SidebarMenuButton>
      </SidebarMenuItem>
    )
  }
  return iconOnly
    ? <NavFlyout node={node} items={children} pathname={pathname} />
    : <NavGroup node={node} items={children} pathname={pathname} />
}

function NavGroup({ node, items, pathname }: { node: MenuNode; items: MenuNode[]; pathname: string }) {
  const t = useT()
  // A manual toggle holds until the user navigates; entering the group re-opens it.
  const [toggled, setToggled] = useState<{ open: boolean; at: string } | null>(null)
  // By the pages it holds: a group's own path need not prefix them (Users sits under Organization).
  const active = holdsPath(node, pathname)
  const open = active && toggled?.at !== pathname ? true : (toggled?.open ?? active)
  const title = menuTitle(t, node.title)
  return (
    <Collapsible open={open} onOpenChange={(o) => setToggled({ open: o, at: pathname })} className="group/collapsible" render={<SidebarMenuItem />}>
      <CollapsibleTrigger render={<SidebarMenuButton isActive={active && !open} />}>
        <MenuIcon name={node.icon} title={title} />
        <span className={LABEL}>{title}</span>
        <ChevronRight className={cn('ml-auto transition-[transform,opacity] duration-200 group-data-[open]/collapsible:rotate-90', TRAILING)} />
      </CollapsibleTrigger>
      <CollapsibleContent>
        <SidebarMenuSub>
          {items.map((child) => {
            const childTitle = menuTitle(t, child.title)
            return (
              <SidebarMenuSubItem key={child.id}>
                <SidebarMenuSubButton isActive={pathname === child.path} render={menuLink(child)}>
                  <MenuIcon name={child.icon} title={childTitle} />
                  <span>{childTitle}</span>
                  <ExternalMark node={child} />
                </SidebarMenuSubButton>
              </SidebarMenuSubItem>
            )
          })}
        </SidebarMenuSub>
      </CollapsibleContent>
    </Collapsible>
  )
}

/** A group's pages in a menu beside it; nested groups open further submenus. */
function FlyoutItems({ items, pathname }: { items: MenuNode[]; pathname: string }) {
  const t = useT()
  return items.map((child) => {
    const title = menuTitle(t, child.title)
    const nested = visible(child.children)
    if (nested.length) {
      return (
        <DropdownMenuSub key={child.id}>
          <DropdownMenuSubTrigger className={cn('gap-2 px-2 py-1.5', holdsPath(child, pathname) && 'font-medium text-primary')}>
            <MenuIcon name={child.icon} title={title} />
            <span className="truncate">{title}</span>
          </DropdownMenuSubTrigger>
          <DropdownMenuSubContent className="min-w-44">
            <FlyoutItems items={nested} pathname={pathname} />
          </DropdownMenuSubContent>
        </DropdownMenuSub>
      )
    }
    const current = pathname === child.path
    return (
      <DropdownMenuItem
        key={child.id}
        render={menuLink(child)}
        aria-current={current ? 'page' : undefined}
        className={cn('gap-2 px-2 py-1.5', current && 'bg-accent font-medium text-accent-foreground')}
      >
        <MenuIcon name={child.icon} title={title} />
        <span className="truncate">{title}</span>
        {isExternal(child) && <ExternalLink className="ml-auto size-3.5! opacity-50" />}
      </DropdownMenuItem>
    )
  })
}

/** A group in the collapsed sidebar: its icon, and its pages in a flyout on hover or click. */
function NavFlyout({ node, items, pathname }: { node: MenuNode; items: MenuNode[]; pathname: string }) {
  const t = useT()
  const title = menuTitle(t, node.title)
  return (
    <SidebarMenuItem>
      <DropdownMenu>
        <DropdownMenuTrigger openOnHover delay={80} closeDelay={150} aria-label={title} render={<SidebarMenuButton isActive={holdsPath(node, pathname)} />}>
          <MenuIcon name={node.icon} title={title} />
          <span className={LABEL}>{title}</span>
        </DropdownMenuTrigger>
        <DropdownMenuContent side="right" align="start" sideOffset={10} className="w-auto min-w-44">
          <DropdownMenuGroup>
            <DropdownMenuLabel className="px-2 py-1.5">{title}</DropdownMenuLabel>
            <FlyoutItems items={items} pathname={pathname} />
          </DropdownMenuGroup>
        </DropdownMenuContent>
      </DropdownMenu>
    </SidebarMenuItem>
  )
}

/** Mark and site name, for the header when there is no sidebar. */
export function SiteLogo({ className }: { className?: string }) {
  const site = useSite()
  return (
    <Link to="/" className={cn('flex min-w-0 shrink-0 items-center gap-2 rounded-lg pr-2 outline-none focus-visible:ring-2 focus-visible:ring-ring/50', className)}>
      <span className="flex size-8 shrink-0 items-center justify-center rounded-lg bg-primary text-primary-foreground">
        <Hexagon className="size-4" />
      </span>
      <span className="max-w-40 truncate text-base font-bold">{site.name}</span>
    </Link>
  )
}

function SidebarLogo() {
  const site = useSite()
  const t = useT()
  return (
    <SidebarHeader>
      <SidebarMenu>
        <SidebarMenuItem>
          {/* Collapsed: the mark alone, centred in the icon column. */}
          <SidebarMenuButton size="lg" tooltip={site.name} render={<Link to="/" />} className="group-data-[collapsible=icon]:p-1.5!">
            <div className="flex aspect-square size-9 shrink-0 items-center justify-center rounded-lg bg-primary text-primary-foreground">
              <Hexagon className="size-5" />
            </div>
            <div className={cn('grid gap-0.5 text-left leading-tight', LABEL)}>
              <span className="truncate text-lg font-bold">{site.name}</span>
              <span className="truncate text-xs text-muted-foreground">{t.auth.title}</span>
            </div>
          </SidebarMenuButton>
        </SidebarMenuItem>
      </SidebarMenu>
    </SidebarHeader>
  )
}

function NavTree({ nodes, loading, pathname }: { nodes: MenuNode[]; loading: boolean; pathname: string }) {
  return (
    <SidebarGroup>
      {/* Remounted once the menus arrive, so they fade in where the placeholders were. */}
      <SidebarMenu key={loading ? 'loading' : 'ready'} className={loading ? undefined : 'reveal'}>
        {loading && Array.from({ length: 5 }, (_, i) => <SidebarMenuSkeleton key={i} showIcon />)}
        {visible(nodes).map((node) => (
          <NavItem key={node.id} node={node} pathname={pathname} />
        ))}
      </SidebarMenu>
    </SidebarGroup>
  )
}

function useSidebarLook() {
  const variant = useSettings((s) => s.sidebarVariant)
  const inverted = useSettings((s) => s.sidebarInverted)
  // `dark` on the sidebar alone swaps its colors (index.css scopes the theme variables by class);
  // the text color is set again here, since the outer element resolved it with the light ones.
  return { variant, className: inverted ? 'dark text-sidebar-foreground' : undefined }
}

function VersionFooter() {
  return (
    <SidebarFooter className="px-4 text-xs text-muted-foreground group-data-[collapsible=icon]:hidden">
      rusteck v{__APP_VERSION__}
    </SidebarFooter>
  )
}

/**
 * The menu tree. In top-mix mode `root` limits it to one top-level menu's pages (the header
 * lists the top-level menus); on phones it is always the whole tree, in a drawer.
 */
export function AppSidebar({ root }: { root?: MenuNode | null }) {
  const { pathname } = useLocation()
  const { data: menus = [], isLoading } = useMyMenus()
  const look = useSidebarLook()
  const nodes = root === undefined ? menus : root ? (visible(root.children).length ? root.children : [root]) : []
  // On phones the sidebar is a drawer over the page: reaching a page closes it, so the page shows.
  const { openMobile, setOpenMobile } = useSidebar()
  const [seen, setSeen] = useState(pathname)
  if (seen !== pathname) {
    setSeen(pathname)
    if (openMobile) setOpenMobile(false)
  }
  return (
    <Sidebar collapsible="icon" {...look}>
      <SidebarLogo />
      <SidebarContent>
        <NavTree nodes={nodes} loading={isLoading} pathname={pathname} />
      </SidebarContent>
      <VersionFooter />
      <SidebarRail />
    </Sidebar>
  )
}

/** Mix mode: top-level menus in a narrow column, the chosen one's pages beside it. */
export function MixSidebar() {
  const t = useT()
  const { pathname } = useLocation()
  const { data: menus = [], isLoading } = useMyMenus()
  const look = useSidebarLook()
  const roots = visible(menus)
  const active = activeRoot(roots, pathname)
  // A pick holds until the user navigates; then the menu of the page they reached takes over.
  const [picked, setPicked] = useState<{ id: number; at: string } | null>(null)
  const chosen = roots.find((r) => r.id === (picked?.at === pathname ? picked.id : active?.id)) ?? roots[0]
  const site = useSite()
  const iconOnly = useIconOnly()
  return (
    <Sidebar collapsible="icon" {...look}>
      <div className="flex h-full min-h-0">
        <nav aria-label={t.layout.menu} className="flex w-(--sidebar-width-icon) shrink-0 flex-col items-center gap-1 overflow-y-auto border-r border-sidebar-border py-3 [scrollbar-width:none]">
          <Link to="/" aria-label={site.name} className="mb-2 flex size-9 items-center justify-center rounded-lg bg-primary text-primary-foreground">
            <Hexagon className="size-5" />
          </Link>
          {isLoading && Array.from({ length: 5 }, (_, i) => <div key={i} className="skeleton-in size-14 rounded-lg bg-sidebar-accent" />)}
          {roots.map((root) => {
            const title = menuTitle(t, root.title)
            const isLeaf = visible(root.children).length === 0
            const cls = cn(
              'flex w-[4.5rem] shrink-0 flex-col items-center gap-1 rounded-lg px-0.5 py-2 text-[11px] leading-tight text-sidebar-foreground/80 transition-colors outline-none hover:bg-sidebar-accent hover:text-sidebar-accent-foreground focus-visible:ring-2 focus-visible:ring-sidebar-ring',
              (root.id === chosen?.id || root.id === active?.id) && 'bg-sidebar-accent font-medium text-sidebar-accent-foreground',
              root.id === active?.id && '[&_svg]:text-sidebar-primary',
            )
            const body = (
              <>
                <MenuIcon name={root.icon} title={title} className="size-5" />
                <span className="line-clamp-2 w-full text-center break-words hyphens-auto">{title}</span>
              </>
            )
            if (isLeaf) {
              return isExternal(root)
                ? <a key={root.id} href={root.link!} target="_blank" rel="noreferrer" title={title} className={cls}>{body}</a>
                : <Link key={root.id} to={menuHref(root)} title={title} className={cls} onClick={() => setPicked(null)}>{body}</Link>
            }
            if (iconOnly) {
              // Collapsed: the group's pages open beside the rail, as in the vertical layout.
              return (
                <DropdownMenu key={root.id}>
                  <DropdownMenuTrigger openOnHover delay={80} closeDelay={150} aria-label={title} className={cls}>
                    {body}
                  </DropdownMenuTrigger>
                  <DropdownMenuContent side="right" align="start" sideOffset={10} className="w-auto min-w-44">
                    <DropdownMenuGroup>
                      <DropdownMenuLabel className="px-2 py-1.5">{title}</DropdownMenuLabel>
                      <FlyoutItems items={visible(root.children)} pathname={pathname} />
                    </DropdownMenuGroup>
                  </DropdownMenuContent>
                </DropdownMenu>
              )
            }
            return (
              <button key={root.id} type="button" title={title} className={cls} aria-expanded={root.id === chosen?.id} onClick={() => setPicked({ id: root.id, at: pathname })}>
                {body}
              </button>
            )
          })}
        </nav>
        <div className="flex min-w-0 flex-1 flex-col group-data-[collapsible=icon]:hidden">
          <div className="flex h-16 shrink-0 items-center px-4 text-base font-semibold">
            <span className="truncate">{chosen ? menuTitle(t, chosen.title) : site.name}</span>
          </div>
          <SidebarContent>
            {chosen && <NavTree nodes={visible(chosen.children).length ? chosen.children : [chosen]} loading={false} pathname={pathname} />}
          </SidebarContent>
          <VersionFooter />
        </div>
      </div>
      <SidebarRail />
    </Sidebar>
  )
}
