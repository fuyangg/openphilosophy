<script setup lang="ts">
import { computed, ref, watch, watchEffect } from 'vue'
import { Activity as Pulse, ArrowRight, ArrowUpRight, BookOpen, ChevronDown, ChevronRight, Database,
  Files, FolderOpen, LayoutDashboard, Link2, ListChecks, LockKeyhole, Moon, RefreshCw, Search, Sun,
  Users, Languages, GitCommitHorizontal, CircleCheck, Lightbulb, MessageSquare, AlertTriangle } from '@lucide/vue'
import Activity from './Activity.vue'
import Distribution from './Distribution.vue'
import Evidence from './Evidence.vue'
import PixelIcon from './PixelIcon.vue'
import Skyline from './Skyline.vue'
import TaskBoard from './TaskBoard.vue'
import { get, palette, stamp, type Counts, type Page, type Section, type Snapshot } from './api'
import { t, count, entryCount, label, language, switchLanguage } from './i18n'

const light = ref(false)
try { light.value = localStorage.getItem('ophi.theme') === 'light' } catch { /* Session only. */ }
watchEffect(() => {
  const theme = light.value ? 'light' : 'dark'
  document.documentElement.dataset.theme = theme
  try { localStorage.setItem('ophi.theme', theme) } catch { /* Session only. */ }
})

const tabs = [
  { title: 'overview', icon: LayoutDashboard }, { title: 'tasks', icon: ListChecks },
  { title: 'cases', icon: FolderOpen }, { title: 'entries', icon: Files },
] as const
type Tab = typeof tabs[number]['title']
const tab = ref<Tab>('overview')
const section = ref<Section>('open_items')
const caseId = ref('')
const kind = ref('')
const query = ref('')
const titleQuery = ref('')
const data = ref<Snapshot>()
const page = ref<Page>()
const overview = computed(() => data.value?.overview)
const cases = computed(() => overview.value?.cases ?? [])
const scope = computed(() => cases.value.filter(c => !caseId.value || c.id === caseId.value))
const counts = computed<Counts>(() => {
  const result = { completed: 0, open_items: 0, conclusions: 0 }
  for (const { progress } of scope.value) {
    if (!progress) continue
    result.completed += progress.completed
    result.open_items += progress.open_items
    result.conclusions += progress.conclusions
  }
  return result
})
const titles = computed(() => new Map(cases.value.map(c => [c.id, c.title])))
const filtered = computed(() => cases.value.filter(c => c.title.toLowerCase().includes(titleQuery.value.trim().toLowerCase())))
const kinds = computed(() => Object.entries(overview.value?.kinds ?? {}).sort((a,b) => b[1] - a[1]))
const colors = computed(() => new Map(kinds.value.map(([k], i) => [k, palette[Math.min(i, 5)]])))
const total = computed(() => kinds.value.reduce((s, [,n]) => s+n, 0))
const metrics = computed(() => [
  { title: t(caseId.value ? 'allCases' : 'caseCount'), value: cases.value.length, icon: 'folder', color: 'violet', action: () => navigate('cases') },
  { title: t('openTasks'), value: counts.value.open_items, icon: 'clock', color: 'gold', action: () => showTasks('open_items') },
  { title: t('doneTasks'), value: counts.value.completed, icon: 'check', color: 'mint', action: () => showTasks('completed') },
  { title: t('entryCount'), value: total.value, icon: 'pages', color: 'pink', action: () => navigate('entries') },
] as const)
const activityIcons = new Map(Object.entries({
  case_status: Files, lesson: BookOpen, verification: CircleCheck, feedback: MessageSquare,
  decision: Lightbulb, discovery: Lightbulb, failure: AlertTriangle, counterexample: AlertTriangle,
}))
const busy = ref(false)
const error = ref(false)
let request = 0
async function refresh(more = false, reuse = false) {
  const current = ++request
  busy.value = true
  error.value = false
  const params = { case_id: caseId.value }
  try {
    const [snapshot, next] = await Promise.all([
      (more || reuse) && data.value ? data.value : get<Snapshot>('overview', params),
      get<Page>('entries', { ...params, kind: kind.value, q: query.value.trim(),
        before: more ? page.value?.next_cursor ?? '' : '' }),
    ])
    if (current !== request) return
    const initial = !data.value
    data.value = snapshot
    if (initial) section.value = counts.value.open_items ? 'open_items' : counts.value.completed ? 'completed' :
      counts.value.conclusions ? 'conclusions' : 'open_items'
    if (more && page.value) next.entries.unshift(...page.value.entries)
    page.value = next
  } catch {
    if (current === request) error.value = true
  } finally {
    if (current === request) busy.value = false
  }
}
watch([caseId, kind, query], (_, old, cleanup) => {
  const changed = old[0] !== caseId.value
  ++request
  page.value = undefined
  if (changed) data.value = undefined
  busy.value = true
  const timer = window.setTimeout(() => refresh(false, !changed), old[2] === query.value || changed ? 0 : 220)
  cleanup(() => clearTimeout(timer))
}, { immediate: true })

function navigate(next: Tab, filter = '') {
  tab.value = next
  kind.value = filter
  query.value = titleQuery.value = ''
  window.scrollTo(0,0)
}
function showTasks(key: Section) {
  section.value = key
  navigate('tasks')
}
function select(id: string) {
  caseId.value = id
  navigate('overview')
}
const evidence = ref<InstanceType<typeof Evidence>>()
</script>

<template>
  <header>
    <div class="wrap top">
      <button class="brand" @click="select('')"><PixelIcon name="book" />OpenPhilosophy</button>
      <nav>
        <button v-for="{title, icon} in tabs" :key="title" @click="navigate(title)" :aria-current="tab === title ? 'page' : undefined">
          <component :is="icon" />{{ t(title) }}
        </button>
      </nav>
      <div class="source">
        <small><LockKeyhole />{{ t('readOnly') }}</small>
        <button class="language" @click="switchLanguage"><Languages />{{ language === 'zh' ? 'EN' : '中文' }}</button>
        <button class="theme" :aria-label="t(light ? 'night' : 'day')" :title="t(light ? 'night' : 'day')" @click="light = !light">
          <Moon v-if="light" /><Sun v-else />
        </button>
      </div>
    </div>
  </header>
  <main class="wrap">
    <div class="heading" :class="{ hero: tab === 'overview' }">
      <Skyline v-if="tab === 'overview'" :light="light" />
      <div>
        <div class="db"><Database />{{ data?.name }}<i v-if="data && !error"></i></div>
        <h1>{{ t(tab === 'overview' ? 'dashboard' : tab === 'entries' ? 'allEntries' : tab) }}</h1>
      </div>
      <div class="tools">
        <label v-if="tab !== 'cases'" class="control" :title="data?.selected?.title">
          <FolderOpen />
          <select :aria-label="t('selectCase')" :value="caseId" @change="caseId = ($event.target as HTMLSelectElement).value; kind = ''">
            <option value="">{{ t('allCases') }}</option>
            <option v-for="c in cases" :key="c.id" :value="c.id">{{ c.title }}</option>
          </select>
          <ChevronDown />
        </label>
        <label v-else class="control search"><Search /><input v-model="titleQuery" type="search" :placeholder="t('caseSearch')" :aria-label="t('caseSearch')" /></label>
        <button :title="t('refresh')" :aria-label="t('refresh')" class="control" @click="refresh()" :disabled="busy"><RefreshCw :class="{spin:busy}" /></button>
      </div>
    </div>
    <p v-if="error" role="alert" class="panel">{{ t('failed') }} <button @click="refresh()">{{ t('retry') }}</button></p>
    <p v-else-if="!overview" class="empty">{{ t('loading') }}</p>
    <template v-else>
      <div v-if="tab === 'overview'" class="metrics">
        <button v-for="{title,value,icon,color,action} in metrics" :key="icon" class="panel metric" :style="{ '--color': 'var(--'+color+')' }" @click="action">
          <span class="tile"><PixelIcon :name="icon" /></span>
          <span>{{ title }}<strong>{{ count(value) }}</strong></span>
          <ArrowUpRight />
        </button>
      </div>
      <div v-if="tab === 'overview' || tab === 'tasks'" :class="{ split: tab === 'overview' }">
        <TaskBoard :key="tab" v-model="section" :compact="tab === 'overview'" :scope="scope" :counts="counts" :case-id="caseId"
          @all="navigate('tasks')" @inspect="evidence?.inspect($event)" />
        <section v-if="tab === 'overview'" class="panel recent">
          <div class="row"><h2><Pulse />{{ t('recent') }}</h2><button class="more" @click="navigate('entries')">{{ t('viewAll') }} <ArrowRight /></button></div>
          <button v-for="r in page?.entries.slice(0,5)" :key="r.id" class="event" :style="{'--color':colors.get(r.kind)}" @click="evidence?.inspect(r.id)">
            <span class="event-icon"><component :is="activityIcons.get(r.kind) ?? GitCommitHorizontal" /></span>
            <span class="description">
              <small><b>{{ label(r.kind) }}</b><span>{{ r.author }}</span><time :title="stamp(r.created_at)+' UTC'">{{ stamp(r.created_at).slice(5) }}</time></small>
              <span>{{ r.preview }}</span>
            </span>
          </button>
          <p v-if="!page?.entries.length" class="empty">{{ busy ? t('loading') : t('empty') }}</p>
        </section>
      </div>
      <div v-if="tab === 'overview'" class="split charts">
        <Activity :days="overview.days" />
        <Distribution :kinds="kinds" :total="total" @filter="navigate('entries', $event)" />
      </div>
      <section v-if="tab === 'cases'">
        <div class="library">
          <button v-for="c in filtered" :key="c.id" class="panel" @click="select(c.id)">
            <span class="row"><PixelIcon name="folder" /><ChevronRight /></span>
            <strong>{{ c.title }}</strong>
            <span>{{ t('created') }} {{ stamp(c.created_at).slice(0,10) }} · {{ entryCount(c.entries) }}</span>
            <template v-if="c.progress">
              <span class="meter"><span :style="{width: 100*c.progress.completed/(c.progress.completed+c.progress.open_items || 1)+'%'}"></span></span>
              <span>{{ t('open_items') }} {{ c.progress.open_items }} · {{ t('completed') }} {{ c.progress.completed }}</span>
              <small v-if="c.progress.has_newer_entries" class="freshness">{{ t('newer') }}</small>
            </template>
            <span v-else class="empty">{{ t('noStatus') }}</span>
          </button>
        </div>
        <p v-if="!filtered.length" class="empty">{{ t('noCases') }}</p>
      </section>
      <section v-if="tab === 'entries'" class="panel records">
        <div class="tools">
          <label class="control search"><Search /><input type="search" v-model="query" :aria-label="t('query')" :placeholder="t('query')" maxlength="128" /></label>
          <label class="control"><select v-model="kind" :aria-label="t('kind')">
            <option value="">{{ t('allKinds') }}</option><option v-for="[k,n] of kinds" :key="k" :value="k">{{ label(k) }} ({{ n }})</option>
          </select><ChevronDown /></label>
        </div>
        <div class="record columns"><span>{{ t('kind') }}</span><span>{{ t('content') }}</span><span>{{ t('case') }}</span><span>{{ t('author') }}</span><span>{{ t('time') }} (UTC)</span></div>
        <button class="record" v-for="r in page?.entries" :key="r.id" @click="evidence?.inspect(r.id)">
          <span class="badge" :style="{'--color': colors.get(r.kind)}" :title="r.kind">{{ label(r.kind) }}</span>
          <span class="excerpt">{{ r.preview }}</span><span>{{ titles.get(r.case_id) }}</span><span>{{ r.author }}</span>
          <time>{{ stamp(r.created_at).slice(5) }}</time><ChevronRight />
        </button>
        <p class="empty" v-if="!page?.entries.length">{{ busy ? t('loading') : t('noEntries') }}</p>
        <button v-if="page?.next_cursor" class="more load" :disabled="busy" @click="refresh(true)">{{ t('load') }} <ChevronDown /></button>
      </section>
      <footer v-if="tab === 'overview'"><span><Link2 />{{ t('links') }} {{ count(overview.references) }}</span>
        <span><Users />{{ t('authors') }} {{ count(overview.authors) }}</span><span>UTC</span></footer>
    </template>
  </main>
  <Evidence ref="evidence" :titles="titles" />
</template>
