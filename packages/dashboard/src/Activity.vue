<script setup lang="ts">
import { computed, ref } from 'vue'
import { count, entryCount, t } from './i18n'

const props = defineProps<{ days: Record<string, number> }>()
const range = ref(14)
const focused = ref<number>()
// Use the last recorded UTC day so archived investigations remain visible.
const series = computed(() => {
  const last = Object.keys(props.days).sort().at(-1)
  const end = last ? Date.parse(last) : Date.now()
  return Array.from({ length: range.value }, (_, i) => {
    const day = new Date(end - (range.value - 1 - i) * 86400000).toISOString().slice(0, 10)
    return { day, n: props.days[day] ?? 0 }
  })
})
const step = computed(() => Math.max(1, Math.ceil(Math.max(...series.value.map(d => d.n)) / 4)))
const x = (i: number) => 100 * i / (range.value - 1)
const y = (n: number) => 100 - n * 25 / step.value
const path = computed(() => series.value.map(({ n }, i, data) => {
  if (!i) return 'M0 ' + y(n)
  const mid = (x(i) + x(i - 1)) / 2
  return 'C' + [mid, y(data[i - 1].n), mid, y(n), x(i), y(n)].join(' ')
}).join(' '))
</script>

<template>
  <section class="panel activity">
    <div class="row">
      <h2>{{ t('activity') }}</h2>
      <div class="segments">
        <button v-for="r in [7, 14, 30]" :key="r" :aria-pressed="range === r"
          @click="range = r; focused = undefined">{{ r }} {{ t('days') }}</button>
      </div>
    </div>
    <p class="sub">{{ series[0].day }} {{ t('to') }} {{ series.at(-1)?.day }} · UTC</p>
    <div class="plot" @mouseleave="focused = undefined">
      <div v-for="tick in [0, 1, 2, 3, 4]" :key="tick" class="gridline" :style="{bottom: tick * 25 + '%'}">
        <span>{{ count(tick * step) }}</span>
      </div>
      <svg viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true">
        <defs>
          <linearGradient id="fill" x1="0" y1="0" x2="0" y2="1">
            <stop stop-color="var(--mint)" stop-opacity=".31" />
            <stop offset="1" stop-color="var(--mint)" stop-opacity=".02" />
          </linearGradient>
        </defs>
        <path :d="path + ' L100 100 H0Z'" fill="url(#fill)" />
        <path :d="path" vector-effect="non-scaling-stroke" fill="none" stroke="var(--mint)" stroke-width="2.6" />
      </svg>
      <button v-for="({day,n}, i) in series" :key="day" class="point"
        :class="{ active: focused === i }" :aria-label="day + ' ' + entryCount(n)"
        :style="{left: x(i)+'%', width: 100/(range-1)+'%'}"
        @mouseenter="focused = i" @focus="focused = i" @click="focused = i" @blur="focused = undefined">
        <i :style="{ top: y(n)+'%' }" v-if="range < 30 || focused === i"></i>
        <b v-if="focused === i" :style="{top:y(n)+'%', left:i < 3 ? '100%' : i > range-4 ? '0%' : '50%'}">
          {{ day.slice(5) }} · {{ entryCount(n) }}
        </b>
        <span v-if="i === range - 1 || (i < range - 2 && i % (range === 7 ? 1 : range === 14 ? 2 : 5) === 0)">
          {{ day.slice(5).replace('-', '/') }}
        </span>
      </button>
    </div>
  </section>
</template>
