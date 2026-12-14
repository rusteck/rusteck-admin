import { useQueryClient } from '@tanstack/react-query'
import { ChevronRight, ChevronsUpDown, Hexagon, LogOut, Moon, Sun, UserRound } from 'lucide-react'
import { useTheme } from '@/lib/theme'
import { Fragment, useMemo, useState } from 'react'
import { Link, Outlet, useLocation, useNavigate } from 'react-router'
import { Avatar, AvatarFallback, AvatarImage } from '@/components/ui/avatar'
import {
  Breadcrumb, BreadcrumbItem, BreadcrumbList, BreadcrumbPage, BreadcrumbSeparator,
} from '@/components/ui/breadcrumb'
import { Button } from '@/components/ui/button'
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from '@/components/ui/collapsible'
import {
  DropdownMenu, DropdownMenuContent, DropdownMenuGroup, DropdownMenuItem, DropdownMenuLabel, DropdownMenuSeparator,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu'
import { Separator } from '@/components/ui/separator'
import {
  Sidebar, SidebarContent, SidebarFooter, SidebarGroup, SidebarHeader, SidebarInset, SidebarMenu, SidebarMenuButton,
  SidebarMenuItem, SidebarMenuSub, SidebarMenuSubButton, SidebarMenuSubItem, SidebarProvider, SidebarRail,
  SidebarTrigger,
} from '@/components/ui/sidebar'
import { MenuIcon } from '@/lib/icons'
import { useMe, useMyMenus } from '@/lib/queries'
import type { MenuNode } from '@/lib/types'
import { useAuth } from '@/stores/auth'

function visible(nodes: MenuNode[]) {
  return nodes.filter((n) => !n.hidden)
}

function NavItem({ node, pathname }: { node: MenuNode; pathname: string }) {
  const children = visible(node.children)
  if (children.length === 0) {
    return (
      <SidebarMenuItem>
        <SidebarMenuButton isActive={pathname === node.path} tooltip={node.title} render={<Link to={node.path} />}>
          <MenuIcon name={node.icon} />
          <span>{node.title}</span>
        </SidebarMenuButton>
      </SidebarMenuItem>
    )
  }
  return <NavGroup node={node} items={children} pathname={pathname} />
}

function NavGroup({ node, items, pathname }: { node: MenuNode; items: MenuNode[]; pathname: string }) {
  // Follows the current route until the user toggles it.
  const [toggled, setToggled] = useState<boolean | null>(null)
  const open = toggled ?? pathname.startsWith(`${node.path}/`)
  return (
    <Collapsible open={open} onOpenChange={setToggled} className="group/collapsible" render={<SidebarMenuItem />}>
      <CollapsibleTrigger render={<SidebarMenuButton tooltip={node.title} />}>
        <MenuIcon name={node.icon} />
        <span>{node.title}</span>
        <ChevronRight className="ml-auto transition-transform duration-200 group-data-[open]/collapsible:rotate-90" />
      </CollapsibleTrigger>
      <CollapsibleContent>
        <SidebarMenuSub>
          {items.map((child) => (
            <SidebarMenuSubItem key={child.id}>
              <SidebarMenuSubButton isActive={pathname === child.path} render={<Link to={child.path} />}>
                <MenuIcon name={child.icon} />
                <span>{child.title}</span>
              </SidebarMenuSubButton>
            </SidebarMenuSubItem>
          ))}
        </SidebarMenuSub>
      </CollapsibleContent>
    </Collapsible>
  )
}

function UserMenu() {
  const { data: me } = useMe()
  const logout = useAuth((s) => s.logout)
  const queryClient = useQueryClient()
  const navigate = useNavigate()
  const name = me?.nickname || me?.username || ''
  return (
    <DropdownMenu>
      <DropdownMenuTrigger render={<SidebarMenuButton size="lg" />}>
        <Avatar className="size-8 rounded-lg">
          {me?.avatar && <AvatarImage src={me.avatar} alt={name} />}
          <AvatarFallback className="rounded-lg">{name.slice(0, 1).toUpperCase()}</AvatarFallback>
        </Avatar>
        <div className="grid flex-1 text-left text-sm leading-tight">
          <span className="truncate font-medium">{name}</span>
          <span className="truncate text-xs text-muted-foreground">{me?.roles.map((r) => r.name).join(', ')}</span>
        </div>
        <ChevronsUpDown className="ml-auto size-4" />
      </DropdownMenuTrigger>
      <DropdownMenuContent side="top" align="start" className="min-w-56">
        <DropdownMenuGroup>
          <DropdownMenuLabel>{me?.username}</DropdownMenuLabel>
        </DropdownMenuGroup>
        <DropdownMenuSeparator />
        <DropdownMenuItem onClick={() => navigate('/profile')}>
          <UserRound /> Profile
        </DropdownMenuItem>
        <DropdownMenuItem
          variant="destructive"
          onClick={() => {
            logout()
            queryClient.clear()
            navigate('/login', { replace: true })
          }}
        >
          <LogOut /> Log out
        </DropdownMenuItem>
      </DropdownMenuContent>
    </DropdownMenu>
  )
}

function ThemeToggle() {
  const { resolvedTheme, setTheme } = useTheme()
  return (
    <Button variant="ghost" size="icon" onClick={() => setTheme(resolvedTheme === 'dark' ? 'light' : 'dark')} aria-label="Toggle theme">
      {resolvedTheme === 'dark' ? <Sun /> : <Moon />}
    </Button>
  )
}

/** Titles of the menus leading to `pathname`, root first. */
function trail(nodes: MenuNode[], pathname: string): string[] {
  for (const n of nodes) {
    if (n.path === pathname) return [n.title]
    const sub = trail(n.children, pathname)
    if (sub.length) return [n.title, ...sub]
  }
  return []
}

export function AppLayout() {
  const { pathname } = useLocation()
  const { data: menus = [] } = useMyMenus()
  const crumbs = useMemo(() => trail(menus, pathname), [menus, pathname])

  return (
    <SidebarProvider>
      <Sidebar collapsible="icon">
        <SidebarHeader>
          <SidebarMenu>
            <SidebarMenuItem>
              <SidebarMenuButton size="lg" render={<Link to="/" />}>
                <div className="flex aspect-square size-8 items-center justify-center rounded-lg bg-primary text-primary-foreground">
                  <Hexagon className="size-4" />
                </div>
                <div className="grid flex-1 text-left text-sm leading-tight">
                  <span className="truncate font-semibold">rusteck</span>
                  <span className="truncate text-xs text-muted-foreground">Admin</span>
                </div>
              </SidebarMenuButton>
            </SidebarMenuItem>
          </SidebarMenu>
        </SidebarHeader>
        <SidebarContent>
          <SidebarGroup>
            <SidebarMenu>
              {visible(menus).map((node) => (
                <NavItem key={node.id} node={node} pathname={pathname} />
              ))}
            </SidebarMenu>
          </SidebarGroup>
        </SidebarContent>
        <SidebarFooter>
          <SidebarMenu>
            <SidebarMenuItem>
              <UserMenu />
            </SidebarMenuItem>
          </SidebarMenu>
        </SidebarFooter>
        <SidebarRail />
      </Sidebar>
      <SidebarInset className="min-w-0">
        <header className="flex h-14 shrink-0 items-center gap-2 border-b px-4">
          <SidebarTrigger className="-ml-1" />
          <Separator orientation="vertical" className="mr-2 data-[orientation=vertical]:h-4" />
          <Breadcrumb>
            <BreadcrumbList>
              {crumbs.map((c, i) => (
                <Fragment key={c}>
                  {i > 0 && <BreadcrumbSeparator />}
                  <BreadcrumbItem>
                    {i === crumbs.length - 1 ? <BreadcrumbPage>{c}</BreadcrumbPage> : <span>{c}</span>}
                  </BreadcrumbItem>
                </Fragment>
              ))}
            </BreadcrumbList>
          </Breadcrumb>
          <div className="ml-auto">
            <ThemeToggle />
          </div>
        </header>
        <main className="flex-1 p-4 md:p-6">
          <Outlet />
        </main>
      </SidebarInset>
    </SidebarProvider>
  )
}
