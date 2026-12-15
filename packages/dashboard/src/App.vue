<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { ArrowRight, BookOpen, ChevronDown, ChevronRight, Database, Files, FolderClosed,
  FolderOpen, LayoutDashboard, Link2, LockKeyhole, RefreshCw, Search, Users, Languages } from '@lucide/vue'
import Activity from './Activity.vue'
import Distribution from './Distribution.vue'
import { get, palette, stamp, type Page, type Snapshot } from './api'
import Evidence from './Evidence.vue'
import { t, count, entryCount, label, language, switchLanguage } from './i18n'

const tabs = computed(() => [
  { title: t('overview'), icon: LayoutDashboard },
  { title: t('cases'), icon: FolderOpen },
  { title: t('entries'), icon: Files },
])
const tab = ref(0)
const caseId = ref('')
const kind = ref('')
const query = ref('')
const titleQuery = ref('')
const data = ref<Snapshot>()
const page = ref<Page>()
const overview = computed(() => data.value?.overview)
const status = computed(() => data.value?.selected?.current_status)
const sections = ['conclusions', 'completed', 'open_items'] as const
const cases = computed(() => overview.value?.cases ?? [])
const titles = computed(() => new Map(cases.value.map(c => [c.id, c.title])))
const filtered = computed(() => cases.value.filter(c => c.title.toLowerCase().includes(titleQuery.value.trim().toLowerCase())))
const kinds = computed(() => Object.entries(overview.value?.kinds ?? {}).sort((a,b) => b[1] - a[1]))
const colors = computed(() => new Map(kinds.value.map(([k], i) => [k, palette[Math.min(i, 5)]])))
const total = computed(() => kinds.value.reduce((s, [,n]) => s+n, 0))
const metrics = computed(() => [
  { title: caseId.value ? t('activeDays') : t('caseCount'), value: caseId.value ? Object.keys(overview.value?.days ?? {}).length : cases.value.length, icon: FolderClosed },
  { title: t('entryCount'), value: total.value, icon: Files },
  { title: t('links'), value: overview.value?.references ?? 0, icon: Link2 },
  { title: t('authors'), value: overview.value?.authors ?? 0, icon: Users },
])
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
    data.value = snapshot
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

function navigate(index: number, filter = '') {
  tab.value = index
  kind.value = filter
  query.value = titleQuery.value = ''
  window.scrollTo(0,0)
}
function select(id: string) {
  caseId.value = id
  navigate(0)
}

const evidence = ref<InstanceType<typeof Evidence>>()
</script>

<template>
  <header>
    <div class="wrap top">
      <button class="brand" @click="select('')">
        <svg width="36" height="36" viewBox="-20 -20 40 40" fill="none" aria-hidden="true">
          <ellipse v-for="i in 6" :key="i" rx="8.5" ry="18" stroke="currentColor" stroke-width="1.65" :transform="'rotate('+i*30+')'" />
        </svg>
        OpenPhilosophy
      </button>
      <nav>
        <button v-for="({title, icon}, i) in tabs" :key="title" @click="navigate(i)" :aria-current="tab === i ? 'page' : undefined">
          <component :is="icon" />{{ title }}
        </button>
      </nav>
      <div class="source">
        <button class="language" @click="switchLanguage"><Languages />{{ language === 'zh' ? 'EN' : '中文' }}</button><Database /><span>{{ data?.name }}</span><small><LockKeyhole />{{ t('readOnly') }}</small></div>
    </div>
  </header>
  <main class="wrap">
    <div class="row heading">
      <h1>{{ [t('dashboard'), t('cases'), t('allEntries')][tab] }}</h1>
      <div class="tools">
        <label v-if="tab !== 1" class="control" :title="data?.selected?.title">
          <FolderOpen />
          <select :aria-label="t('selectCase')" :value="caseId" @change="caseId = ($event.target as HTMLSelectElement).value; kind = ''">
            <option value="">{{ t('allCases') }}</option>
            <option v-for="c in cases" :key="c.id" :value="c.id">{{ c.title }}</option>
          </select>
          <ChevronDown />
        </label>
        <button :title="t('refresh')" :aria-label="t('refresh')" class="control" @click="refresh()" :disabled="busy"><RefreshCw :class="{spin:busy}" /></button>
      </div>
    </div>
    <p v-if="error" role="alert" class="panel">{{ t('failed') }} <button @click="refresh()">{{ t('retry') }}</button></p>
    <p v-else-if="!overview" class="empty">{{ t('loading') }}</p>
    <template v-else>
      <template v-if="tab === 0">
        <div class="metrics">
          <section v-for="({title,value,icon},i) in metrics" :key="title" class="panel metric">
            <div><span>{{ title }}</span><strong>{{ count(value) }}</strong></div>
            <component :is="icon" />
            <svg class="contour" viewBox="0 0 130 84" aria-hidden="true">
              <path v-for="j in 18" :key="j" :d="'M0 '+(84+j*3)+' Q35 '+(48+i*12+j*3)+' 65 '+(55-i*6+j*3)+' T135 '+(2+i*8+j*3.7)" />
            </svg>
          </section>
        </div>
        <div class="charts">
          <Activity :days="overview.days" />
          <Distribution :kinds="kinds" :total="total" @filter="navigate(2, $event)" />
        </div>
        <section v-if="data?.selected" class="panel status">
          <h2>{{ data.selected.title }}</h2>
          <p v-if="!status" class="sub">{{ t('noStatus') }}</p>
          <template v-else>
            <p class="sub">{{ t('published') }} {{ stamp(status.created_at) }} UTC {{ data.selected.has_newer_entries ? '· ' + t('newer') : '' }}</p>
            <details v-for="key in sections" :key="key">
              <summary>{{ t(key) }} · {{ status[key].length }}</summary>
              <p v-for="(item, i) in status[key]" :key="i">{{ item.text }}
                <button v-for="id in item.entry_ids" :key="id" class="ref" @click="evidence?.inspect(id)"><Link2 /> {{ id.slice(0,8) }}</button>
              </p>
            </details>
          </template>
        </section>
      </template>
      <section v-if="tab === 1">
        <label class="control search"><Search /><input v-model="titleQuery" type="search" :placeholder="t('caseSearch')" :aria-label="t('caseSearch')" /></label>
        <div class="library">
          <button v-for="c in filtered" :key="c.id" class="panel" @click="select(c.id)">
            <div class="row"><BookOpen /><ChevronRight /></div>
            <h2>{{ c.title }}</h2><span>{{ t('created') }} {{ stamp(c.created_at).slice(0,10) }} · {{ entryCount(c.entries) }}</span>
          </button>
        </div>
        <p v-if="!filtered.length" class="empty">{{ t('noCases') }}</p>
      </section>
      <section v-else class="panel records">
        <div class="row" v-if="tab === 0">
          <h2>{{ t('recent') }}</h2><button class="more" @click="navigate(2)">{{ t('viewAll') }} <ArrowRight /></button>
        </div>
        <div v-else class="tools">
          <label class="control search"><Search /><input type="search" v-model="query" :aria-label="t('query')" :placeholder="t('query')" maxlength="128" /></label>
          <label class="control"><select v-model="kind" :aria-label="t('kind')">
            <option value="">{{ t('allKinds') }}</option><option v-for="[k,n] of kinds" :key="k" :value="k">{{ label(k) }} ({{ n }})</option>
          </select><ChevronDown /></label>
        </div>
        <div class="record columns"><span>{{ t('kind') }}</span><span>{{ t('content') }}</span><span>{{ t('case') }}</span><span>{{ t('author') }}</span><span>{{ t('time') }} (UTC)</span></div>
        <button class="record" v-for="r in page?.entries.slice(0, tab === 0 ? 5 : undefined)" :key="r.id" @click="evidence?.inspect(r.id)">
          <span class="badge" :style="{'--color': colors.get(r.kind)}" :title="r.kind">{{ label(r.kind) }}</span>
          <span class="excerpt">{{ r.preview }}</span><span>{{ titles.get(r.case_id) }}</span><span>{{ r.author }}</span>
          <time>{{ stamp(r.created_at).slice(5) }}</time><ChevronRight />
        </button>
        <p class="empty" v-if="!page?.entries.length">{{ busy ? t('loading') : t('noEntries') }}</p>
        <button v-if="tab === 2 && page?.next_cursor" class="more load" :disabled="busy" @click="refresh(true)">{{ t('load') }} <ChevronDown /></button>
      </section>
    </template>
  </main>
  <Evidence ref="evidence" :titles="titles" />
</template>
