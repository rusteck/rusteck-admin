import { createElement } from 'react'
import {
  Activity, BookA, BookOpen, Code, ExternalLink, FolderOpen, LogIn, Megaphone, Puzzle, SlidersHorizontal, Timer, Box, ChartBar, Circle, Cpu, Gauge, HardDrive, Server, Database, FileText, Folder, House, KeyRound, LayoutDashboard, ListTree, Lock,
  type LucideIcon, Mail, Package, ScrollText, Settings, ShieldCheck, ShoppingCart, Users, UserRound, Webhook, Wrench,
} from 'lucide-react'

/** Icons offered for menus. Add here to make a new one selectable. */
export const ICONS: Record<string, LucideIcon> = {
  LayoutDashboard, House, Settings, Users, UserRound, ShieldCheck, ListTree, Webhook, ScrollText, KeyRound, Lock,
  Folder, FileText, Database, Box, Package, ChartBar, Mail, ShoppingCart, Wrench, Gauge, Activity, Cpu, Server, HardDrive, LogIn, BookA, SlidersHorizontal, FolderOpen, BookOpen, ExternalLink, Timer, Megaphone, Puzzle, Code,
}

export function menuIcon(name: string | null | undefined): LucideIcon {
  return (name && ICONS[name]) || Circle
}

/** Renders a menu icon by name (falls back to a circle). */
export function MenuIcon({ name, className }: { name: string | null | undefined; className?: string }) {
  return createElement(menuIcon(name), { className })
}
