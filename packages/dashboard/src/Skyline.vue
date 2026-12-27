<script setup lang="ts">
import { ref, watchEffect } from 'vue'

// Draw on a low resolution grid. The same skyline is used at night and at dawn.
const props = defineProps<{ light: boolean }>()
const canvas = ref<HTMLCanvasElement>()
watchEffect(() => {
  const ctx = canvas.value?.getContext('2d')
  if (ctx) draw(ctx, props.light)
})

function draw(c: CanvasRenderingContext2D, light: boolean) {
  const { width, height } = c.canvas
  let seed = 38
  const random = (n: number) => {
    seed = (Math.imul(1664525, seed) + 1013904223) >>> 0
    return Math.floor(seed / 4294967296 * n)
  }
  function block(color: string, x: number, y: number, w = 1, h = 1) {
    c.fillStyle = color
    c.fillRect(Math.floor(x), Math.floor(y), w, h)
  }
  const sky = c.createLinearGradient(0, 0, 0, 80)
  const colors = light
    ? ['#85ccff', '#bbd2ff', '#ffcfde', '#ffeaac']
    : ['#161337', '#412286', '#af3caa', '#ff7688']
  colors.forEach((color, i) => sky.addColorStop(i / 3, color))
  c.fillStyle = sky
  c.fillRect(0, 0, width, height)
  const sun = 407
  const glow = c.createRadialGradient(sun, 43, 8, sun, 43, 106)
  glow.addColorStop(0, light ? '#fff4aa' : '#ff8061d9')
  glow.addColorStop(.48, light ? '#ffeac780' : '#fe458a57')
  glow.addColorStop(1, '#ff698400')
  c.fillStyle = glow
  c.fillRect(0, 0, width, height)
  for (let i = 0; i < 92; i++) {
    const x = random(width), y = random(50)
    block(i % 3 ? '#ffffff69' : '#fffacc', x, y)
    if (!(i % 12)) {
      block('#fff4d2', x - 1, y, 3)
      block('#fff4d2', x, y - 1, 1, 3)
    }
  }
  for (const [x, y] of [[300, 10], [324, 21], [476, 5]]) {
    for (let i = 0; i < 8; i++) block(i < 2 ? '#fff8c5' : '#f8c3ff88', x + i * 2, y + 7 - i, 2)
  }
  // Scan lines get wider towards the horizon.
  for (let i = -24; i <= 24; i++) {
    const r = Math.round(Math.sqrt(24.5 ** 2 - i ** 2))
    if ([2, 6, 10, 11, 15, 16, 20, 21, 22].includes(i)) continue
    const fill = light ? '#fffde5' : ['#fff8bd','#ffe59a','#ffca86','#ffad7f','#ff897e','#ff637f','#fc5385'][Math.floor((i+24)/7)]
    block(fill, sun - r, 42 + i, r * 2)
  }
  for (let i = 0; i < 28; i++) {
    const x = random(width), y = 22 + random(38), size = random(32) + 7
    const fill = light ? '#ffffff80' : ['#fa82aa80', '#c961bf88', '#ffafaf77'][random(3)]
    block(fill, x, y, size)
    block(fill, x + 6, y - 2, Math.floor(size / 2), 2)
    block(fill, x - 7, y + 2, 10)
  }

  const blue = light ? '#e7fbff' : '#57edff', hot = light ? '#ffbdd5' : '#ff61bc'
  const layers = light
    ? [['#ceabcf','#ddb4cf'], ['#8a81bd','#a388c6'], ['#4d508a','#696ca3'], ['#26294c','#43476b']]
    : [['#923e94','#af4da0'], ['#502582','#773090'], ['#231750','#402171'], ['#10102b','#211949']]
  const lights = [hot,blue,'#a884ff','#7496ff','#ffaf85']
  function tower(x: number, w: number, y: number, layer: number) {
    const [shade, face] = layers[layer]
    const lit = lights[random(lights.length)]
    const side = x < sun ? x + w - 3 : x
    block(shade, x, y, w, height - y)
    block(face, side, y, 3, height - y)
    block(face, x + 2, y - 2, Math.max(1, w-4), 2)
    if (random(3) === 0) {
      const aerial = random(8) + 4
      block(shade, x + 3, y - aerial, 1, aerial)
      block(hot, x + 3, y - aerial)
    }
    if (layer < 1) return
    if (y < 46) {
      block(lit, x, y, w)
      block(lit, side+1, y+3, 1, random(12)+6)
    }
    const win = random(3) + 1
    for (let b = y + 3; b < height; b+=3) {
      for (let a = x + 1; a < x + w - win; a+=win+1) {
        const on = random(12)
        if (on < 7) block(on < 4 ? face : on === 4 ? lights[random(5)] : lit, a, b, win)
      }
    }
  }
  for (let layer = 0; layer < 4; layer++) {
    for (let x = 4; x < width;) {
      const w = 4 + random(7) + layer * 2
      const y = 53 + layer * 8 - random(14) + Math.max(0, 10 - Math.floor(Math.abs(x-sun)/4))
      tower(x, w, y, layer)
      x += w + random(3)
    }
    if (layer === 2) {
      for (const [x,w,y] of [[262,17,43],[282,10,54],[310,13,32],[325,16,48],[358,11,42],
        [445,14,36],[458,10,49],[472,18,25],[490,11,39],[535,16,32],[551,12,18]]) tower(x,w,y,2)
      for (const [x,y] of [[316,32],[480,25]]) {
        block(layers[2][0],x-3,y-6,7,5)
        block(blue,x-3,y-6,7)
        block(layers[2][0],x,y-15,1,9)
        block(hot,x,y-15,1,2)
      }
      for (let y=33; y<57; y+=4) block(hot, 485, y, 4, 2)
    }
  }
  // Rooftops, overhead wires and the observer.
  const ink = light ? '#202046' : '#09091f'
  for (const h of [0,4]) {
    for (let x = 494; x < width; x++) {
      const d = x - 537
      block(ink, x, 14 + h + .39*Math.abs(d) - .006*d*d, 1, 1)
    }
  }
  block(ink,536,7,2,77)
  for (const y of [13,17]) block(ink,531,y,12)
  block(ink,496,74,64,16)
  block(ink,490,74,70,3)
  block('#bd75ff',490,74,70)
  block('#ff82a7',491,75,16)
  for(let x=497; x<560; x+=12) block('#865ddd',x,79,6,1)
  // Cat silhouette with a rim lit by the skyline.
  const cat = [
    'x         x', 'xx       xx', 'xxx     xxx', 'xxxxxxxxxxx',
    'xxxxxxxxxxx', 'xxxxxxxxxxx', 'xxxxxxxxxxx', ' xxxxxxxxx ',
    '  xxxxxxx  ', '  xxxxxxx  ', ' xxxxxxxxx ', ' xxxxxxxxxx',
    'xxxxxxxxxxx', 'xxxxxxxxxxxx', 'xxxxxxxxxxxx', 'xxxxxxxxxxxx',
  ]
  cat.forEach((line,y) => {
    const x=line.indexOf('x')
    block('#fd8bd5',508+x,59+y)
    for (let i=x;i<line.length;i++) if (line[i]==='x') block(ink,509+i,59+y)
  })
  block(ink,519,73,7,3)
  block(ink,524,75,3,8)
  block(ink,521,82,5,2)
  block(blue,511,67,7)
}
</script>

<template>
  <canvas ref="canvas" width="560" height="90" aria-hidden="true" />
</template>
