import { Link } from 'react-router'
import { flattenMenus, isExternal, isPage, menuHref } from '@/lib/queries'
import type { MenuNode } from '@/lib/types'

export const visible = (nodes: MenuNode[]) => nodes.filter((n) => !n.hidden)

/** In-app route, or a new browser tab for external links. */
export function menuLink(node: MenuNode) {
  return isExternal(node) ? <a href={node.link!} target="_blank" rel="noreferrer" /> : <Link to={menuHref(node)} />
}

/** Whether `pathname` is one of the pages below `node`, at any depth (or a sub-route of one). */
export function holdsPath(node: MenuNode, pathname: string): boolean {
  return visible(node.children).some((c) => (!!c.path && (pathname === c.path || pathname.startsWith(`${c.path}/`))) || holdsPath(c, pathname))
}

/** Root menu holding `pathname`, if any. */
export function activeRoot(roots: MenuNode[], pathname: string) {
  return roots.find((r) => flattenMenus([r]).some((m) => m.path === pathname || (!!m.path && m.path !== '/' && isPage(m) && pathname.startsWith(`${m.path}/`))))
}

/** First page a menu leads to: itself, or its first visible page below. */
export function firstPage(node: MenuNode): MenuNode | undefined {
  if (isPage(node) || isExternal(node)) return node
  for (const c of visible(node.children)) {
    const p = firstPage(c)
    if (p) return p
  }
}

/** Width of mix mode's column of top-level menus; collapsing the sidebar leaves only it. */
export const MIX_RAIL_WIDTH = '5rem'
