import { render } from '@testing-library/react'
import { describe, expect, it } from 'vitest'
import { MenuIcon, menuInitial } from './icons'

describe('menuInitial', () => {
  it('takes the first letter, upper-cased, of Latin and CJK titles', () => {
    expect(menuInitial('departments')).toBe('D')
    expect(menuInitial('  权限管理')).toBe('权')
    expect(menuInitial('')).toBe('')
    expect(menuInitial(null)).toBe('')
  })
})

describe('MenuIcon', () => {
  it('renders a known icon', () => {
    const { container } = render(<MenuIcon name="Network" title="Departments" />)
    expect(container.querySelector('svg.lucide-network')).not.toBeNull()
  })

  it('shows the title\'s first letter when the icon is missing or unknown', () => {
    for (const name of [null, '', 'NoSuchIcon']) {
      const { container, unmount } = render(<MenuIcon name={name} title="Positions" className="size-5" />)
      const svg = container.querySelector('svg[data-menu-initial]')!
      expect(svg.getAttribute('data-menu-initial')).toBe('P')
      expect(svg.textContent).toBe('P')
      expect(svg.getAttribute('class')).toBe('size-5')
      unmount()
    }
  })

  it('falls back to a circle without a title', () => {
    const { container } = render(<MenuIcon name={null} />)
    expect(container.querySelector('svg.lucide-circle')).not.toBeNull()
  })
})
