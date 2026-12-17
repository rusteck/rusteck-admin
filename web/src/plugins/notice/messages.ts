import { useLocale } from '@/i18n'

const en = {
  title: 'Notices',
  description: 'Announcements shown at the top of the dashboard while published. From the example plugin "notice".',
  new: 'New notice',
  edit: 'Edit notice',
  titleLabel: 'Title',
  content: 'Content',
  level: 'Level',
  levels: { info: 'Info', success: 'Success', warning: 'Warning', danger: 'Danger' },
  published: 'Published',
  publishedHint: 'Show on the dashboard',
  expiresAt: 'Expires',
  expiresHint: 'Optional. The notice_expire job unpublishes it afterwards; it is hidden right away.',
  never: 'Never',
  deleteConfirm: 'Delete notice {name}?',
  dismiss: 'Dismiss',
}

const zhCN: typeof en = {
  title: '公告管理',
  description: '发布后显示在仪表盘顶部。来自示例插件 notice。',
  new: '新建公告',
  edit: '编辑公告',
  titleLabel: '标题',
  content: '内容',
  level: '级别',
  levels: { info: '通知', success: '成功', warning: '警告', danger: '紧急' },
  published: '已发布',
  publishedHint: '在仪表盘显示',
  expiresAt: '过期时间',
  expiresHint: '可选。过期后立即隐藏，notice_expire 任务会将其下线。',
  never: '永不',
  deleteConfirm: '删除公告 {name}？',
  dismiss: '关闭',
}

/** The plugin keeps its own strings, so it can be dropped in without touching the app's i18n. */
export function useNoticeT() {
  const locale = useLocale((s) => s.locale)
  return locale === 'zh-CN' ? zhCN : en
}

export type Level = keyof typeof en.levels

export interface Notice {
  id: number
  title: string
  content: string
  level: Level
  published: boolean
  expires_at: string | null
  created_at: string
}
