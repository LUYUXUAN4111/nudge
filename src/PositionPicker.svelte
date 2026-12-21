<script>
  // 提醒位置选择器：显示器下拉 + 位置预设 + 可拖动的迷你屏幕。全局设置和单条提醒的"单独设置"共用。
  import { t } from './i18n.svelte.js'
  import Select from './Select.svelte'

  let { x = $bindable(), y = $bindable(), monitor = $bindable(), monitors = [] } = $props()

  // 位置是 0~1 的比例：0 贴左/上边缘，1 贴右/下边缘，0.5 居中（与后端一致）
  const EDGE_SNAP = 0.08
  const PRESETS = [
    { key: 'posTL', x: 0, y: 0 },
    { key: 'posTR', x: 1, y: 0 },
    { key: 'posBL', x: 0, y: 1 },
    { key: 'posBR', x: 1, y: 1 },
    { key: 'posL', x: 0, y: 0.5 },
    { key: 'posR', x: 1, y: 0.5 },
    { key: 'posC', x: 0.5, y: 0.5 },
  ]
  const slideDir = $derived(
    x <= EDGE_SNAP ? 'left'
      : x >= 1 - EDGE_SNAP ? 'right'
      : y <= EDGE_SNAP ? 'top'
      : y >= 1 - EDGE_SNAP ? 'bottom'
      : 'center',
  )
  const slideText = $derived(
    t({ left: 'slideLeft', right: 'slideRight', top: 'slideTop', bottom: 'slideBottom', center: 'slideCenter' }[slideDir]),
  )

  let screenEl
  let dragging = $state(false)
  const GHOST = { w: 40, h: 22, inset: 8 }
  const clamp01 = (v) => Math.min(1, Math.max(0, v))
  // 靠近边缘或中线时吸附，方便精确摆放
  const snap = (v) => {
    for (const t of [0, 0.5, 1]) if (Math.abs(v - t) < 0.06) return t
    return Math.round(v * 1000) / 1000
  }
  function setPos(e) {
    const r = screenEl.getBoundingClientRect()
    const k = r.width / screenEl.offsetWidth || 1 // 界面被放大时，矩形是放大后的像素，常量要同比放大
    const spanX = r.width - (GHOST.w + GHOST.inset * 2) * k
    const spanY = r.height - (GHOST.h + GHOST.inset * 2) * k
    x = snap(clamp01((e.clientX - r.left - (GHOST.inset + GHOST.w / 2) * k) / spanX))
    y = snap(clamp01((e.clientY - r.top - (GHOST.inset + GHOST.h / 2) * k) / spanY))
  }
  function onKey(e) {
    const step = e.shiftKey ? 0.2 : 0.05
    const d = { ArrowLeft: [-step, 0], ArrowRight: [step, 0], ArrowUp: [0, -step], ArrowDown: [0, step] }[e.key]
    if (!d) return
    e.preventDefault()
    x = snap(clamp01(x + d[0]))
    y = snap(clamp01(y + d[1]))
  }
  const near = (a, b) => Math.abs(a - b) < 0.001
  // 位置下拉框：命中预设就显示预设名，手动拖到别处则显示"自定义"
  const presetValue = $derived(
    String(PRESETS.findIndex((p) => near(x, p.x) && near(y, p.y))),
  )
  function onPresetChange(v) {
    const p = PRESETS[Number(v)]
    if (p) {
      x = p.x
      y = p.y
    }
  }
  // 已保存的显示器当前未连接时，仍要在下拉里有一项，避免显示空白
  const monitorOptions = $derived([
    { value: 'cursor', label: t('monCursor') },
    { value: 'primary', label: t('monPrimary') },
    ...monitors.map((m) => ({ value: m.id, label: t('monLabel', { n: m.index, w: m.width, h: m.height }) })),
    ...(monitorMissing ? [{ value: monitor, label: t('monMissing') }] : []),
  ])
  const positionOptions = $derived([
    ...PRESETS.map((p, i) => ({ value: String(i), label: t(p.key) })),
    ...(presetValue === '-1' ? [{ value: '-1', label: t('posCustom'), disabled: true }] : []),
  ])
  const monitorMissing = $derived(
    !['cursor', 'primary'].includes(monitor) && !monitors.some((m) => m.id === monitor),
  )

  // 迷你屏幕按所选显示器的宽高比绘制（"鼠标所在屏幕"时用主显示器的比例）
  const screenRatio = $derived.by(() => {
    const sel =
      monitors.find((m) => m.id === monitor) ?? monitors.find((m) => m.primary) ?? monitors[0]
    return sel ? Math.min(3, Math.max(0.5, sel.width / sel.height)) : 16 / 9
  })
</script>

<div class="picker">
  <div class="selects">
    {#if monitors.length > 1}
      <div class="sel">
        <span>{t('display')}</span>
        <Select label={t('displayAria')} value={monitor} options={monitorOptions} onchange={(v) => (monitor = v)} />
      </div>
    {/if}
    <div class="sel">
      <span>{t('position')}</span>
      <Select label={t('positionPresetAria')} value={presetValue} options={positionOptions} onchange={(v) => onPresetChange(v)} />
    </div>
  </div>
  <div
    class="screen"
    style="--ratio: {screenRatio}"
    bind:this={screenEl}
    role="slider"
    tabindex="0"
    aria-label={t('positionSliderAria')}
    aria-valuetext={slideText}
    aria-valuenow={Math.round(x * 100)}
    onpointerdown={(e) => { dragging = true; screenEl.setPointerCapture(e.pointerId); setPos(e) }}
    onpointermove={(e) => dragging && setPos(e)}
    onpointerup={() => (dragging = false)}
    onpointercancel={() => (dragging = false)}
    onkeydown={onKey}
  >
    <span class="guide v"></span><span class="guide h"></span>
    <div class="card-ghost" class:dragging
      style="left: calc({GHOST.inset}px + {x} * (100% - {GHOST.w + GHOST.inset * 2}px)); top: calc({GHOST.inset}px + {y} * (100% - {GHOST.h + GHOST.inset * 2}px))"></div>
    <span class="dock"></span>
  </div>
  <div class="slide-note">{slideText}</div>
</div>

<style>
  .slide-note { margin-top: 8px; text-align: center; font-size: 11.5px; color: var(--text-soft); }
  .selects { display: flex; gap: 10px; margin-top: 12px; }
  .sel { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 5px; }
  .sel > span { font-size: 11.5px; color: var(--text-soft); padding-left: 2px; }
  .screen { position: relative; height: 132px; width: min(100%, calc(132px * var(--ratio))); margin: 12px auto 0; border-radius: 12px; cursor: crosshair; touch-action: none;
    background:
      linear-gradient(160deg, color-mix(in srgb, var(--accent) 10%, transparent), color-mix(in srgb, var(--accent-2) 8%, transparent)),
      var(--chip);
    border: 1px solid var(--card-border); overflow: hidden; }
  .screen:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }
  .guide { position: absolute; background: color-mix(in srgb, var(--text-soft) 28%, transparent); pointer-events: none; }
  .guide.v { left: 50%; top: 0; bottom: 0; width: 1px; }
  .guide.h { top: 50%; left: 0; right: 0; height: 1px; }
  .dock { position: absolute; left: 12%; right: 12%; bottom: 4px; height: 4px; border-radius: 2px; background: var(--track); opacity: 0.6; pointer-events: none; }
  .card-ghost { position: absolute; width: 40px; height: 22px; border-radius: 7px; background: var(--accent-grad);
    box-shadow: 0 6px 16px rgba(61,123,255,0.45); pointer-events: none; transition: left 0.18s ease, top 0.18s ease, transform 0.15s; }
  .card-ghost.dragging { transition: transform 0.15s; transform: scale(1.1); }

</style>
