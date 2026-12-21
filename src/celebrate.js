import './fonts.css'
import { t as tr, setLang, resolveLang } from './i18n.svelte.js'
// 达成每日目标的庆祝动画。
// 中央的 🎉 和文字是 CSS 动画（见 celebrate.html）；这里只负责画布上的粒子：
// 约 0.55 秒时从屏幕中央炸开，约 1.1 秒时再从底部两角各补一发。窗口由后端在几秒后关闭。
//
// 性能要点（大屏上也要流畅）：
//  - 表情预先渲染成小图，每帧只 drawImage，不再每帧现场绘制彩色字体
//  - 画布内部分辨率按屏幕大小降到约 1600 宽，再拉伸显示
//  - 每个粒子只用一次 setTransform，不用 save/restore
const params = new URLSearchParams(location.search)
const cups = params.get('cups')
const goal = params.get('goal')
// 语言由后端通过地址参数传来
setLang(params.get('lang') ?? resolveLang('auto'))
document.querySelector('.l1').textContent = tr('celebrateTitle', { title: params.get('title') ?? '' })
if (cups && goal) document.getElementById('l2').textContent = tr('celebrateSub', { cups, goal })

const canvas = document.getElementById('c')
const ctx = canvas.getContext('2d', { alpha: true })
let W = 0 // CSS 像素
let H = 0
let S = 1 // 画布内部像素 / CSS 像素
function resize() {
  W = window.innerWidth
  H = window.innerHeight
  S = Math.min(window.devicePixelRatio || 1, 1600 / Math.max(W, 1))
  canvas.width = Math.max(1, Math.round(W * S))
  canvas.height = Math.max(1, Math.round(H * S))
}
resize()
window.addEventListener('resize', resize)

const COLORS = ['#ff4d6d', '#ffb703', '#3d7bff', '#22d3ee', '#7bd88f', '#c77dff', '#ff8fab', '#ffd166']
const EMOJIS = ['🎉', '🎊', '✨', '💧', '⭐', '🥳']
const rand = (a, b) => a + Math.random() * (b - a)
const pick = (arr) => arr[Math.floor(Math.random() * arr.length)]

// 表情预渲染成精灵图
const SPRITE = 72
const sprites = EMOJIS.map((e) => {
  const c = document.createElement('canvas')
  c.width = c.height = SPRITE
  const g = c.getContext('2d')
  g.font = `${SPRITE * 0.8}px "Segoe UI Emoji","Apple Color Emoji","Noto Color Emoji",sans-serif`
  g.textAlign = 'center'
  g.textBaseline = 'middle'
  g.fillText(e, SPRITE / 2, SPRITE / 2 + SPRITE * 0.04)
  return c
})

const particles = []
function burst(x, y, count, { angle = 0, spread = Math.PI * 2, speed = [350, 1300], emojiRatio = 0.2 } = {}) {
  const k = Math.min(W, H) / 900 // 按屏幕大小缩放速度和粒子尺寸
  const sz = Math.max(0.8, k)
  for (let i = 0; i < count; i++) {
    const a = angle + rand(-spread / 2, spread / 2)
    const v = rand(speed[0], speed[1]) * k
    const isEmoji = Math.random() < emojiRatio
    particles.push({
      x, y,
      vx: Math.cos(a) * v,
      vy: Math.sin(a) * v,
      rot: rand(0, Math.PI * 2),
      vr: rand(-9, 9),
      size: isEmoji ? rand(24, 46) * sz : rand(7, 14) * sz,
      sprite: isEmoji ? pick(sprites) : null,
      color: pick(COLORS),
      wobble: rand(0, Math.PI * 2),
      life: 0,
      ttl: rand(2.2, 3.4),
    })
  }
}

const GRAVITY = 1500
const DRAG = 0.55 // 每秒保留的速度比例：粒子先快后慢
let t = 0
let exploded = false
let corners = false
let last = 0

function step(dt) {
  t += dt
  if (t >= 0.55 && !exploded) {
    exploded = true
    burst(W / 2, H / 2, 130)
  }
  if (t >= 1.1 && !corners) {
    corners = true
    // 两个底角各向上斜着补一发，像拉响礼炮
    burst(0, H, 60, { angle: -Math.PI / 4, spread: Math.PI / 4, speed: [700, 1700] })
    burst(W, H, 60, { angle: (-3 * Math.PI) / 4, spread: Math.PI / 4, speed: [700, 1700] })
  }
  const drag = Math.pow(DRAG, dt)
  for (let i = particles.length - 1; i >= 0; i--) {
    const p = particles[i]
    p.life += dt
    if (p.life >= p.ttl || p.y > H + 80) {
      // 用末尾元素顶替，O(1) 删除
      particles[i] = particles[particles.length - 1]
      particles.pop()
      continue
    }
    p.vx *= drag
    p.vy = p.vy * drag + GRAVITY * dt
    p.x += p.vx * dt
    p.y += p.vy * dt
    p.rot += p.vr * dt
    p.wobble += dt * 8
  }
}

function draw() {
  ctx.setTransform(1, 0, 0, 1, 0, 0)
  ctx.clearRect(0, 0, canvas.width, canvas.height)
  let alpha = 1
  for (const p of particles) {
    const rem = p.ttl - p.life
    const a = rem < 0.6 ? Math.max(0, rem / 0.6) : 1
    if (a !== alpha) {
      ctx.globalAlpha = a
      alpha = a
    }
    const cos = Math.cos(p.rot) * S
    const sin = Math.sin(p.rot) * S
    if (p.sprite) {
      ctx.setTransform(cos, sin, -sin, cos, p.x * S, p.y * S)
      ctx.drawImage(p.sprite, -p.size / 2, -p.size / 2, p.size, p.size)
    } else {
      // 彩纸：长方形，随翻转（wobble）压扁，模拟翻面
      const f = Math.cos(p.wobble)
      ctx.setTransform(cos, sin, -sin * f, cos * f, p.x * S, p.y * S)
      ctx.fillStyle = p.color
      ctx.fillRect(-p.size / 2, -p.size / 4, p.size, p.size / 2)
    }
  }
  ctx.globalAlpha = 1
}

function frame(now) {
  const dt = Math.min(0.05, (now - last) / 1000)
  last = now
  step(dt)
  draw()
  if (t < 5) requestAnimationFrame(frame)
  else {
    ctx.setTransform(1, 0, 0, 1, 0, 0)
    ctx.clearRect(0, 0, canvas.width, canvas.height)
  }
}

if (params.has('bench')) {
  // 基准测试：不走 rAF，直接同步跑 N 帧，量每帧 JS 耗时（粒子最多的阶段）
  window.__bench = (frames = 120) => {
    t = 1.2
    exploded = corners = false
    particles.length = 0
    step(0.016) // 触发两次爆炸
    let max = 0
    let sum = 0
    let peak = particles.length
    for (let i = 0; i < frames; i++) {
      const s = performance.now()
      step(0.016)
      draw()
      const d = performance.now() - s
      sum += d
      if (d > max) max = d
    }
    return { avgMs: +(sum / frames).toFixed(3), maxMs: +max.toFixed(2), peakParticles: peak, canvas: `${canvas.width}x${canvas.height}`, css: `${W}x${H}` }
  }
} else {
  requestAnimationFrame((n) => {
    last = n
    requestAnimationFrame(frame)
  })
}
