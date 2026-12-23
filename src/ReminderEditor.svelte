<script>
  // 提醒编辑器：新建 / 修改一条自定义提醒。整页替换主内容显示，保存或返回后回到列表。
  import { t } from './i18n.svelte.js'
  import logoUrl from './logo.png'
  import PositionPicker from './PositionPicker.svelte'
  import Select from './Select.svelte'
  import TopBar from './TopBar.svelte'
  import { invoke } from '@tauri-apps/api/core'

  let { item, isNew, onsave, oncancel, ondelete, ontest } = $props()

  let monitors = $state([])
  invoke('list_monitors').then((m) => (monitors = m)).catch(() => {})

  // 本地副本：点保存才提交，点返回就丢弃
  let r = $state({ ...item, days: [...item.days] })
  let confirmDelete = $state(false)
  let confirmTimer

  const KINDS = ['interval', 'daily', 'once']
  const ICONS = ['💧', '🏃', '🎉', '🍽️', '✈️', '🐾', '👀', '⏰', '📌', '💊', '📞', '🧘', '🚶', '💻']
  const INTERVAL_PRESETS = [20, 30, 60, 90]
  const SNOOZE_PRESETS = [5, 10, 30]
  const ARCHIVE_OPTIONS = $derived(
    [0, 7, 30, 90, 365].map((d) => ({ value: String(d), label: d === 0 ? t('archNever') : t('archAfter', { n: d }) })),
  )
  const GOAL_PRESETS = [4, 6, 8, 10]
  const IDLE_PRESETS = [3, 5, 10]

  function toggleDay(i) {
    r.days = r.days.includes(i) ? r.days.filter((d) => d !== i) : [...r.days, i].sort()
  }
  function bump(key, delta, max) {
    r[key] = Math.min(max, Math.max(1, Number(r[key] || 1) + delta))
  }

  const today = () => {
    const d = new Date()
    return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`
  }
  // 一次性提醒选了已经过去的时间：保存后会立刻提醒，先告诉用户
  const isPast = $derived.by(() => {
    if (r.kind !== 'once' || !r.date || !r.time) return false
    return new Date(`${r.date}T${r.time}`).getTime() < Date.now()
  })
  const goalOn = $derived(Number(r.goal) > 0)
  const toggleGoal = () => (r.goal = goalOn ? 0 : 8)
  const titleOk = $derived(r.title.trim().length > 0)
  const timingOk = $derived(
    r.kind === 'interval' ? Number(r.intervalMin) >= 1 : /^\d{2}:\d{2}$/.test(r.time || '') && (r.kind !== 'once' || !!r.date),
  )
  const canSave = $derived(titleOk && timingOk && Number(r.snoozeMin) >= 1)

  // 提交给后端的内容：只保留当前类型用得到的字段；done 由后端按计划重新算
  const toPayload = () => ({
    ...r,
    intervalMin: Number(r.intervalMin) || 60,
    snoozeMin: Number(r.snoozeMin) || 10,
    days: r.kind === 'daily' ? r.days : [],
    date: r.kind === 'once' ? r.date : '',
    goal: r.kind === 'interval' ? Math.max(0, Math.min(50, Number(r.goal) || 0)) : 0,
    celebrateOverride: r.kind === 'interval' && r.celebrateOverride,
    awayOverride: r.kind === 'interval' && r.awayOverride,
    idleMin: Number(r.idleMin) || 5,
    posOverride: r.posOverride,
    archiveOverride: r.kind === 'once' && r.archiveOverride,
    archiveDays: Number(r.archiveDays) || 0,
    done: false,
  })

  function askDelete() {
    if (confirmDelete) return ondelete()
    confirmDelete = true
    clearTimeout(confirmTimer)
    confirmTimer = setTimeout(() => (confirmDelete = false), 3000)
  }
</script>

<div class="editor">
  <TopBar title={isNew ? t('editNew') : t('editEdit')} onback={oncancel} />

  <section class="card">
    <div class="seg" role="tablist">
      {#each KINDS as k}
        <button role="tab" aria-selected={r.kind === k} class:on={r.kind === k} onclick={() => (r.kind = k)}>{t('kind_' + k)}</button>
      {/each}
    </div>
    <p class="hint">{t('kindDesc_' + r.kind)}</p>
  </section>

  <section class="card">
    <label class="field">
      <span>{t('fieldTitle')}</span>
      <input type="text" maxlength="60" placeholder={t('titlePlaceholder')} bind:value={r.title} />
    </label>
    <label class="field">
      <span>{t('fieldBody')}</span>
      <textarea rows="2" maxlength="200" bind:value={r.body}></textarea>
    </label>
    <label class="field">
      <span>{t('fieldAction')}</span>
      <input type="text" maxlength="20" placeholder={t('gotIt')} bind:value={r.actionLabel} />
    </label>
    <div class="field">
      <span>{t('fieldIcon')}</span>
      <div class="icons">
        <button class:on={!r.icon} onclick={() => (r.icon = '')} title={t('iconDefault')} aria-label={t('iconDefault')}>
          <img src={logoUrl} alt="" draggable="false" />
        </button>
        {#each ICONS as ic}
          <button class:on={r.icon === ic} onclick={() => (r.icon = ic)}>{ic}</button>
        {/each}
      </div>
    </div>
  </section>

  <section class="card">
    {#if r.kind === 'interval'}
      <div class="line">
        <span class="lab">{t('every')}</span>
        <div class="stepper">
          <button aria-label={t('decrease')} onclick={() => bump('intervalMin', -5, 1440)}>−</button>
          <input type="number" min="1" max="1440" bind:value={r.intervalMin} />
          <span>{t('minUnit')}</span>
          <button aria-label={t('increase')} onclick={() => bump('intervalMin', 5, 1440)}>+</button>
        </div>
      </div>
      <div class="chips">
        {#each INTERVAL_PRESETS as m}
          <button class:on={Number(r.intervalMin) === m} onclick={() => (r.intervalMin = m)}>{t('minutesN', { n: m })}</button>
        {/each}
      </div>
    {:else}
      {#if r.kind === 'once'}
        <div class="line">
          <span class="lab">{t('date')}</span>
          <input class="pick" type="date" min={today()} bind:value={r.date} />
        </div>
      {/if}
      <div class="line" class:mt={r.kind === 'once'}>
        <span class="lab">{t('time')}</span>
        <input class="pick" type="time" bind:value={r.time} />
      </div>
      {#if r.kind === 'daily'}
        <div class="line mt"><span class="lab">{t('repeat')}</span><span class="sub">{r.days.length ? '' : t('everyDayHint')}</span></div>
        <div class="days">
          {#each t('daysShort') as name, i}
            <button class:on={r.days.includes(i)} onclick={() => toggleDay(i)}>{name}</button>
          {/each}
        </div>
      {/if}
      {#if isPast}<p class="warn">{t('pastWarn')}</p>{/if}
    {/if}
  </section>

  {#if r.kind === 'interval'}
    <section class="card">
      <div class="line">
        <div>
          <div class="lab">{t('goalLabel')}</div>
          <div class="sub">{t('goalSub')}</div>
        </div>
        <button class="switch" class:on={goalOn} role="switch" aria-checked={goalOn} aria-label={t('goalLabel')} onclick={toggleGoal}><i></i></button>
      </div>
      {#if goalOn}
        <div class="line mt">
          <span class="sub">{t('goalPerDay')}</span>
          <div class="stepper">
            <button aria-label={t('decrease')} onclick={() => bump('goal', -1, 50)}>−</button>
            <input type="number" min="1" max="50" bind:value={r.goal} />
            <span>{t('timesUnit')}</span>
            <button aria-label={t('increase')} onclick={() => bump('goal', 1, 50)}>+</button>
          </div>
        </div>
        <div class="chips">
          {#each GOAL_PRESETS as m}
            <button class:on={Number(r.goal) === m} onclick={() => (r.goal = m)}>{t('timesN', { n: m })}</button>
          {/each}
        </div>
        <div class="party-head">
          <span class="lab">{t('partyLabel')}</span>
          <button class="party-preview" onclick={() => invoke('preview_celebration', { title: r.title.trim() || null, goal: Number(r.goal) || null })}>{t('preview')}</button>
        </div>
        <div class="seg tight">
          <button class:on={!r.celebrateOverride} onclick={() => (r.celebrateOverride = false)}>{t('awayGlobal')}</button>
          <button class:on={r.celebrateOverride} onclick={() => (r.celebrateOverride = true)}>{t('awayOwn')}</button>
        </div>
        {#if r.celebrateOverride}
          <div class="line mt">
            <span class="sub">{t('partyEnable')}</span>
            <button class="switch" class:on={r.celebrate} role="switch" aria-checked={r.celebrate} aria-label={t('partyEnable')} onclick={() => (r.celebrate = !r.celebrate)}><i></i></button>
          </div>
        {/if}
      {/if}
    </section>

    <section class="card">
      <div class="lab">{t('awayLabel')}</div>
      <div class="sub">{t('awaySub')}</div>
      <div class="seg tight">
        <button class:on={!r.awayOverride} onclick={() => (r.awayOverride = false)}>{t('awayGlobal')}</button>
        <button class:on={r.awayOverride} onclick={() => (r.awayOverride = true)}>{t('awayOwn')}</button>
      </div>
      {#if r.awayOverride}
        <div class="line mt">
          <span class="sub">{t('awayEnable')}</span>
          <button class="switch" class:on={r.awayDetect} role="switch" aria-checked={r.awayDetect} aria-label={t('awayEnable')} onclick={() => (r.awayDetect = !r.awayDetect)}><i></i></button>
        </div>
        {#if r.awayDetect}
          <div class="line mt">
            <span class="sub">{t('idleOver')}</span>
            <div class="stepper">
              <button aria-label={t('decrease')} onclick={() => bump('idleMin', -1, 240)}>−</button>
              <input type="number" min="1" max="240" bind:value={r.idleMin} />
              <span>{t('minUnit')}</span>
              <button aria-label={t('increase')} onclick={() => bump('idleMin', 1, 240)}>+</button>
            </div>
          </div>
          <div class="chips">
            {#each IDLE_PRESETS as m}
              <button class:on={Number(r.idleMin) === m} onclick={() => (r.idleMin = m)}>{t('minutesN', { n: m })}</button>
            {/each}
          </div>
        {/if}
      {/if}
    </section>
  {/if}

  {#if r.kind === 'once'}
    <section class="card raise">
      <div class="lab">{t('archiveDelete')}</div>
      <div class="sub">{t('archiveOwnSub')}</div>
      <div class="seg tight">
        <button class:on={!r.archiveOverride} onclick={() => (r.archiveOverride = false)}>{t('awayGlobal')}</button>
        <button class:on={r.archiveOverride} onclick={() => (r.archiveOverride = true)}>{t('awayOwn')}</button>
      </div>
      {#if r.archiveOverride}
        <div class="line mt">
          <span class="sub">{t('archiveAfterLabel')}</span>
          <div class="arch-sel">
            <Select label={t('archiveDelete')} value={String(r.archiveDays)} options={ARCHIVE_OPTIONS} onchange={(v) => (r.archiveDays = Number(v))} />
          </div>
        </div>
      {/if}
    </section>
  {/if}

  <section class="card">
    <div class="lab">{t('posLabel')}</div>
    <div class="sub">{t('posSub')}</div>
    <div class="seg tight">
      <button class:on={!r.posOverride} onclick={() => (r.posOverride = false)}>{t('awayGlobal')}</button>
      <button class:on={r.posOverride} onclick={() => (r.posOverride = true)}>{t('awayOwn')}</button>
    </div>
    {#if r.posOverride}
      <PositionPicker bind:x={r.posX} bind:y={r.posY} bind:monitor={r.monitor} {monitors} />
    {/if}
  </section>

  <section class="card">
    <div class="line">
      <div>
        <div class="lab">{t('snoozeLabel')}</div>
        <div class="sub">{t('snoozeSub')}</div>
      </div>
      <div class="stepper">
        <button aria-label={t('decrease')} onclick={() => bump('snoozeMin', -5, 240)}>−</button>
        <input type="number" min="1" max="240" bind:value={r.snoozeMin} />
        <span>{t('minUnit')}</span>
        <button aria-label={t('increase')} onclick={() => bump('snoozeMin', 5, 240)}>+</button>
      </div>
    </div>
    <div class="chips">
      {#each SNOOZE_PRESETS as m}
        <button class:on={Number(r.snoozeMin) === m} onclick={() => (r.snoozeMin = m)}>{t('minutesN', { n: m })}</button>
      {/each}
    </div>
  </section>

  <div class="actions">
    {#if !isNew}
      <button class="danger" class:armed={confirmDelete} onclick={askDelete}>{confirmDelete ? t('deleteConfirm') : t('delete')}</button>
    {/if}
    <span class="grow"></span>
    <button class="ghost" disabled={!titleOk} onclick={() => ontest(toPayload())}>{t('test')}</button>
    <button class="primary" disabled={!canSave} onclick={() => onsave(toPayload())}>{t('save')}</button>
  </div>
</div>

<style>
  .editor { display: flex; flex-direction: column; gap: 12px; }


  .card { background: var(--card); border: 1px solid var(--card-border); border-radius: 16px; box-shadow: var(--card-shadow);
    padding: 14px 16px; backdrop-filter: blur(14px); }
  .hint { margin: 10px 0 0; font-size: 12px; color: var(--text-soft); }
  .warn { margin: 10px 0 0; font-size: 12px; color: #d9892b; }
  .sub { font-size: 12px; color: var(--text-soft); }
  .lab { font-size: 13.5px; font-weight: 600; }

  .arch-sel { width: 150px; }
  .card.raise { position: relative; z-index: 5; }
  .card.raise:has(:global(.select.open)) { z-index: 30; } /* 下拉打开时，所在卡片盖到后面所有卡片之上 */
  .seg.tight { margin-top: 10px; }
  .seg { display: flex; padding: 3px; gap: 3px; background: var(--chip); border-radius: 12px; }
  .seg button { flex: 1; padding: 7px 0; border-radius: 9px; font-size: 13px; color: var(--text-soft); transition: all 0.15s; }
  .seg button.on { background: var(--card); color: var(--text); font-weight: 650; box-shadow: 0 1px 4px rgba(31, 62, 120, 0.12); }

  .field { display: flex; flex-direction: column; gap: 6px; margin-bottom: 12px; }
  .field:last-child { margin-bottom: 0; }
  .field > span { font-size: 12px; color: var(--text-soft); }
  input[type='text'], textarea, .pick {
    font: inherit; font-size: 14px; color: var(--text); background: var(--chip); border: 1.5px solid transparent;
    border-radius: 10px; padding: 8px 10px; resize: none; color-scheme: light dark; transition: border-color 0.15s, background 0.15s;
  }
  input[type='text']:focus, textarea:focus, .pick:focus { outline: none; border-color: var(--accent); background: var(--card); }
  textarea { line-height: 1.5; }

  .icons { display: flex; flex-wrap: wrap; gap: 6px; }
  /* padding: 0 —— 按钮默认左右各 6px 内边距，emoji 比剩下的空间宽，会整体偏右 */
  .icons button { padding: 0; width: 34px; height: 34px; display: grid; place-items: center; border-radius: 10px; font-size: 18px; background: var(--chip);
    border: 1.5px solid transparent; transition: all 0.15s; }
  .icons button:hover { background: var(--chip-hover); }
  .icons button.on { border-color: var(--accent); background: var(--card); }
  .icons img { width: 22px; height: 22px; object-fit: contain; }

  .line { display: flex; align-items: center; justify-content: space-between; gap: 12px; }
  .line.mt { margin-top: 12px; }
  .party-head { display: flex; align-items: center; justify-content: space-between; gap: 12px; margin-top: 14px; padding-top: 12px; border-top: 1px solid var(--track); }
  .party-preview { flex: none; padding: 5px 14px; border-radius: 999px; font-size: 12.5px; background: var(--chip); transition: background 0.15s; }
  .party-preview:hover { background: var(--chip-hover); }
  .pick { padding: 6px 10px; font-size: 14px; }

  .switch { position: relative; width: 44px; height: 26px; border-radius: 999px; background: var(--track); transition: background 0.2s; flex: none; }
  .switch i { position: absolute; top: 3px; left: 3px; width: 20px; height: 20px; border-radius: 50%; background: var(--switch-knob);
    box-shadow: 0 2px 6px rgba(0,0,0,0.25); transition: transform 0.22s cubic-bezier(0.34, 1.4, 0.64, 1); }
  .switch.on { background: var(--switch-on); }
  .switch.on i { transform: translateX(18px); }

  .stepper { display: flex; align-items: center; gap: 6px; font-size: 12px; color: var(--text-soft); }
  .stepper button { width: 28px; height: 28px; border-radius: 9px; background: var(--chip); font-size: 16px; line-height: 1; transition: background 0.15s; }
  .stepper button:hover { background: var(--chip-hover); }
  .stepper input { width: 44px; text-align: center; font: inherit; font-size: 15px; font-weight: 650; color: var(--text); background: transparent;
    border: none; border-bottom: 1.5px solid var(--track); padding: 2px 0; -moz-appearance: textfield; }
  .stepper input::-webkit-inner-spin-button { appearance: none; margin: 0; }
  .stepper input:focus { outline: none; border-bottom-color: var(--accent); }

  .chips, .days { display: flex; gap: 8px; margin-top: 12px; flex-wrap: wrap; }
  .chips button, .days button { padding: 6px 12px; font-size: 12.5px; border-radius: 999px; background: var(--chip); color: var(--text-soft); transition: all 0.15s; }
  .days button { min-width: 40px; padding: 6px 0; flex: 1; }
  .chips button:hover, .days button:hover { background: var(--chip-hover); }
  .chips button.on, .days button.on { background: var(--accent-grad); color: #fff; box-shadow: 0 4px 12px rgba(61, 123, 255, 0.35); }

  .actions { display: flex; align-items: center; gap: 10px; padding-bottom: 4px; }
  .grow { flex: 1; }
  .actions button { padding: 9px 18px; border-radius: 999px; font-size: 13.5px; font-weight: 600; transition: all 0.15s; }
  .ghost { background: var(--chip); color: var(--text); }
  .ghost:hover:not(:disabled) { background: var(--chip-hover); }
  .primary { background: var(--accent-grad); color: #fff; box-shadow: 0 4px 12px rgba(61, 123, 255, 0.3); }
  .primary:active:not(:disabled) { transform: scale(0.97); }
  .actions button:disabled { opacity: 0.45; cursor: default; box-shadow: none; }
  .danger { background: transparent; color: #e5484d; padding: 9px 12px !important; }
  .danger:hover, .danger.armed { background: rgba(229, 72, 77, 0.12); }
</style>
