export type Section = 'open_items' | 'completed' | 'conclusions'
export type Counts = Record<Section, number>
export interface Progress extends Counts { entry_id: string; created_at: string; has_newer_entries: boolean }
export interface Case { id: string; title: string; created_at: string; entries: number; progress: Progress | null }
export interface Task extends Item { case_id: string; status_id: string }
export interface TaskPage { items: Task[]; next_offset: number | null }
interface Item { text: string; entry_ids: string[] }
interface Status { created_at: string; conclusions: Item[]; completed: Item[]; open_items: Item[] }
export interface Snapshot {
  name: string
  overview: {
    cases: Case[]
    kinds: Record<string, number>
    days: Record<string, number>
    authors: number
    references: number
  }
  selected: { title: string; current_status: Status | null; has_newer_entries: boolean } | null
}
interface RecordInfo { id: string; case_id: string; kind: string; author: string; created_at: string }
export interface Preview extends RecordInfo { preview: string; references: number }
export interface Page { entries: Preview[]; next_cursor: string | null }
export interface Entry extends RecordInfo {
  content: string
  references: { target_id: string; relation: string }[]
}

export async function get<T>(path: string, params: Record<string, string> = {}): Promise<T> {
  const query = new URLSearchParams(Object.entries(params).filter(([, v]) => v))
  const res = await fetch('/api/' + path + '?' + query, { headers: { 'X-Ophi': '1' } })
  if (!res.ok) throw new Error(String(res.status))
  return res.json()
}

export const stamp = (iso: string) => new Date(iso).toISOString().slice(0, 16).replace('T', ' ')
export const palette = ['var(--mint)', 'var(--violet)', 'var(--gold)', 'var(--pink)', 'var(--blue)', 'var(--muted)']

interface Neighbor {
  author: string
  id: string
  kind: string
  relation: string
  preview: string
  created_at: string
}
export interface Graph {
  entry: Entry
  status: Omit<Status, "created_at"> | null
  lesson: { statement: string; applies_when: string; limitations: string } | null
  sources: Neighbor[]
  follow_ups: Neighbor[]
  has_more_follow_ups: boolean
}
