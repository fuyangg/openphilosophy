<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { ArrowRight, ChevronDown, ChevronRight, CircleCheck, CircleDashed, Lightbulb, Link2, ListChecks, Search } from '@lucide/vue'
import { get, stamp, type Case, type Counts, type Graph, type Section, type Task, type TaskPage } from './api'
import { t, label, count } from './i18n'

const props = defineProps<{ compact: boolean; scope: Case[]; caseId: string; counts: Counts }>()
defineEmits<{ all: []; inspect: [string] }>()
const section = defineModel<Section>({ required: true })
const sections = ['open_items', 'completed', 'conclusions'] as const
const icons = { open_items: CircleDashed, completed: CircleCheck, conclusions: Lightbulb }
const cases = computed(() => new Map(props.scope.map(c => [c.id, c])))
const total = computed(() => props.counts.completed + props.counts.open_items)
const percent = computed(() => total.value ? 100 * props.counts.completed / total.value : 0)
const displayPercent = computed(() => {
  if (!total.value) return '—'
  if (percent.value > 0 && percent.value < 1) return '<1%'
  if (percent.value > 99 && percent.value < 100) return '>99%'
  return Math.round(percent.value) + '%'
})
const newer = computed(() => props.scope.filter(c => c.progress?.has_newer_entries).length)
const selected = computed(() => cases.value.get(props.caseId)?.progress)
const query = ref('')
const items = ref<Task[]>([])
const offset = ref<number | null>(null)
const loading = ref(false)
const failed = ref(false)
const stale = ref(false)
const expanded = ref<Task>()
const timeline = ref<Graph['sources']>()
const traceError = ref(false)

let request = 0
async function fetchItems(more = false) {
  const current = ++request
  loading.value = true
  failed.value = false
  try {
    const page = await get<TaskPage>('tasks', {
      case_id: props.caseId, section: section.value, q: query.value.trim(),
      offset: more ? String(offset.value) : '',
    })
    if (current !== request) return
    if (page.items.some(item => cases.value.get(item.case_id)?.progress?.entry_id !== item.status_id)) {
      stale.value = true
      return
    }
    items.value = more ? items.value.concat(page.items) : page.items
    offset.value = page.next_offset
  } catch {
    if (current === request) failed.value = true
  } finally {
    if (current === request) loading.value = false
  }
}

watch([section, query, () => props.scope], (_, old, cleanup) => {
  request++
  items.value = []
  expanded.value = undefined
  offset.value = null
  stale.value = failed.value = false
  loading.value = true
  const timer = setTimeout(fetchItems, old[1] !== undefined && old[1] !== query.value ? 220 : 0)
  cleanup(() => clearTimeout(timer))
}, { immediate: true })

async function toggle(item: Task) {
  if (expanded.value === item) {
    expanded.value = undefined
    return
  }
  expanded.value = item
  timeline.value = undefined
  traceError.value = false
  try {
    const graph = await get<Graph>('entries/' + encodeURIComponent(item.status_id))
    if (expanded.value !== item) return
    // The publication cites evidence for every section. Keep only this item's sources.
    const sources = graph.sources.filter(s => item.entry_ids.includes(s.id))
    timeline.value = sources.sort((a,b) => Date.parse(a.created_at) - Date.parse(b.created_at))
    traceError.value = sources.length !== item.entry_ids.length
  } catch {
    if (expanded.value === item) traceError.value = true
  }
}
</script>

<template>
  <section class="panel board" :class="{ full: !compact }">
    <div class="row">
      <h2><ListChecks />{{ t('progress') }}</h2>
      <button v-if="compact" class="more" @click="$emit('all')">{{ t('viewAll') }} <ArrowRight /></button>
      <label v-else class="control search"><Search /><input v-model="query" type="search" maxlength="128" :placeholder="t('query')" :aria-label="t('query')" /></label>
    </div>
    <div class="summary">
      <strong>{{ displayPercent }}</strong>
      <span v-if="total">{{ count(counts.completed) }} / {{ count(total) }} {{ t('completed') }}</span>
      <span v-else>{{ t(caseId && !selected ? 'noStatus' : 'noTasks') }}</span>
      <span class="freshness" v-if="newer">{{ caseId ? t('newer') : count(newer) + ' ' + t(newer === 1 ? 'updatedOne' : 'updated') }}</span>
    </div>
    <div class="meter" aria-hidden="true"><div :style="{ width: percent + '%' }"></div></div>
    <div class="basis">
      <button class="more" v-if="selected" @click="$emit('inspect', selected.entry_id)">{{ t('published') }} {{ stamp(selected.created_at) }} UTC <ChevronRight /></button>
      <span v-else-if="!caseId">{{ t('latestStatus') }}</span>
    </div>
    <div class="sections">
      <button v-for="key in sections" :key="key" :aria-pressed="section === key" @click="section = key">
        {{ t(key) }} <b>{{ count(counts[key]) }}</b>
      </button>
    </div>
    <div v-for="(item, i) in items.slice(0, compact ? 4 : undefined)" :key="i" class="task">
      <button class="task-line" :aria-expanded="expanded === item" @click="toggle(item)">
        <component :is="icons[section]" :class="section" />
        <span class="description">
          <span>{{ item.text }}</span>
          <small>{{ cases.get(item.case_id)?.title }}</small>
        </span>
        <small :title="t('sourcesCount')"><Link2 />{{ item.entry_ids.length }}</small>
        <ChevronDown v-if="expanded === item" /><ChevronRight v-else />
      </button>
      <div v-if="expanded === item" class="trace">
        <b>{{ t('workflow') }} · UTC</b>
        <p v-if="traceError" class="sub">{{ t('unavailable') }}
          <button class="ref" v-for="id in item.entry_ids" :key="id" @click="$emit('inspect', id)">{{ id.slice(0,8) }}</button>
        </p>
        <p v-else-if="!timeline" class="sub">{{ t('loading') }}</p>
        <button v-for="s in timeline" :key="s.id" @click="$emit('inspect',s.id)">
          <small>{{ stamp(s.created_at) }} · {{ label(s.kind) }} · {{ s.author }}</small>{{ s.preview }}<ChevronRight />
        </button>
        <button class="publication" @click="$emit('inspect', item.status_id)">
          {{ t('publication') }} · {{ stamp(cases.get(item.case_id)!.progress!.created_at) }} <ChevronRight />
        </button>
        <span v-if="cases.get(item.case_id)?.progress?.has_newer_entries" class="freshness">{{ t('newer') }}</span>
      </div>
    </div>
    <p v-if="stale" class="empty" role="alert">{{ t('stale') }}</p>
    <p v-else-if="failed" role="alert">{{ t('failed') }} <button class="more" @click="fetchItems(!!offset)">{{ t('retry') }}</button></p>
    <p v-else-if="!items.length" class="empty">{{ loading ? t('loading') : t('noMatches') }}</p>
    <button v-else-if="!compact && offset" class="more load" :disabled="loading" @click="fetchItems(true)">{{ t('load') }} <ChevronDown /></button>
  </section>
</template>
