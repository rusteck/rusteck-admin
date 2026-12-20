import { createElement } from 'react'
import {
  Activity, Bug, FileSpreadsheet, BookA, BookOpen, Code, ExternalLink, Settings2, FolderOpen, LogIn, Megaphone, Puzzle, SlidersHorizontal, Timer, Box, ChartBar, Circle, Cpu, Gauge, HardDrive, Server, Database, FileText, Folder, House, KeyRound, LayoutDashboard, ListTree, Lock,
  Bell, Book, Briefcase, Building2, Calendar, ClipboardList, CreditCard, Flag, Globe, Image, Layers, MapPin, MessageSquare, Network, Newspaper, Tag, Truck, User, Wallet,
  type LucideIcon, Mail, Package, ScrollText, Settings, ShieldCheck, ShoppingCart, Users, UserRound, Webhook, Wrench,
} from 'lucide-react'

/** Icons offered for menus. Add here to make a new one selectable. */
export const ICONS: Record<string, LucideIcon> = {
  LayoutDashboard, House, Settings, Users, UserRound, ShieldCheck, ListTree, Webhook, ScrollText, KeyRound, Lock,
  Folder, FileText, Database, Box, Package, ChartBar, Mail, ShoppingCart, Wrench, Gauge, Activity, Cpu, Server, HardDrive, LogIn, BookA, SlidersHorizontal, FolderOpen, BookOpen, ExternalLink, Timer, Megaphone, Puzzle, Code, Settings2,
  Bug, FileSpreadsheet, Bell, Book, Briefcase, Building2, Calendar, ClipboardList, CreditCard, Flag, Globe, Image, Layers, MapPin, MessageSquare, Network, Newspaper, Tag, Truck, User, Wallet,
}

export function menuIcon(name: string | null | undefined): LucideIcon {
  return (name && ICONS[name]) || Circle
}

/** First letter of a title, upper-cased: the mark of a menu with no (known) icon. */
export function menuInitial(title: string | null | undefined): string {
  const first = Array.from((title ?? '').trim())[0]
  return first ? first.toLocaleUpperCase() : ''
}

/**
 * Renders a menu icon by name. A menu with no known icon shows the first letter of `title` in a
 * small rounded box the size of an icon (so a collapsed sidebar still tells its items apart), or a
 * circle when no title is given.
 */
export function MenuIcon({ name, title, className }: { name: string | null | undefined; title?: string; className?: string }) {
  const Icon = name ? ICONS[name] : undefined
  const initial = Icon ? '' : menuInitial(title)
  if (!Icon && initial) {
    return createElement(
      'svg',
      { className, viewBox: '0 0 24 24', 'aria-hidden': true, 'data-menu-initial': initial, fill: 'none', stroke: 'currentColor', strokeWidth: 2 },
      createElement('rect', { x: 3, y: 3, width: 18, height: 18, rx: 5 }),
      createElement('text', { x: 12, y: 12.5, textAnchor: 'middle', dominantBaseline: 'middle', fontSize: 12, fontWeight: 600, fill: 'currentColor', stroke: 'none' }, initial),
    )
  }
  return createElement(Icon ?? Circle, { className })
}
