import { useQueryClient } from '@tanstack/react-query'
import { Check, Languages, Lock, LogOut, Maximize, Minimize, Moon, Sun, UserRound, UsersRound } from 'lucide-react'
import { Fragment, useEffect, useMemo, useState } from 'react'
import { useLocation, useNavigate } from 'react-router'
import { Avatar, AvatarFallback, AvatarImage } from '@/components/ui/avatar'
import { Breadcrumb, BreadcrumbItem, BreadcrumbList, BreadcrumbPage, BreadcrumbSeparator } from '@/components/ui/breadcrumb'
import { Button } from '@/components/ui/button'
import {
  DropdownMenu, DropdownMenuContent, DropdownMenuGroup, DropdownMenuItem, DropdownMenuLabel, DropdownMenuRadioGroup,
  DropdownMenuRadioItem, DropdownMenuSeparator, DropdownMenuShortcut, DropdownMenuSub, DropdownMenuSubContent, DropdownMenuSubTrigger,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu'
import { Separator } from '@/components/ui/separator'
import { SidebarTrigger } from '@/components/ui/sidebar'
import { fmt, LOCALES, type Locale, menuTitle, useLocale, useT } from '@/i18n'
import { errorMessage, useMe, useMyMenus } from '@/lib/queries'
import { toast } from 'sonner'
import { api } from '@/lib/api'
import { useAppActions, useSignOut } from '@/lib/app-actions'
import { shortcutLabel } from '@/lib/shortcuts'
import { useTheme } from '@/lib/theme'
import { centerOf } from '@/lib/theme-transition'
import type { MenuNode } from '@/lib/types'
import { useLock } from '@/stores/lock'
import { useSettings } from '@/stores/settings'
import { clearTabs } from '@/stores/tabs'
import { CommandSearch } from './command-search'
import { NotificationBell } from './notification-bell'
import { ProgressBar } from './progress-bar'
import { SettingsSheet } from './settings-sheet'
import { SiteLogo } from './app-sidebar'
import { TopNav } from './top-nav'
import { cn } from '@/lib/utils'

/** Titles of the menus leading to `pathname`, root first. */
function trail(nodes: MenuNode[], pathname: string): string[] {
  for (const n of nodes) {
    if (n.path === pathname) return [n.title]
    const sub = trail(n.children, pathname)
    if (sub.length) return [n.title, ...sub]
  }
  return []
}

function Crumbs() {
  const t = useT()
  const { pathname } = useLocation()
  const { data: menus = [] } = useMyMenus()
  const crumbs = useMemo(() => trail(menus, pathname), [menus, pathname])
  return (
    <Breadcrumb className="hidden min-w-0 overflow-hidden sm:block [&_li]:min-w-0 [&_li]:whitespace-nowrap [&_ol]:flex-nowrap [&_span]:truncate">
      <BreadcrumbList>
        {crumbs.map((c, i) => (
          <Fragment key={c}>
            {i > 0 && <BreadcrumbSeparator className="hidden lg:flex" />}
            <BreadcrumbItem className={i < crumbs.length - 1 ? 'hidden lg:inline-flex' : undefined}>
              {i === crumbs.length - 1 ? <BreadcrumbPage>{menuTitle(t, c)}</BreadcrumbPage> : <span>{menuTitle(t, c)}</span>}
            </BreadcrumbItem>
          </Fragment>
        ))}
      </BreadcrumbList>
    </Breadcrumb>
  )
}

function FullscreenButton() {
  const t = useT()
  const [full, setFull] = useState(!!document.fullscreenElement)
  useEffect(() => {
    const onChange = () => setFull(!!document.fullscreenElement)
    document.addEventListener('fullscreenchange', onChange)
    return () => document.removeEventListener('fullscreenchange', onChange)
  }, [])
  const label = full ? t.layout.exitFullscreen : t.layout.fullscreen
  return (
    <Button
      variant="ghost"
      size="icon"
      className="hidden sm:inline-flex"
      aria-label={label}
      title={label}
      onClick={() => (full ? document.exitFullscreen() : document.documentElement.requestFullscreen())}
    >
      {full ? <Minimize /> : <Maximize />}
    </Button>
  )
}

function LocaleMenu() {
  const t = useT()
  const { locale, setLocale } = useLocale()
  return (
    <DropdownMenu>
      <DropdownMenuTrigger render={<Button variant="ghost" size="icon" aria-label={t.layout.language} title={t.layout.language} />}>
        <Languages />
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end">
        {(Object.keys(LOCALES) as Locale[]).map((l) => (
          <DropdownMenuItem key={l} onClick={() => setLocale(l)}>
            {LOCALES[l]}
            {l === locale && <Check className="ml-auto" />}
          </DropdownMenuItem>
        ))}
      </DropdownMenuContent>
    </DropdownMenu>
  )
}

function ThemeToggle() {
  const t = useT()
  const { resolvedTheme } = useTheme()
  const { toggleTheme } = useAppActions()
  const label = `${t.layout.toggleTheme} (${shortcutLabel('theme')})`
  return (
    <Button
      variant="ghost"
      size="icon"
      data-theme-toggle
      title={label}
      aria-label={t.layout.toggleTheme}
      // The new theme grows from the click (from the button's centre when pressed with the keyboard).
      onClick={(e) => toggleTheme(...(e.detail ? [e.clientX, e.clientY] as const : centerOf(e.currentTarget)))}
    >
      {resolvedTheme === 'dark' ? <Sun /> : <Moon />}
    </Button>
  )
}

function LockButton() {
  const t = useT()
  const lock = useLock((s) => s.lock)
  const label = `${t.layout.lockScreen} (${shortcutLabel('lock')})`
  return (
    <Button variant="ghost" size="icon" className="hidden sm:inline-flex" title={label} aria-label={t.layout.lockScreen} onClick={lock}>
      <Lock />
    </Button>
  )
}

function UserMenu() {
  const t = useT()
  const { data: me } = useMe()
  const signOut = useSignOut()
  const lock = useLock((s) => s.lock)
  const queryClient = useQueryClient()
  const navigate = useNavigate()
  const name = me?.nickname || me?.username || ''
  const active = me?.roles.find((r) => r.id === me.active_role_id)
  const switchRole = async (value: string) => {
    const roleId = value === 'all' ? null : Number(value)
    try {
      await api.put('/auth/role', { role_id: roleId })
    } catch (e) {
      toast.error(errorMessage(e))
      return
    }
    // Menus, permissions and data all depend on the role: start from a clean slate.
    clearTabs()
    queryClient.clear()
    navigate('/', { replace: true })
    const role = me?.roles.find((r) => r.id === roleId)
    toast.success(fmt(t.auth.roleSwitched, { name: role?.name ?? t.auth.allRoles }))
  }
  return (
    <DropdownMenu>
      <DropdownMenuTrigger render={<Button variant="ghost" className="h-9 gap-2 px-1.5" />}>
        <Avatar className="size-7">
          {me?.avatar && <AvatarImage src={me.avatar} alt={name} />}
          <AvatarFallback className="bg-primary text-xs text-primary-foreground">{name.slice(0, 1).toUpperCase()}</AvatarFallback>
        </Avatar>
        <span className="hidden max-w-28 truncate text-sm font-medium lg:inline">{name}</span>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end" className="min-w-56">
        <DropdownMenuGroup>
          <DropdownMenuLabel className="grid">
            <span className="text-foreground">{name}</span>
            <span className="font-normal">{active ? active.name : me?.roles.map((r) => r.name).join(', ')}</span>
          </DropdownMenuLabel>
        </DropdownMenuGroup>
        <DropdownMenuSeparator />
        {me && me.roles.length > 1 && (
          <DropdownMenuSub>
            <DropdownMenuSubTrigger>
              <UsersRound /> {t.auth.switchRole}
              <span className="ml-auto max-w-24 truncate pl-3 text-xs text-muted-foreground">{active?.name ?? t.auth.allRoles}</span>
            </DropdownMenuSubTrigger>
            <DropdownMenuSubContent className="min-w-44">
              <DropdownMenuRadioGroup value={me.active_role_id === null ? 'all' : String(me.active_role_id)} onValueChange={switchRole}>
                <DropdownMenuRadioItem value="all" closeOnClick>{t.auth.allRoles}</DropdownMenuRadioItem>
                <DropdownMenuSeparator />
                {me.roles.map((r) => <DropdownMenuRadioItem key={r.id} value={String(r.id)} closeOnClick>{r.name}</DropdownMenuRadioItem>)}
              </DropdownMenuRadioGroup>
            </DropdownMenuSubContent>
          </DropdownMenuSub>
        )}
        <DropdownMenuItem onClick={() => navigate('/profile')}>
          <UserRound /> {t.auth.profile}
        </DropdownMenuItem>
        <DropdownMenuItem onClick={lock}>
          <Lock /> {t.layout.lockScreen}
          <DropdownMenuShortcut>{shortcutLabel('lock')}</DropdownMenuShortcut>
        </DropdownMenuItem>
        <DropdownMenuItem variant="destructive" onClick={() => void signOut()}>
          <LogOut /> {t.auth.logout}
        </DropdownMenuItem>
      </DropdownMenuContent>
    </DropdownMenu>
  )
}

export function Header() {
  const showBreadcrumb = useSettings((s) => s.showBreadcrumb)
  const mode = useSettings((s) => s.layoutMode)
  // Menus in the header replace the breadcrumb; phones keep the drawer instead.
  const top = mode === 'horizontal' || mode === 'top-mix'
  return (
    <header className="relative flex h-16 shrink-0 items-center gap-2 border-b bg-background/80 px-3 backdrop-blur supports-[backdrop-filter]:bg-background/60">
      <SidebarTrigger className={mode === 'horizontal' ? 'md:hidden' : undefined} />
      {mode === 'horizontal' && <SiteLogo className="hidden md:flex" />}
      {top && <TopNav full={mode === 'horizontal'} className="hidden md:flex" />}
      {showBreadcrumb && (
        <div className={cn('flex min-w-0 items-center', top && 'md:hidden')}>
          <Separator orientation="vertical" className="mx-1 data-[orientation=vertical]:h-4" />
          <Crumbs />
        </div>
      )}
      <div className="ml-auto flex shrink-0 items-center gap-1">
        <CommandSearch />
        <FullscreenButton />
        <NotificationBell />
        <LocaleMenu />
        <ThemeToggle />
        <LockButton />
        <SettingsSheet />
        <Separator orientation="vertical" className="mx-1 data-[orientation=vertical]:h-5" />
        <UserMenu />
      </div>
      <ProgressBar />
    </header>
  )
}
