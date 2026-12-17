import { ChevronRight, ExternalLink, Hexagon } from 'lucide-react'
import { useState } from 'react'
import { Link, useLocation } from 'react-router'
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from '@/components/ui/collapsible'
import {
  Sidebar, SidebarContent, SidebarFooter, SidebarGroup, SidebarHeader, SidebarMenu, SidebarMenuButton,
  SidebarMenuItem, SidebarMenuSkeleton, SidebarMenuSub, SidebarMenuSubButton, SidebarMenuSubItem, SidebarRail,
} from '@/components/ui/sidebar'
import { menuTitle, useT } from '@/i18n'
import { useSite } from '@/lib/site'
import { MenuIcon } from '@/lib/icons'
import { isExternal, menuHref, useMyMenus } from '@/lib/queries'
import type { MenuNode } from '@/lib/types'
import { useSettings } from '@/stores/settings'

const visible = (nodes: MenuNode[]) => nodes.filter((n) => !n.hidden)

/** In-app route, or a new browser tab for external links. */
function menuLink(node: MenuNode) {
  return isExternal(node) ? <a href={node.link!} target="_blank" rel="noreferrer" /> : <Link to={menuHref(node)} />
}

function ExternalMark({ node }: { node: MenuNode }) {
  return isExternal(node) ? <ExternalLink className="ml-auto size-3.5! opacity-50" /> : null
}

function NavItem({ node, pathname }: { node: MenuNode; pathname: string }) {
  const t = useT()
  const children = visible(node.children)
  const title = menuTitle(t, node.title)
  if (children.length === 0) {
    return (
      <SidebarMenuItem>
        <SidebarMenuButton isActive={pathname === node.path} tooltip={title} render={menuLink(node)}>
          <MenuIcon name={node.icon} />
          <span>{title}</span>
          <ExternalMark node={node} />
        </SidebarMenuButton>
      </SidebarMenuItem>
    )
  }
  return <NavGroup node={node} items={children} pathname={pathname} />
}

function NavGroup({ node, items, pathname }: { node: MenuNode; items: MenuNode[]; pathname: string }) {
  const t = useT()
  // A manual toggle holds until the user navigates; entering the group re-opens it.
  const [toggled, setToggled] = useState<{ open: boolean; at: string } | null>(null)
  // By the pages it holds: a group's own path need not prefix them (Users sits under Organization).
  const active = items.some((c) => !!c.path && (pathname === c.path || pathname.startsWith(`${c.path}/`)))
  const open = active && toggled?.at !== pathname ? true : (toggled?.open ?? active)
  const title = menuTitle(t, node.title)
  return (
    <Collapsible open={open} onOpenChange={(o) => setToggled({ open: o, at: pathname })} className="group/collapsible" render={<SidebarMenuItem />}>
      <CollapsibleTrigger render={<SidebarMenuButton tooltip={title} isActive={active && !open} />}>
        <MenuIcon name={node.icon} />
        <span>{title}</span>
        <ChevronRight className="ml-auto transition-transform duration-200 group-data-[open]/collapsible:rotate-90" />
      </CollapsibleTrigger>
      <CollapsibleContent>
        <SidebarMenuSub>
          {items.map((child) => (
            <SidebarMenuSubItem key={child.id}>
              <SidebarMenuSubButton isActive={pathname === child.path} render={menuLink(child)}>
                <MenuIcon name={child.icon} />
                <span>{menuTitle(t, child.title)}</span>
                <ExternalMark node={child} />
              </SidebarMenuSubButton>
            </SidebarMenuSubItem>
          ))}
        </SidebarMenuSub>
      </CollapsibleContent>
    </Collapsible>
  )
}

export function AppSidebar() {
  const site = useSite()
  const t = useT()
  const { pathname } = useLocation()
  const { data: menus, isLoading } = useMyMenus()
  const variant = useSettings((s) => s.sidebarVariant)
  return (
    <Sidebar collapsible="icon" variant={variant}>
      <SidebarHeader>
        <SidebarMenu>
          <SidebarMenuItem>
            <SidebarMenuButton size="lg" render={<Link to="/" />}>
              <div className="flex aspect-square size-9 items-center justify-center rounded-lg bg-primary text-primary-foreground">
                <Hexagon className="size-5" />
              </div>
              <div className="grid flex-1 gap-0.5 text-left leading-tight">
                <span className="truncate text-lg font-bold">{site.name}</span>
                <span className="truncate text-xs text-muted-foreground">{t.auth.title}</span>
              </div>
            </SidebarMenuButton>
          </SidebarMenuItem>
        </SidebarMenu>
      </SidebarHeader>
      <SidebarContent>
        <SidebarGroup>
          {/* Remounted once the menus arrive, so they fade in where the placeholders were. */}
          <SidebarMenu key={isLoading ? 'loading' : 'ready'} className={isLoading ? undefined : 'reveal'}>
            {isLoading && Array.from({ length: 5 }, (_, i) => <SidebarMenuSkeleton key={i} showIcon />)}
            {visible(menus ?? []).map((node) => (
              <NavItem key={node.id} node={node} pathname={pathname} />
            ))}
          </SidebarMenu>
        </SidebarGroup>
      </SidebarContent>
      <SidebarFooter className="px-4 text-xs text-muted-foreground group-data-[collapsible=icon]:hidden">
        rusteck v{__APP_VERSION__}
      </SidebarFooter>
      <SidebarRail />
    </Sidebar>
  )
}
