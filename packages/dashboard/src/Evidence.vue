<script setup lang="ts">
import { nextTick, ref } from 'vue'
import { ArrowLeft, Copy, X } from '@lucide/vue'
import { get, stamp, type Graph } from './api'
import { t, label } from './i18n'

defineProps<{ titles: Map<string, string> }>()
const dialog = ref<HTMLDialogElement>()
const graph = ref<Graph>()
const trail = ref<string[]>([])
const failed = ref(false)
const copyLabel = ref<'copy' | 'copied' | 'copyFailed'>('copy')
const sections = ['conclusions', 'completed', 'open_items'] as const
const sides = ['sources', 'follow_ups'] as const
let request = 0
async function inspect(id: string, history: string[] = []) {
  const current = ++request
  graph.value = undefined
  failed.value = false
  trail.value = history
  copyLabel.value = 'copy'
  if (!dialog.value?.open) dialog.value?.showModal()
  try {
    const result = await get<Graph>('entries/' + encodeURIComponent(id))
    if (current !== request) return
    graph.value = result
    await nextTick()
    dialog.value?.scrollTo(0,0)
  } catch {
    if (current === request) failed.value = true
  }
}
async function copyId(id: string) {
  try {
    await navigator.clipboard.writeText(id)
    copyLabel.value = 'copied'
  } catch { copyLabel.value = 'copyFailed' }
}
defineExpose({ inspect })
</script>

<template>
  <dialog ref="dialog" :aria-label="t('graph')" @click.self="dialog?.close()">
    <article>
      <div class="row">
        <button v-if="trail.length" class="more" @click="inspect(trail[trail.length-1],trail.slice(0,-1))"><ArrowLeft />{{ t('back') }}</button>
        <h2 v-else>{{ t('graph') }}</h2>
        <button class="control" :aria-label="t('close')" @click="dialog?.close()"><X /></button>
      </div>
      <template v-if="graph">
        <h3>{{ titles.get(graph.entry.case_id) }}</h3>
        <p class="sub">{{ t('mapHint') }}</p>
        <div class="graph">
          <section class="focus">
            <h4>{{ t('focus') }}</h4>
            <div class="node selected">
              <b>{{ graph.entry.kind }} · {{ graph.entry.id.slice(0,8) }}</b>
              <span>{{ graph.lesson?.statement ?? (graph.status ? t('published') + ' ' + stamp(graph.entry.created_at) : graph.entry.content) }}</span>
              <small>{{ graph.entry.author }} · {{ stamp(graph.entry.created_at) }} UTC</small>
            </div>
          </section>
          <section v-for="side in sides" :key="side" :class="side">
            <h4>{{ t(side) }} · {{ graph[side].length }}{{ side === 'follow_ups' && graph.has_more_follow_ups ? '+' : '' }}</h4>
            <div class="neighbors">
              <p v-if="!graph[side].length" class="sub">{{ t('noLinks') }}</p>
              <button v-for="node in graph[side]" :key="node.id + node.relation"
                class="node" :data-relation="node.relation"
                @click="inspect(node.id, [...trail, graph!.entry.id])">
                <b>{{ label(node.relation) }}<template v-if="label(node.relation) !== node.relation"> · {{ node.relation }}</template></b>
                <span>{{ node.preview }}</span>
                <small>{{ label(node.kind) }} · {{ node.id.slice(0,8) }} · {{ stamp(node.created_at).slice(0,10) }}</small>
              </button>
              <p v-if="side === 'follow_ups' && graph.has_more_follow_ups" class="sub">{{ t('latest') }}</p>
            </div>
          </section>
        </div>
        <div class="identity">
          <code>{{ graph.entry.id }}</code>
          <button class="more" @click="copyId(graph.entry.id)"><Copy />{{ t(copyLabel) }}</button>
        </div>
        <template v-if="graph.lesson">
          <h3>{{ graph.lesson.statement }}</h3>
          <p><b>{{ t('applies') }}</b> · {{ graph.lesson.applies_when }}</p>
          <p><b>{{ t('limits') }}</b> · {{ graph.lesson.limitations }}</p>
        </template>
        <template v-if="graph.status">
          <section v-for="key in sections" :key="key">
            <h3 v-if="graph.status[key].length">{{ t(key) }}</h3>
            <p v-for="(item, i) in graph.status[key]" :key="i">{{ item.text }}
              <button v-for="id in item.entry_ids" :key="id" class="ref"
                @click="inspect(id, [...trail, graph!.entry.id])">{{ id.slice(0,8) }}</button>
            </p>
          </section>
        </template>
        <details :open="!graph.lesson && !graph.status">
          <summary>{{ t('original') }}</summary>
          <pre>{{ graph.entry.content }}</pre>
        </details>
      </template>
      <p v-else>{{ failed ? t('unavailable') : t('loading') }}</p>
    </article>
  </dialog>
</template>

<style scoped>
dialog { width: min(95%, 1080px); }
article { padding-top: 4px; }
article .row { z-index: 1; border-bottom: 1px solid var(--line); }
h3 { margin: 18px 0 8px; }
h4 { margin: 0 0 10px; color: var(--muted); font-size: 13px; }
.graph { display: grid; grid-template-columns: repeat(3, minmax(0,1fr)); gap: 44px; margin: 20px 0; align-items: center; }
.graph section { position: relative; }
.focus { grid-column: 2; grid-row: 1; }
.sources { grid-column: 1; grid-row: 1; }
.follow_ups { grid-column: 3; grid-row: 1; }
.neighbors { max-height: 310px; overflow: auto; display: grid; gap: 9px; padding: 2px; }
.neighbors:not(:has(button:nth-child(4))) { max-height: none; }
.node { background: var(--surface); border: 1px solid var(--line); border-radius: 12px; display: grid; gap: 7px; text-align: left; padding: 12px 14px; line-height: 1.5; }
button.node:hover { border-color: var(--mint); background: var(--hover); }
.node b { color: var(--mint); font-size: 13px; }
.node[data-relation=contradicts] b { color: var(--pink); }
.node[data-relation=supersedes] b { color: var(--violet); }
.node span { display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 2; overflow: hidden; }
.node small, .identity { color: var(--muted); }
.selected { background: var(--hover); border-color: var(--mint); padding: 18px; gap: 14px; }
.selected span { -webkit-line-clamp: 5; }
.selected b, .selected small { color: var(--mint); }
.graph section:has(button)::after { position: absolute; top: 50%; color: var(--mint); content: '⟵'; font-size: 25px; width: 44px; text-align: center; }
.sources::after { left: 100%; }
.follow_ups::after { right: 100%; }
.identity { display: flex; gap: 10px; flex-wrap: wrap; align-items: center; font-size: 13px; }
@media(max-width: 760px) {
  article { padding: 0 15px 18px; }
  .graph { display: flex; flex-direction: column; gap: 20px; align-items: stretch; }
  .graph section:has(button)::after { display: none; }
  .sources h4::before { content: '↘ '; }
  .follow_ups h4::before { content: '↖ '; }
  .neighbors { max-height: 215px; }
  .node span { -webkit-line-clamp: 2; }
}
</style>
