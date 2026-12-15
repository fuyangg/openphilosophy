import { ref, watchEffect } from 'vue'

type Language = 'zh' | 'en'
const storageKey = 'ophi.language'
function preferred(): Language {
  try {
    const saved = localStorage.getItem(storageKey)
    if (saved === 'zh' || saved === 'en') return saved
  } catch { /* Browser storage is optional. */ }
  return navigator.language.toLowerCase().startsWith('zh') ? 'zh' : 'en'
}
export const language = ref<Language>(preferred())
export function switchLanguage() {
  language.value = language.value === 'zh' ? 'en' : 'zh'
  try { localStorage.setItem(storageKey, language.value) } catch { /* Session only. */ }
}

const messages = {
  overview: ['总览', 'Overview'], cases: ['案例库', 'Cases'], entries: ['记录', 'Entries'],
  readOnly: ['只读', 'Read only'], dashboard: ['探索总览', 'Investigation overview'],
  allEntries: ['全部记录', 'All entries'], selectCase: ['选择案例', 'Select Case'],
  allCases: ['全部案例', 'All Cases'], refresh: ['刷新数据', 'Refresh'],
  failed: ['读取失败，请检查本地服务和查询长度。', 'Could not read data. Check the local server and query length.'],
  retry: ['重试', 'Retry'], loading: ['加载中…', 'Loading…'], activeDays: ['活跃天数', 'Active days'],
  caseCount: ['案例总数', 'Total Cases'], entryCount: ['记录总数', 'Total entries'],
  links: ['记录引用', 'References'], authors: ['参与作者', 'Authors'],
  noStatus: ['尚未发布案例状态', 'No status published yet'],
  published: ['状态发布于', 'Status published'], newer: ['发布后有新记录', 'Newer entries available'],
  conclusions: ['结论', 'Conclusions'], completed: ['已完成', 'Completed'], open_items: ['待办', 'Open items'],
  caseSearch: ['搜索案例名称', 'Find a Case by title'], created: ['创建于', 'Created'],
  noCases: ['没有找到案例', 'No Cases found'], recent: ['最近记录', 'Recent entries'],
  viewAll: ['查看全部', 'View all'], query: ['搜索正文，区分大小写', 'Search text (case-sensitive)'],
  allKinds: ['全部类型', 'All kinds'], kind: ['类型', 'Kind'], content: ['记录内容', 'Entry'],
  case: ['所属案例', 'Case'], author: ['作者', 'Author'], time: ['时间', 'Time'],
  noEntries: ['没有符合条件的记录', 'No matching entries'], load: ['加载更多', 'Load more'],
  activity: ['记录趋势', 'Entry activity'], days: ['天', 'days'], to: ['至', 'to'],
  distribution: ['类型分布', 'Entry kinds'], allTime: ['全部时间', 'All time'],
  kinds: ['种记录', 'kinds'], other: ['其他类型', 'Other'], empty: ['暂无记录', 'No entries'],
  graph: ['证据关系', 'Evidence map'], back: ['返回上一条', 'Back'], close: ['关闭', 'Close'],
  sources: ['引用来源', 'Cited entries'], follow_ups: ['后续引用', 'Later references'],
  noLinks: ['没有关联记录', 'No linked entries'], latest: ['只显示最近 100 条引用', 'Latest 100 references shown'],
  focus: ['当前记录', 'Selected entry'], original: ['记录原文', 'Original entry'],
  applies: ['适用条件', 'Applies when'], limits: ['局限', 'Limitations'],
  unavailable: ['无法读取记录', 'Entry unavailable'], copy: ['复制记录 ID', 'Copy entry ID'],
  copied: ['已复制', 'Copied'], copyFailed: ['请手动复制 ID', 'Select the ID to copy it'],
  mapHint: ['箭头指向被引用的记录。点击节点查看原文。', 'Arrows point to cited entries. Select a node to read it.'],
} as const
export type Key = keyof typeof messages
export const t = (key: Key) => messages[key][language.value === 'zh' ? 0 : 1]
export const entryCount = (n:number) => language.value === 'zh' ? n + ' 条记录' : n + (n === 1 ? ' entry' : ' entries')

const labels = new Map(Object.entries({
  observation: '观察', discovery: '发现', lesson: '经验', case_status: '状态',
  feedback: '反馈', failure: '失败', verification: '验证', decision: '决策',
  proposal: '提案', question: '问题', experiment: '实验', assumption: '假设',
  counterexample: '反例', verifies: '验证', contradicts: '反驳', supersedes: '取代',
  based_on: '依据', summarizes: '总结', supports: '支持', relates_to: '相关',
}))
export const label = (value: string) => language.value === 'zh' ? labels.get(value) ?? value : value
export const count = (n: number) => n.toLocaleString(language.value)
watchEffect(() => {
  document.documentElement.lang = language.value === 'zh' ? 'zh-CN' : 'en'
  document.title = 'OpenPhilosophy · ' + t('dashboard')
})
