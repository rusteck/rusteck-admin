import { useQuery } from '@tanstack/react-query'
import { api } from '@/lib/api'

export interface FileCategory {
  id: number
  parent_id: number | null
  name: string
  sort: number
  files: number
}

interface CategoryList {
  list: FileCategory[]
  uncategorised: number
}

/** `''` is every file, `'none'` the uncategorised ones, otherwise a category id. */
export type CategoryFilter = '' | 'none' | `${number}`

export function useFileCategories() {
  return useQuery({ queryKey: ['file-categories'], queryFn: () => api.get<CategoryList>('/file-categories') })
}

/** Categories in tree order, each with its depth. */
export function flatten(list: FileCategory[]): { category: FileCategory; depth: number }[] {
  const out: { category: FileCategory; depth: number }[] = []
  const walk = (parent: number | null, depth: number) => {
    for (const c of list.filter((c) => c.parent_id === parent)) {
      out.push({ category: c, depth })
      walk(c.id, depth + 1)
    }
  }
  walk(null, 0)
  return out
}
