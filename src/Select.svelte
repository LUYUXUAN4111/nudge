<script>
  // 自绘下拉框：系统自带的弹出菜单样式改不了，这里用主题色画一个，并支持键盘操作
  let { value, options, onchange, label = '' } = $props()

  let open = $state(false)
  let up = $state(false) // 下方放不下时向上弹出
  let active = $state(-1)
  let root
  let btn

  const current = $derived(options.find((o) => o.value === value))
  const enabled = (i) => options[i] && !options[i].disabled

  function openMenu() {
    // 估算菜单高度（每项约 36px），下方空间不够、上方更宽松就向上弹
    const r = root.getBoundingClientRect()
    const need = Math.min(options.length * 36 + 14, 360)
    up = innerHeight - r.bottom < need + 12 && r.top > innerHeight - r.bottom
    open = true
    active = Math.max(0, options.findIndex((o) => o.value === value))
  }
  function pick(o) {
    if (o.disabled) return
    onchange(o.value)
    open = false
    btn?.focus()
  }
  function move(dir) {
    let i = active
    for (let n = 0; n < options.length; n++) {
      i = (i + dir + options.length) % options.length
      if (enabled(i)) break
    }
    active = i
  }
  function onKey(e) {
    if (!open) {
      if (['ArrowDown', 'ArrowUp', 'Enter', ' '].includes(e.key)) {
        e.preventDefault()
        openMenu()
      }
      return
    }
    if (e.key === 'ArrowDown') (e.preventDefault(), move(1))
    else if (e.key === 'ArrowUp') (e.preventDefault(), move(-1))
    else if (e.key === 'Enter' || e.key === ' ') (e.preventDefault(), enabled(active) && pick(options[active]))
    else if (e.key === 'Escape' || e.key === 'Tab') open = false
  }

  // 点到下拉框外面就关闭
  $effect(() => {
    if (!open) return
    const close = (e) => {
      if (!root?.contains(e.target)) open = false
    }
    window.addEventListener('pointerdown', close, true)
    return () => window.removeEventListener('pointerdown', close, true)
  })
</script>

<div class="select" class:open bind:this={root}>
  <button
    type="button"
    class="trigger"
    bind:this={btn}
    aria-haspopup="listbox"
    aria-expanded={open}
    aria-label={label}
    onclick={() => (open ? (open = false) : openMenu())}
    onkeydown={onKey}
  >
    <span class="txt">{current?.label ?? '—'}</span>
    <svg class="chev" width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="3" stroke-linecap="round" stroke-linejoin="round"><path d="M6 9l6 6 6-6" /></svg>
  </button>

  {#if open}
    <ul class="menu" class:up role="listbox" aria-label={label}>
      {#each options as o, i (o.value)}
        <!-- svelte-ignore a11y_click_events_have_key_events -->
        <li
          role="option"
          tabindex="-1"
          aria-selected={o.value === value}
          aria-disabled={o.disabled}
          class:act={i === active}
          class:sel={o.value === value}
          class:disabled={o.disabled}
          onpointerenter={() => enabled(i) && (active = i)}
          onclick={() => pick(o)}
        >
          <span class="otxt">{o.label}</span>
          {#if o.value === value}
            <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="3" stroke-linecap="round" stroke-linejoin="round"><path d="M5 12.5l4.5 4.5L19 7.5" /></svg>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
</div>

<style>
  .select { position: relative; }
  .trigger { width: 100%; display: flex; align-items: center; justify-content: space-between; gap: 8px; text-align: left;
    font-size: 12.5px; color: var(--text); background: var(--chip); border: 1px solid transparent; border-radius: 10px;
    padding: 8px 12px; transition: background 0.15s, border-color 0.15s; }
  .trigger:hover { background: var(--chip-hover); }
  .trigger:focus-visible { outline: none; border-color: var(--accent); }
  .open .trigger { background: var(--chip-hover); border-color: var(--accent); }
  .txt { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .chev { flex: none; color: var(--text-soft); transition: transform 0.2s ease; }
  .open .chev { transform: rotate(180deg); color: var(--accent); }

  .menu { position: absolute; z-index: 30; left: 0; right: 0; top: calc(100% + 6px); margin: 0; padding: 5px; list-style: none;
    border-radius: 12px; background: var(--menu-bg); border: 1px solid var(--card-border);
    -webkit-backdrop-filter: blur(18px) saturate(1.4); backdrop-filter: blur(18px) saturate(1.4);
    box-shadow: 0 14px 34px rgba(20, 40, 90, 0.2), 0 2px 8px rgba(20, 40, 90, 0.1);
    transform-origin: top center; animation: menu-in 0.16s cubic-bezier(0.2, 0.8, 0.3, 1); }
  .menu.up { top: auto; bottom: calc(100% + 6px); transform-origin: bottom center; animation-name: menu-in-up; }
  @keyframes menu-in-up { from { opacity: 0; transform: translateY(4px) scale(0.97); } to { opacity: 1; transform: none; } }
  li { display: flex; align-items: center; justify-content: space-between; gap: 8px; padding: 8px 10px; border-radius: 8px;
    font-size: 12.5px; color: var(--text); cursor: pointer; transition: background 0.1s; }
  li.act { background: var(--chip-hover); }
  li.sel { color: var(--accent); font-weight: 600; }
  li.disabled { opacity: 0.45; cursor: default; }
  .otxt { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  @keyframes menu-in { from { opacity: 0; transform: translateY(-4px) scale(0.97); } to { opacity: 1; transform: none; } }
</style>
