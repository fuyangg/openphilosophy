<script setup lang="ts">
const drawings = {
  book: ['        x       ', '       xxx   x  ', '      xxxxx xxx ', '       xxx   x  ', '  xxx   x  xxx  ', ' xlllxx  xxlllx ', 'xxllcllxxllcllxx', 'xdlllccllccclldx', 'xdllcllxxllclldx', 'xdlllccllccclldx', 'xdlllllxxllllldx', 'xddxxxxllxxxxddx', 'xxxddddxxddddxxx', '   xxxx  xxxx   ', '       xx       '],
  folder: [' xxxxxx','xllllllx','xlccccclxxxxxxx', 'xlcccccccllllllx','xlxxxxxxxxxxxxxx','xxlllllllllllllx','xlcccccccccccccx','xlcccccccccccccx','xlcccccccccccccx','xlcccccccccccccx','xlccccccccccccdx','xlccccccccccccdx','xddddddddddddddx',' xxxxxxxxxxxxxx'],
  clock: [' xxxxxxxxxxxx',' xllllllllllx','  xddddddddx','  xl      lx','  xlcccccdlx','   xlcccdlx','    xlcdlx','     xclx','    xl  lx','   xl c  lx','  xl ccc  lx','  xlcccccdlx','  xddddddddx',' xllllllllllx',' xxxxxxxxxxxx'],
  check: ['    xxxxxxxx','  xxllllllllxx',' xlccccccccccdx',' xlccccccccccdx','xlccccccccc  cdx','xlcccccccc   cdx','xlccccccc   ccdx','xlcc  cc   cccdx','xlcc      ccccdx','xlccc    cccccdx','xlcccc  ccccccdx','xlccccccccccccdx',' xlccccccccccdx',' xldddddddddddx','  xxddddddddxx','    xxxxxxxx'],
  pages: ['   xxxxxxxxxx','  xllllllllllx',' xxclclclclclx','xdcxxxxxxxxxxxx','xdxlllllllllllx','xdxlcccccccccdx','xdxlcxxxxxxccdx','xdxlcccccccccdx','xdxlcxxxxxxxxdx','xdxlcccccccccdx','xdxlcxxxxccccdx','xdxlcccccccccdx',' xxlcccccccccdx','  xdddddddddddx','   xxxxxxxxxxx'],
} as const
defineProps<{ name: keyof typeof drawings }>()
</script>

<template>
  <svg class="pixel" aria-hidden="true" viewBox="0 0 16 16" shape-rendering="crispEdges">
    <g v-for="(line,y) in drawings[name]" :key="y" :transform="'translate('+(name === 'clock' ? 1 : 0)+','+y+')'">
      <template v-for="(p,x) in line" :key="x">
        <rect v-if="p !== ' '" :x="x" width="1" height="1" :class="p" />
      </template>
    </g>
  </svg>
</template>

<style scoped>
.pixel { width: 34px; height: 34px; flex-shrink: 0; fill: currentColor }
.l { fill: color-mix(in srgb, currentColor 42%, white) }
.d { fill: color-mix(in srgb, currentColor 58%, #130c3b) }
.x { fill: color-mix(in srgb, currentColor 78%, #100929) }
</style>
