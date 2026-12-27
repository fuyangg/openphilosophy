<script setup lang="ts">
import { computed, ref } from 'vue'
import { palette } from './api'
import { label, count, t } from './i18n'

const props = defineProps<{ kinds: [string, number][]; total: number }>()
defineEmits<{ filter: [string] }>()
const active = ref<number>()
const groups = computed(() => {
  const data = props.kinds.slice(0, 5)
  if (props.kinds.length > 5) data.push(['', props.kinds.slice(5).reduce((s, [,v]) => s+v, 0)])
  let offset = 0
  return data.map(([kind, n], i) => {
    const share = 100 * n / props.total
    const group = { kind, n, share, offset, color: palette[i], name: kind ? label(kind) : t('other') }
    offset += share
    return group
  })
})
const selected = computed(() => groups.value[active.value ?? -1])
</script>

<template>
  <section class="panel distribution">
    <h2>{{ t('distribution') }}</h2>
    <p class="sub">{{ t('allTime') }} · {{ kinds.length }} {{ t('kinds') }}</p>
    <div class="breakdown">
      <div class="ring">
        <svg viewBox="0 0 120 120" @mouseleave="active = undefined" aria-hidden="true">
          <circle v-if="!total" cx="60" cy="60" r="49" stroke="var(--line)" />
          <circle v-for="(group, i) in groups" :key="group.kind" cx="60" cy="60" r="49" pathLength="100"
            :stroke="group.color" :stroke-dashoffset="-group.offset"
            :stroke-dasharray="(groups.length > 1 ? group.share - Math.min(.6, group.share/4) : 100) + ' 100'"
            :opacity="selected && active !== i ? .45 : 1"
            @mouseenter="active = i" @click="$emit('filter', group.kind)" />
        </svg>
        <strong>{{ count(selected?.n ?? total) }}</strong>
        <span>{{ selected?.name ?? t('entryCount') }}</span>
      </div>
      <div class="legend" @mouseleave="active = undefined">
        <button v-for="(group, i) in groups" :key="group.kind" :title="group.kind || t('allKinds')"
          @mouseenter="active = i" @focus="active = i" @blur="active = undefined" @click="$emit('filter', group.kind)">
          <i :style="{background:group.color}"></i><span>{{ group.name }}</span>
          <b>{{ count(group.n) }}</b><small>{{ group.share.toFixed(1) }}%</small>
        </button>
        <p v-if="!total" class="sub">{{ t('empty') }}</p>
      </div>
    </div>
  </section>
</template>
