<script>
  import { invoke } from '@tauri-apps/api/core'
  import { getCurrentWindow } from '@tauri-apps/api/window'
  import { LogicalSize } from '@tauri-apps/api/dpi'
  import { listen } from '@tauri-apps/api/event'
  import { onMount, onDestroy } from 'svelte'
  import { fly } from 'svelte/transition'
  import { cubicOut } from 'svelte/easing'
  import { getVersion } from '@tauri-apps/api/app'
  import Select from './Select.svelte'
  import PositionPicker from './PositionPicker.svelte'
  import TopBar from './TopBar.svelte'
  import logoUrl from './logo.png'
  import ReminderEditor from './ReminderEditor.svelte'
  import { t, setLang, resolveLang, LANGUAGES, LANGUAGE_NAMES } from './i18n.svelte.js'

  const appWindow = getCurrentWindow()

  let settings = $state({
    monitoring: true,
    awayDetect: true,
    idleThresholdMin: 5,
    fullscreenDnd: true,
    posX: 1,
    posY: 1,
    monitor: 'cursor',
    archiveDays: 0,
    soundEnabled: true,
    sound: 'chime',
    soundVolume: 60,
    autostart: false,
    language: 'auto',
    theme: 'auto',
    celebrate: true,
  })
  let monitors = $state([])
  let toast = $state({ text: '', kind: 'ok', show: false })
  let ready = false
  let lastJson = ''
  let pending = null // 尚未写入的修改
  let saveTimer, toastTimer, unlisten

  // 窗口宽高固定，不随页面变化也不可拖拽；页面内容超出时在内部滚动（悬浮滚动条）
  const WIN_W = 440
  const MAX_H = Math.max(480, Math.floor(window.screen.availHeight - 40))
  const BASE_H = 600
  // 字体大小：小（默认）/ 中 / 大。整个界面按比例放大，窗口也随之放大
  const SIZES = { sm: 1, md: 1.12, lg: 1.25 }
  let fontSize = $state(localStorage.getItem('fontSize') in SIZES ? localStorage.getItem('fontSize') : 'sm')
  const zoom = $derived(SIZES[fontSize])
  async function applyWindowSize() {
    const w = Math.round(WIN_W * zoom)
    const h = Math.min(Math.round(BASE_H * zoom), MAX_H)
    // 先放开上下限再改尺寸，最后重新锁定，放大和缩小都不会被旧的限制卡住
    await appWindow.setMaxSize(new LogicalSize(2000, 2000))
    await appWindow.setMinSize(new LogicalSize(100, 100))
    await appWindow.setSize(new LogicalSize(w, h))
    await appWindow.setMinSize(new LogicalSize(w, h))
    await appWindow.setMaxSize(new LogicalSize(w, h))
  }
  let sizeReady = false
  $effect(() => {
    zoom
    if (sizeReady) applyWindowSize()
  })
  let headerEl, contentEl, scrollEl, resizeObs, thumbObs

  // 悬浮滚动条：不占布局宽度，只在内容确实溢出（>4px）时显示，出现/消失都不会让内容左右挪动
  let thumb = $state({ show: false, h: 0, y: 0 })
  function updateThumb() {
    if (!scrollEl) return
    const over = scrollEl.scrollHeight - scrollEl.clientHeight
    if (over <= 4) {
      thumb.show = false
      return
    }
    const trackH = scrollEl.clientHeight - 12
    const h = Math.max(28, (scrollEl.clientHeight / scrollEl.scrollHeight) * trackH)
    thumb = { show: true, h, y: (scrollEl.scrollTop / over) * (trackH - h) }
  }
  const IDLE_PRESETS = [3, 5, 10]
  const loadMonitors = async () => (monitors = await invoke('list_monitors'))

  async function reload() {
    settings = await invoke('get_settings')
    lastJson = JSON.stringify(settings)
  }

  onMount(async () => {
    const ro = new ResizeObserver(() => {
      requestAnimationFrame(updateThumb) // 下一帧再更新，避免触发 "ResizeObserver loop" 警告
    })
    ro.observe(contentEl)
    resizeObs = ro
    const ro2 = new ResizeObserver(() => {
      requestAnimationFrame(updateThumb)
    })
    ro2.observe(scrollEl)
    thumbObs = ro2
    // 窗口/网页底层背景色与页面底色一致：窗口先变高、网页还没重绘时，新露出的区域不会是黑色
    const darkMq = window.matchMedia('(prefers-color-scheme: dark)')
    const paintBg = () => appWindow.setBackgroundColor(darkMq.matches ? '#0b1220' : '#eef3fb')
    paintBg()
    darkMq.addEventListener('change', paintBg)
    // 宽高固定，不允许手动拖拽
    await applyWindowSize()
    sizeReady = true
    await appWindow.setResizable(false)
    await reload()
    loadMonitors()
    loadReminders()
    winFocused = await appWindow.isFocused().catch(() => true)
    unlistenFocus = await appWindow.onFocusChanged(({ payload }) => {
      winFocused = payload
      if (payload) loadEtas()
    })
    unlistenTick = await listen('tick', loadEtas) // 后端每走一秒通知一次，界面的计时全部以它为准
    ready = true
    // 托盘菜单里切换监测开关时，设置页同步刷新
    unlisten = await listen('settings-changed', reload)
    unlistenReminders = await listen('reminders-changed', loadReminders) // 一次性提醒触发后状态会变
    getVersion().then((v) => (upd.current = v)).catch(() => {})
    // 新版本弹窗里点了"立即更新"
    unlistenInstall = await listen('install-update', () => {
      go('main')
      installUpdate()
    })
    unlistenProgress = await listen('update-progress', ({ payload }) => {
      if (payload.finished) {
        upd.phase = 'installing'
      } else {
        upd.phase = 'downloading'
        upd.downloaded = payload.downloaded
        upd.total = payload.total
      }
    })
    // 启动后稍等片刻静默检查一次，之后每 6 小时再查（程序常驻托盘，可能一直开着）
    updTimer = setTimeout(() => checkUpdate(false), 8000)
    updInterval = setInterval(() => checkUpdate(false), 6 * 60 * 60 * 1000)
  })
  onDestroy(() => {
    unlisten?.()
    unlistenFocus?.()
    unlistenReminders?.()
    unlistenProgress?.()
    unlistenInstall?.()
    clearTimeout(updTimer)
    unlistenTick?.()
    clearInterval(updInterval)
    resizeObs?.disconnect()
    thumbObs?.disconnect()
    clearTimeout(saveTimer)
    clearTimeout(toastTimer)
  })

  // 界面语言：跟随设置（auto 时看系统语言），同时刷新窗口标题
  $effect(() => {
    setLang(resolveLang(settings.language))
    appWindow.setTitle(t('appName')).catch(() => {})
  })

  // 修改后自动保存（防抖）
  $effect(() => {
    const snapshot = $state.snapshot(settings)
    if (!ready) return
    const json = JSON.stringify(snapshot)
    if (json === lastJson) return
    pending = { snapshot, json }
    clearTimeout(saveTimer)
    saveTimer = setTimeout(flush, 350)
  })

  async function flush() {
    clearTimeout(saveTimer)
    if (!pending) return
    const { snapshot, json } = pending
    pending = null
    try {
      await invoke('save_settings', { settings: snapshot })
      lastJson = json
      flash(t('saved'))
    } catch (e) {
      flash(t('saveFailed'), 'err', String(e))
    }
  }

  async function preview() {
    await flush() // 确保预览用的是刚改好的位置
    invoke('test_reminder')
  }

  function flash(text, kind = 'ok', detail = '') {
    toast = { text, kind, detail, show: true }
    clearTimeout(toastTimer)
    toastTimer = setTimeout(() => (toast.show = false), kind === 'err' ? 3200 : 1600)
  }

  function bump(key, delta, max = 600) {
    settings[key] = Math.min(max, Math.max(1, Number(settings[key]) + delta))
  }

  // 监测开关走单独命令：后端据此区分"手动"和"达标自动暂停"，并取消次日自动恢复的标记
  async function toggleMonitoring() {
    await invoke('set_monitoring_cmd', { on: !settings.monitoring })
    await reload()
  }
  // 有每日目标的提醒：手动 +1 / −1（达成目标的那一次会播放庆祝动画）
  async function adjustCount(r, delta) {
    await invoke('adjust_count_cmd', { id: r.id, delta })
    await loadReminders()
  }

  // ---- 我的提醒（自定义：间隔 / 定时 / 一次性）----
  let reminders = $state([])
  let view = $state('main') // 'main' 主页 | 'edit' 编辑器 | 'settings' 详细设置（都替换整个内容区）
  // 页面切换动画：进入次级页面从右滑入，返回主页从左滑入
  const RANK = { main: 0, settings: 1, edit: 1 }
  let navDir = $state(1)
  function go(v) {
    if (v === view) return
    navDir = RANK[v] < RANK[view] ? -1 : 1
    view = v
    if (scrollEl) scrollEl.scrollTop = 0
  }
  const openSettings = () => { loadMonitors(); go('settings') }
  let editing = $state(null)
  let editingNew = false
  let unlistenReminders
  const loadReminders = async () => {
    reminders = await invoke('list_reminders')
    loadEtas()
  }
  const blankReminder = () => ({
    id: crypto.randomUUID(), kind: 'interval', enabled: true, title: '', body: '', icon: '',
    intervalMin: 60, time: '09:00', days: [], date: '', snoozeMin: 10, lastFired: '', done: false,
    actionLabel: '', goal: 0, celebrateOverride: false, celebrate: true, awayOverride: false, archiveOverride: false, archiveDays: 30, posOverride: false, posX: 1, posY: 1, monitor: 'cursor', awayDetect: true, idleMin: 5, count: 0, countDate: '',
  })
  function openNew() {
    editing = blankReminder()
    if (tab !== 'all') editing.kind = tab // 在哪个标签里点的添加，就默认新建哪一类
    editingNew = true
    go('edit')
  }
  function openEdit(r) {
    editing = $state.snapshot(r)
    editingNew = false
    go('edit')
  }
  async function saveReminders(list, closeEditor = false) {
    try {
      reminders = await invoke('save_reminders', { list })
      if (closeEditor) go('main')
      flash(t('saved'))
    } catch (e) {
      flash(t('saveFailed'), 'err', String(e))
    }
  }
  const saveOne = (item) =>
    saveReminders(editingNew ? [...reminders, item] : reminders.map((x) => (x.id === item.id ? item : x)), true)
  const deleteOne = () => saveReminders(reminders.filter((x) => x.id !== editing.id), true)
  const toggleReminder = (r) =>
    saveReminders(reminders.map((x) => (x.id === r.id ? { ...$state.snapshot(x), enabled: !x.enabled } : $state.snapshot(x))))
  const testOne = (item) => invoke('test_custom_reminder', { reminder: item })
  // 列表里每条提醒的一行说明
  function summary(r) {
    if (r.kind === 'interval') return t('sumInterval', { n: r.intervalMin })
    if (r.kind === 'once') return (r.done ? t('sumDone') + ' · ' : '') + t('sumOnce', { date: r.date, time: r.time })
    const d = r.days
    const key = d.join()
    const days =
      !d.length || d.length === 7 ? t('sumEveryDay')
        : key === '0,1,2,3,4' ? t('sumWorkdays')
        : key === '5,6' ? t('sumWeekend')
        : d.map((i) => t('daysShort')[i]).join(' ')
    return t('sumDaily', { days, time: r.time })
  }
  // 间隔提醒的说明：带上今日目标是否已达成
  // 距下次提醒还有多久：后端每走一秒通知一次，这里直接显示后端的值，不在本地另外推算
  let etas = $state({})
  let usage = $state(0) // 已连续在电脑前的秒数（同步值）
  let away = $state(false) // 按离开判定，现在是否算离开
  let nowMs = $state(Date.now())
  let unlistenTick
  // 窗口没有焦点（藏在托盘、最小化、被别的窗口盖住）时暂停所有循环动画，省 CPU/GPU
  let winFocused = $state(true)
  let unlistenFocus
  const loadEtas = async () => {
    try {
      const [e, u] = await Promise.all([invoke('reminder_etas'), invoke('usage_secs')])
      etas = e
      usage = u.secs
      away = u.away
      nowMs = Date.now()
    } catch {}
  }
  const pad2 = (n) => String(n).padStart(2, '0')
  const clock = (s) => (s >= 3600 ? `${Math.floor(s / 3600)}:${pad2(Math.floor((s % 3600) / 60))}:${pad2(s % 60)}` : `${pad2(Math.floor(s / 60))}:${pad2(s % 60)}`)
  // 这条提醒当前剩余秒数
  function secsLeft(r) {
    const e = etas[r.id]
    if (!e || e.secs == null) return null
    return e.secs
  }
  function fmtDur(secs) {
    const m = Math.ceil(secs / 60)
    if (secs >= 86400) { const d = Math.floor(secs / 86400), h = Math.floor((secs % 86400) / 3600); return h ? t('durDH', { d, h }) : t('durD', { d }) }
    if (m >= 60) { const h = Math.floor(m / 60), mm = m % 60; return mm ? t('durHM', { h, m: mm }) : t('durH', { h }) }
    return t('durM', { m })
  }
  function etaText(r) {
    const e = etas[r.id]
    if (!e || e.state === 'off') return ''
    if (e.state === 'done') return t(r.kind === 'once' ? 'etaFired' : 'etaDone')
    const s = secsLeft(r)
    if (s == null) return ''
    if (s <= 0) return t('etaNow')
    // 间隔提醒、一小时内：显示成 mm:ss 的倒计时
    const d = r.kind === 'interval' && s < 3600 ? clock(s) : fmtDur(s)
    return e.state === 'paused' ? t('etaPaused', { s: d }) : t('etaIn', { s: d })
  }
  // 间隔提醒的进度（0~1）：已累计 / 总间隔
  function progressOf(r) {
    const s = secsLeft(r)
    if (r.kind !== 'interval' || s == null) return null
    return Math.min(1, Math.max(0, 1 - s / (Math.max(1, r.intervalMin) * 60)))
  }
  // 水位：当前这一小时里已经过了多少，最高升到 55%
  const waterLevel = $derived(((usage % 3600) / 3600) * 0.55 + 0.04)
  const soon = (r) => { const s = secsLeft(r); return etas[r.id]?.state === 'running' && s != null && s > 0 && s <= 60 }
  const sumLine = (r) => [summary(r), etaText(r)].filter(Boolean).join(' · ')

  // 标签：全部 / 间隔 / 定时 / 一次性
  let tab = $state('all')
  // 一次性提醒触发过、或日期已过，就自动归档：默认不显示，在"一次性"标签里可以选择显示
  let showArchived = $state(false)
  const localToday = $derived.by(() => {
    const d = new Date(nowMs)
    return `${d.getFullYear()}-${pad2(d.getMonth() + 1)}-${pad2(d.getDate())}`
  })
  const isArchived = (r) => r.kind === 'once' && (r.done || (r.date && r.date < localToday))
  const active = $derived(reminders.filter((r) => !isArchived(r)))
  const archivedList = $derived(reminders.filter(isArchived))
  const shown = $derived(
    tab === 'all' ? active
    : tab === 'once' ? active.filter((r) => r.kind === 'once')
    : active.filter((r) => r.kind === tab),
  )
  // "一次性"标签里勾选显示后，已归档的提醒单独成一组，列在后面
  const archivedShown = $derived(tab === 'once' && showArchived ? archivedList : [])
  const deleteReminder = (r) => saveReminders(reminders.filter((x) => x.id !== r.id))
  // 一键删除全部已归档：第一次点击先变成"确认"，3 秒内再点才真正删除
  let delAllArmed = $state(false)
  let delAllTimer
  function deleteAllArchived() {
    if (!delAllArmed) {
      delAllArmed = true
      clearTimeout(delAllTimer)
      delAllTimer = setTimeout(() => (delAllArmed = false), 3000)
      return
    }
    delAllArmed = false
    saveReminders(reminders.filter((r) => !isArchived(r)))
  }
  // 主页的提醒区填满窗口剩余高度，提醒多了在区域内滚动
  let bodyH = $state(0)
  let bodyEl = $state()
  let canScroll = $state(false)
  let atEnd = $state(true)
  let atStart = $state(true)
  let listThumb = $state({ h: 0, y: 0 })
  const syncScroll = () => {
    if (!bodyEl) return
    const over = bodyEl.scrollHeight - bodyEl.clientHeight
    canScroll = over > 1
    atEnd = bodyEl.scrollTop + bodyEl.clientHeight >= bodyEl.scrollHeight - 2
    atStart = bodyEl.scrollTop <= 1
    // 悬浮滚动条（不占宽度，和页面的一致）
    if (over > 1) {
      const h = Math.max(24, (bodyEl.clientHeight / bodyEl.scrollHeight) * bodyEl.clientHeight)
      listThumb = { h, y: (bodyEl.scrollTop / over) * (bodyEl.clientHeight - h) }
    }
  }
  $effect(() => { shown; bodyH; queueMicrotask(syncScroll) })
  const countOf = (k) => (k === 'all' ? active.length : active.filter((r) => r.kind === k).length)
  // 语言选项的名称不随界面语言变化，各用自己的语言写
  // 已归档的一次性提醒过多久自动删除（0 = 从不）
  const ARCHIVE_OPTIONS = $derived(
    [0, 7, 30, 90, 365].map((d) => ({ value: String(d), label: d === 0 ? t('archNever') : t('archAfter', { n: d }) })),
  )
  const SOUND_OPTIONS = $derived(['chime', 'bell', 'drop', 'pop', 'soft'].map((k) => ({ value: k, label: t('snd_' + k) })))
  const playSound = () => invoke('preview_sound', { sound: settings.sound, volume: settings.soundVolume })
  const LANG_OPTIONS = $derived([
    { value: 'auto', label: t('langAuto') },
    ...LANGUAGES.map((l) => ({ value: l, label: LANGUAGE_NAMES[l] })),
  ])

  // ---- 软件更新 ----
  // phase: idle 空闲 | checking 检查中 | uptodate 已是最新 | available 有新版本 | downloading 下载中
  //        | installing 安装中 | unconfigured 未配置更新源 | error 失败
  let upd = $state({ phase: 'idle', current: '', version: '', notes: '', message: '', downloaded: 0, total: null })
  let updTimer, updInterval, unlistenProgress, unlistenInstall
  const updPct = $derived(upd.total ? Math.min(100, Math.round((upd.downloaded / upd.total) * 100)) : 0)
  const updBusy = $derived(['checking', 'downloading', 'installing'].includes(upd.phase))

  // manual=false 是启动时/定时的静默检查：没有新版本、网络失败都不打扰用户
  async function checkUpdate(manual = false) {
    if (updBusy) return
    if (manual) upd = { ...upd, phase: 'checking', message: '' }
    try {
      const info = await invoke('check_update')
      upd.current = info.current
      if (info.available) {
        upd = { ...upd, phase: 'available', version: info.version, notes: info.notes, message: '' }
        // 自动检查发现的新版本：像提醒一样弹窗告诉用户（手动检查时用户正看着设置页，不用弹）
        if (!manual) invoke('notify_update', { version: info.version })
      } else if (manual) {
        upd = { ...upd, phase: 'uptodate', message: '' }
      } else if (upd.phase === 'checking') {
        upd.phase = 'idle'
      }
    } catch (e) {
      const msg = String(e)
      if (msg === 'not_configured') {
        if (manual) upd = { ...upd, phase: 'unconfigured', message: '' }
      } else if (manual) {
        upd = { ...upd, phase: 'error', message: msg }
      }
    }
  }

  async function installUpdate() {
    if (upd.phase !== 'available') return
    upd = { ...upd, phase: 'downloading', downloaded: 0, total: null, message: '' }
    try {
      await invoke('install_update') // 成功后程序会自动重启，这里通常不会返回
    } catch (e) {
      upd = { ...upd, phase: 'error', message: String(e) }
    }
  }

</script>

{#snippet row(r)}
                        <li class:off={!r.enabled || isArchived(r)} class:soon={soon(r)} class:paused={etas[r.id]?.state === 'paused'}>
              <button class="r-item" onclick={() => openEdit(r)}>
                <span class="r-icon">{#if r.icon}{r.icon}{:else}<img src={logoUrl} alt="" draggable="false" />{/if}</span>
                <span class="r-text"><b>{r.title}</b><small>{sumLine(r)}</small></span>
              </button>
              {#if progressOf(r) != null && r.enabled && etas[r.id]?.state !== 'done'}
                <span class="r-bar" aria-hidden="true"><i style="width: {progressOf(r) * 100}%"></i></span>
              {/if}
              {#if r.kind === 'interval' && r.goal > 0}
                <span class="r-count" class:full={r.count >= r.goal}>
                  <button aria-label={t('undoOne')} disabled={r.count <= 0} onclick={() => adjustCount(r, -1)}>−</button>
                  <b>{r.count}/{r.goal}</b>
                  <button aria-label={t('addOne')} onclick={() => adjustCount(r, 1)}>+</button>
                </span>
              {/if}
              {#if isArchived(r)}
                <button class="r-del" aria-label={t('delRow')} title={t('delRow')} onclick={() => deleteReminder(r)}>
                  <svg width="15" height="15" viewBox="0 0 16 16"><path d="M3 4.5h10M6.5 4.5V3h3v1.5M5 4.5l.6 8h4.8l.6-8M7 7v3.5M9 7v3.5" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"/></svg>
                </button>
              {:else}
                <button class="switch" class:on={r.enabled} role="switch" aria-checked={r.enabled} aria-label={r.title}
                  onclick={() => toggleReminder(r)}><i></i></button>
              {/if}
            </li>
{/snippet}

<main style="--z: {zoom}" class:still={!winFocused}>
  <header data-tauri-drag-region bind:this={headerEl}>
    <div class="brand" data-tauri-drag-region><img class="logo" src={logoUrl} alt="" draggable="false" /> {t('appName')}</div>
    <!-- 保存提示：标题栏中间的小胶囊，不占布局空间 -->
    <div class="toast {toast.kind}" class:show={toast.show} role="status" aria-live="polite" title={toast.detail}>
      {#if toast.kind === 'err'}
        <svg width="12" height="12" viewBox="0 0 12 12"><path d="M6 2.5v4M6 9v.01" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"/></svg>
      {:else}
        <svg width="12" height="12" viewBox="0 0 12 12"><path d="M2.8 6.3l2.2 2.2 4.2-4.6" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"/></svg>
      {/if}
      {toast.text}
    </div>
    <div class="bar-right">
      <button class="mon" class:off={!settings.monitoring} role="switch" aria-checked={settings.monitoring}
        aria-label={t('monitorSwitch')} title={settings.monitoring ? t('clickPause') : t('clickResume')}
        onclick={toggleMonitoring}><i></i>{settings.monitoring ? t('monitoringOn') : t('monitoringOff')}</button>
      <button class="win gear" class:active={view === 'settings'} aria-label={t('details')} title={t('details')} onclick={() => (view === 'settings' ? go('main') : openSettings())}>
        <svg width="16" height="16" viewBox="0 0 16 16"><path d="M7.33 3.04 L7.43 1.42 L8.57 1.42 L8.67 3.04 L11.03 4.03 L12.25 2.95 L13.05 3.75 L11.97 4.97 L12.96 7.33 L14.58 7.43 L14.58 8.57 L12.96 8.67 L11.97 11.03 L13.05 12.25 L12.25 13.05 L11.03 11.97 L8.67 12.96 L8.57 14.58 L7.43 14.58 L7.33 12.96 L4.97 11.97 L3.75 13.05 L2.95 12.25 L4.03 11.03 L3.04 8.67 L1.42 8.57 L1.42 7.43 L3.04 7.33 L4.03 4.97 L2.95 3.75 L3.75 2.95 L4.97 4.03Z" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linejoin="round"/><circle cx="8" cy="8" r="2.2" fill="none" stroke="currentColor" stroke-width="1.3"/></svg>
      </button>
      <button class="win" aria-label={t('minimize')} onclick={() => appWindow.minimize()}>
        <svg width="12" height="12" viewBox="0 0 12 12"><path d="M2 6h8" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/></svg>
      </button>
      <button class="win close" aria-label={t('closeToTray')} onclick={() => appWindow.hide()}>
        <svg width="12" height="12" viewBox="0 0 12 12"><path d="M2.5 2.5l7 7m0-7l-7 7" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/></svg>
      </button>
    </div>
  </header>

  <div class="scroll-wrap">
  <div class="scroll" bind:this={scrollEl} onscroll={updateThumb}>
   <div class="content" class:fill={view === 'main'} bind:this={contentEl}>
    {#key view}
    <div class="page" in:fly={{ x: navDir * 36, duration: 260, easing: cubicOut }}>
    {#if view === 'edit' && editing}
      <ReminderEditor item={editing} isNew={editingNew} onsave={saveOne} oncancel={() => go('main')} ondelete={deleteOne} ontest={testOne} />
    {:else if view === 'settings'}
    <TopBar title={t('details')} onback={() => go('main')} />

    <h2 class="group-title">{t('groupRemind')}</h2>
    <section class="card raise">
      <div class="row-head">
        <div>
          <div class="label">{t('awayDetect')}</div>
          <div class="sub">{t('awayDetectSub')}</div>
        </div>
        <button class="switch" class:on={settings.awayDetect} role="switch" aria-checked={settings.awayDetect}
          aria-label={t('awayDetect')} onclick={() => (settings.awayDetect = !settings.awayDetect)}><i></i></button>
      </div>
      {#if settings.awayDetect}
        <div class="sub-row">
          <span class="sub">{t('idleOver')}</span>
          <div class="stepper">
            <button aria-label={t('decrease')} onclick={() => bump('idleThresholdMin', -1)}>−</button>
            <input type="number" min="1" bind:value={settings.idleThresholdMin} />
            <span>{t('minUnit')}</span>
            <button aria-label={t('increase')} onclick={() => bump('idleThresholdMin', 1)}>+</button>
          </div>
        </div>
        <div class="chips">
          {#each IDLE_PRESETS as m}
            <button class:on={settings.idleThresholdMin === m} onclick={() => (settings.idleThresholdMin = m)}>{t('minutesN', { n: m })}</button>
          {/each}
        </div>
      {/if}
      <div class="divider"></div>
      <div class="row-head">
        <div>
          <div class="label">{t('fullscreenDnd')}</div>
          <div class="sub">{t('fullscreenDndSub')}</div>
        </div>
        <button class="switch" class:on={settings.fullscreenDnd} role="switch" aria-checked={settings.fullscreenDnd}
          aria-label={t('fullscreenDnd')} onclick={() => (settings.fullscreenDnd = !settings.fullscreenDnd)}><i></i></button>
      </div>
      <div class="divider"></div>
      <div class="row-head">
        <div>
          <div class="label">{t('archiveDelete')}</div>
          <div class="sub">{t('archiveDeleteSub')}</div>
        </div>
        <div class="lang-sel">
          <Select label={t('archiveDelete')} value={String(settings.archiveDays)} options={ARCHIVE_OPTIONS} onchange={(v) => (settings.archiveDays = Number(v))} />
        </div>
      </div>
    </section>

    <h2 class="group-title">{t('groupPopup')}</h2>
    <section class="card raise">
      <div class="row-head">
        <div>
          <div class="label">{t('reminderPos')}</div>
          <div class="sub">{t('reminderPosSub')}</div>
        </div>
        <button class="ghost small" onclick={preview}>{t('preview')}</button>
      </div>
      <PositionPicker bind:x={settings.posX} bind:y={settings.posY} bind:monitor={settings.monitor} {monitors} />
      <div class="divider"></div>
      <div class="row-head">
        <div>
          <div class="label">{t('soundLabel')}</div>
          <div class="sub">{t('soundSub')}</div>
        </div>
        <button class="switch" class:on={settings.soundEnabled} role="switch" aria-checked={settings.soundEnabled}
          aria-label={t('soundLabel')} onclick={() => (settings.soundEnabled = !settings.soundEnabled)}><i></i></button>
      </div>
      {#if settings.soundEnabled}
        <div class="row-head sound-row">
          <span class="sub">{t('soundChoose')}</span>
          <div class="lang-sel">
            <Select label={t('soundChoose')} value={settings.sound} options={SOUND_OPTIONS} onchange={(v) => { settings.sound = v; playSound() }} />
          </div>
        </div>
        <div class="row-head sound-row">
          <span class="sub">{t('soundVolume')}</span>
          <div class="vol">
            <input type="range" min="0" max="100" step="5" bind:value={settings.soundVolume} aria-label={t('soundVolume')}
              style="--p: {settings.soundVolume}%" onchange={playSound} />
            <b>{settings.soundVolume}%</b>
          </div>
        </div>
        <button class="ghost small snd-test" onclick={playSound}>{t('soundTest')}</button>
      {/if}
      <div class="divider"></div>
      <div class="row-head">
        <div>
          <div class="label">{t('partyLabel')}</div>
          <div class="sub">{t('partySub')}</div>
        </div>
        <button class="ghost small party-preview" onclick={() => invoke('preview_celebration')}>{t('preview')}</button>
        <button class="switch" class:on={settings.celebrate} role="switch" aria-checked={settings.celebrate}
          aria-label={t('partyLabel')} onclick={() => (settings.celebrate = !settings.celebrate)}><i></i></button>
      </div>
    </section>

    <h2 class="group-title">{t('groupLook')}</h2>
    <section class="card raise">
      <div class="label">{t('theme')}</div>
      <div class="sub">{t('themeSub')}</div>
      <div class="seg tight">
        {#each ['auto', 'light', 'dark'] as k}
          <button class:on={settings.theme === k} onclick={() => (settings.theme = k)}>{t('theme_' + k)}</button>
        {/each}
      </div>
      <div class="divider"></div>
      <div class="label">{t('fontSize')}</div>
      <div class="sub">{t('fontSizeSub')}</div>
      <div class="seg tight">
        {#each ['sm', 'md', 'lg'] as k}
          <button class:on={fontSize === k} onclick={() => { fontSize = k; localStorage.setItem('fontSize', k) }}>{t('size_' + k)}</button>
        {/each}
      </div>
      <div class="divider"></div>
      <div class="row-head">
        <div>
          <div class="label">{t('language')}</div>
          <div class="sub">{t('languageSub')}</div>
        </div>
        <div class="lang-sel">
          <Select label={t('language')} value={settings.language} options={LANG_OPTIONS} onchange={(v) => (settings.language = v)} />
        </div>
      </div>
    </section>

    <h2 class="group-title">{t('groupSystem')}</h2>
    <section class="card raise">
      <div class="row-head">
        <div>
          <div class="label">{t('autostart')}</div>
          <div class="sub">{t('autostartSub')}</div>
        </div>
        <button class="switch" class:on={settings.autostart} role="switch" aria-checked={settings.autostart}
          aria-label={t('autostart')} onclick={() => (settings.autostart = !settings.autostart)}><i></i></button>
      </div>
      <div class="divider"></div>
      <div class="row-head">
        <div>
          <div class="label">{t('softwareUpdate')}</div>
          <div class="sub">{t('currentVersion', { v: upd.current || '—' })}</div>
        </div>
        <button class="ghost small" disabled={updBusy} onclick={() => (upd.phase === 'available' ? installUpdate() : checkUpdate(true))}>
          {upd.phase === 'checking' ? t('checking') : upd.phase === 'available' ? t('updateNow') : t('checkUpdate')}
        </button>
      </div>
      {#if upd.phase === 'uptodate'}
        <div class="upd-msg ok">{t('upToDate')}</div>
      {:else if upd.phase === 'available'}
        <div class="upd-msg">{t('newVersionInline')} <b>v{upd.version}</b></div>
        {#if upd.notes}<div class="upd-notes">{upd.notes}</div>{/if}
      {:else if upd.phase === 'unconfigured'}
        <div class="upd-msg warn">{t('notConfigured')}</div>
      {:else if upd.phase === 'error'}
        <div class="upd-msg err" title={upd.message}>{t('updateFailed', { msg: upd.message })}</div>
      {/if}
    </section>
    {:else}
    {#if upd.phase === 'available' || upd.phase === 'downloading' || upd.phase === 'installing'}
      <section class="update-banner" class:busy={upd.phase !== 'available'}>
        <div class="ub-icon" aria-hidden="true">🎁</div>
        <div class="ub-text">
          {#if upd.phase === 'available'}
            <div class="ub-title">{t('newVersion', { v: upd.version })}</div>
            <div class="ub-sub">{upd.notes ? upd.notes.split('\n')[0] : t('updateHint')}</div>
          {:else if upd.phase === 'downloading'}
            <div class="ub-title">{t('downloading', { v: upd.version })}{upd.total ? ` · ${updPct}%` : '…'}</div>
            <div class="ub-bar"><i style="width:{upd.total ? updPct : 100}%" class:indet={!upd.total}></i></div>
          {:else}
            <div class="ub-title">{t('installing')}</div>
            <div class="ub-bar"><i class="indet" style="width:100%"></i></div>
          {/if}
        </div>
        {#if upd.phase === 'available'}
          <button class="ub-btn" onclick={installUpdate}>{t('updateNow')}</button>
        {/if}
      </section>
    {/if}

    <section class="hero" aria-live="off">
      <div class="bubble" class:idle={away || usage === 0} style="--lvl:{waterLevel}">
        <div class="water" aria-hidden="true"></div>
        <div class="readout">
          {#if away}
            <div class="big away">{t('awayNow')}</div>
            <div class="unit">{t('awayNowSub')}</div>
          {:else}
            <div class="big" class:long={usage >= 3600}>{clock(usage)}</div>
            <div class="unit">{t('atPc')}</div>
          {/if}
        </div>
      </div>
      <!-- 快捷开关：离开判定、全屏免打扰（和详细设置里的是同一项；离开时长仍在详细设置里改） -->
      <div class="quick-row">
      <button class="away-quick" role="switch" aria-checked={settings.awayDetect} title={t('awayDetectSub')}
        onclick={() => (settings.awayDetect = !settings.awayDetect)}>
        <span>{t('awayLabel')}{#if settings.awayDetect}<small> · {t('minutesN', { n: settings.idleThresholdMin })}</small>{/if}</span>
        <span class="switch" class:on={settings.awayDetect} aria-hidden="true"><i></i></span>
      </button>
      <button class="away-quick" role="switch" aria-checked={settings.fullscreenDnd} title={t('fullscreenDndSub')}
        onclick={() => (settings.fullscreenDnd = !settings.fullscreenDnd)}>
        <span>{t('fullscreenDnd')}</span>
        <span class="switch" class:on={settings.fullscreenDnd} aria-hidden="true"><i></i></span>
      </button>
      </div>
    </section>

    <section class="card reminders">
      <div class="row-head">
        <div class="label">{t('myReminders')}</div>
        <button class="ghost small" onclick={openNew}>+ {t('addReminder')}</button>
      </div>
      {#if reminders.length > 0}
        <div class="r-tabs" role="tablist">
          {#each ['all', 'interval', 'daily', 'once'] as k}
            <button role="tab" aria-selected={tab === k} class:on={tab === k} onclick={() => (tab = k)}>
              {t(k === 'all' ? 'tabAll' : 'kind_' + k)}<i>{countOf(k)}</i>
            </button>
          {/each}
        </div>
      {/if}
      {#if tab === 'once' && archivedList.length > 0}
        <button class="arch-toggle" class:on={showArchived} aria-pressed={showArchived} onclick={() => (showArchived = !showArchived)}>
          <span class="arch-box" aria-hidden="true"></span>{t('showArchived', { n: archivedList.length })}
        </button>
      {/if}
      <div class="r-wrap">
      <span class="r-blur top" class:show={canScroll && !atStart} aria-hidden="true"></span>
      <span class="r-blur bottom" class:show={canScroll && !atEnd} aria-hidden="true"></span>
      <div class="r-body" style:--mt={canScroll && !atStart ? '26px' : '0px'} style:--mb={canScroll && !atEnd ? '30px' : '0px'} bind:this={bodyEl} bind:clientHeight={bodyH} onscroll={syncScroll}>
      {#if reminders.length === 0}
        <p class="r-empty">{t('emptyReminders')}</p>
      {:else if shown.length === 0 && archivedShown.length === 0}
        <p class="r-empty">{t('emptyTab')}</p>
      {:else}
        <ul class="r-list">
          {#each shown as r (r.id)}
            {@render row(r)}
          {/each}
        </ul>
        {#if archivedShown.length > 0}
          <div class="r-arch-head">
            <span>{t('archivedHead')}<i>{archivedShown.length}</i></span>
            <button class="r-delall" class:armed={delAllArmed} onclick={deleteAllArchived}>{delAllArmed ? t('delAllConfirm') : t('delAll')}</button>
          </div>
          <ul class="r-list archived">
            {#each archivedShown as r (r.id)}
              {@render row(r)}
            {/each}
          </ul>
        {/if}
      {/if}
      </div>
      <div class="r-sb" class:show={canScroll} aria-hidden="true"><i style="height:{listThumb.h}px; transform: translateY({listThumb.y}px)"></i></div>
      </div>
    </section>

    {/if}
    </div>
    {/key}
   </div>
  </div>
  <div class="sb" class:show={thumb.show} aria-hidden="true"><i style="height:{thumb.h}px; transform: translateY({thumb.y}px)"></i></div>
  </div>
</main>

<style>
  main { zoom: var(--z, 1); height: calc(100vh / var(--z, 1)); display: flex; flex-direction: column; overflow: hidden; }
  header { display: flex; justify-content: space-between; align-items: center; height: 52px; padding: 0 12px 0 22px; flex: none; }
  .brand { display: flex; align-items: center; gap: 6px; font-weight: 650; font-size: 15px; letter-spacing: 0.2px; }
  .brand .logo { width: 22px; height: 22px; object-fit: contain; pointer-events: none; }
  .bar-right { display: flex; align-items: center; gap: 6px; }
  .win { width: 32px; height: 28px; display: grid; place-items: center; border-radius: 8px; color: var(--text-soft);
    transition: background 0.15s, color 0.15s; }
  .win:hover { background: var(--chip-hover); color: var(--text); }
  .win.close:hover { background: #e5484d; color: #fff; }
  .mon { display: inline-flex; align-items: center; gap: 6px; font-size: 12px; color: var(--ok); margin-right: 6px;
    background: color-mix(in srgb, var(--ok) 14%, transparent); padding: 4px 11px; border-radius: 999px;
    transition: background 0.2s, color 0.2s; }
  .mon i { width: 6px; height: 6px; border-radius: 50%; background: var(--ok); animation: pulse 2s ease-in-out infinite; }
  .mon:hover { background: color-mix(in srgb, var(--ok) 24%, transparent); }
  .mon.off { color: var(--text-soft); background: var(--chip); }
  .mon.off i { background: var(--text-soft); animation: none; }
  .mon.off:hover { background: var(--chip-hover); }

  /* 滚动区铺满窗口宽度并留足内边距：卡片阴影不会被容器边界裁出生硬的分界线（"背影"），上下边缘柔和渐隐 */
  .scroll-wrap { flex: 1; position: relative; min-height: 0; }
  .scroll { height: 100%; overflow-y: auto; padding: 6px 22px 12px; display: block; scrollbar-width: none;
    -webkit-mask-image: linear-gradient(to bottom, transparent 0, #000 8px, #000 calc(100% - 8px), transparent 100%);
    mask-image: linear-gradient(to bottom, transparent 0, #000 8px, #000 calc(100% - 8px), transparent 100%); }
  .scroll::-webkit-scrollbar { display: none; }
  /* 悬浮滚动条：绝对定位在右侧留白里，不占内容宽度 */
  .sb { position: absolute; top: 6px; bottom: 6px; right: 6px; width: 4px; opacity: 0; transition: opacity 0.2s; pointer-events: none; }
  .sb.show { opacity: 1; }
  .sb i { display: block; width: 4px; border-radius: 2px; background: var(--track); }

  .content { display: flex; flex-direction: column; gap: 12px; }
  /* 新版本横幅 */
  .update-banner { flex: none; display: flex; align-items: center; gap: 12px; padding: 12px 14px; border-radius: 16px;
    background: linear-gradient(135deg, color-mix(in srgb, var(--accent) 16%, var(--card)), color-mix(in srgb, var(--accent-2) 14%, var(--card)));
    border: 1px solid color-mix(in srgb, var(--accent) 30%, var(--card-border)); box-shadow: var(--card-shadow); }
  .ub-icon { font-size: 22px; line-height: 1; flex: none; }
  .ub-text { flex: 1; min-width: 0; }
  .ub-title { font-size: 13.5px; font-weight: 650; }
  .ub-sub { margin-top: 2px; font-size: 12px; color: var(--text-soft); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .ub-btn { flex: none; padding: 7px 14px; border-radius: 999px; font-size: 12.5px; font-weight: 600; color: #fff; background: var(--accent-grad);
    box-shadow: 0 4px 12px rgba(61, 123, 255, 0.3); transition: transform 0.12s; }
  .ub-btn:active { transform: scale(0.96); }
  .ub-bar { margin-top: 8px; height: 6px; border-radius: 999px; background: color-mix(in srgb, var(--accent) 16%, transparent); overflow: hidden; }
  .ub-bar i { display: block; height: 100%; border-radius: inherit; background: var(--accent-grad); transition: width 0.25s ease; }
  .ub-bar i.indet { animation: indet 1.2s ease-in-out infinite; transform-origin: left; }
  @keyframes indet { 0% { transform: translateX(-100%); } 100% { transform: translateX(100%); } }
  .sound-row { margin-top: 12px; }
  .snd-test { margin-top: 12px; }
  .vol { display: flex; align-items: center; gap: 10px; width: 200px; flex: none; }
  .vol b { min-width: 38px; text-align: right; font-size: 12.5px; font-weight: 650; font-variant-numeric: tabular-nums; }
  .vol input { flex: 1; min-width: 0; height: 22px; margin: 0; appearance: none; -webkit-appearance: none; background: transparent; cursor: pointer; }
  .vol input::-webkit-slider-runnable-track { height: 6px; border-radius: 999px;
    background: linear-gradient(90deg, #3d7bff, #22b8f0) 0 / var(--p) 100% no-repeat, var(--chip-hover); }
  .vol input::-webkit-slider-thumb { -webkit-appearance: none; width: 18px; height: 18px; margin-top: -6px; border-radius: 50%; background: #fff;
    box-shadow: 0 2px 6px rgba(0,0,0,0.28); transition: transform 0.15s; }
  .vol input:active::-webkit-slider-thumb { transform: scale(1.15); }
  .lang-sel { width: 150px; flex: none; }
  .party-preview { flex: none; margin-left: auto; }
  .content.fill { height: 100%; }
  .content.fill .reminders { flex: 1 1 0; min-height: 170px; display: flex; flex-direction: column; }
  .r-body { flex: 1; min-height: 0; overflow-y: auto; overflow-x: hidden; margin: 0 -8px; padding: 0 8px; scrollbar-width: none; }
  .r-body::-webkit-scrollbar { display: none; }
  /* 上下边缘：内容渐隐 + 一层半透明模糊，滚动时行不会被生硬地切断 */
  .r-body { -webkit-mask-image: linear-gradient(transparent, #000 var(--mt, 0px), #000 calc(100% - var(--mb, 0px)), transparent);
    mask-image: linear-gradient(transparent, #000 var(--mt, 0px), #000 calc(100% - var(--mb, 0px)), transparent); }
  .r-blur { position: absolute; left: -8px; right: -8px; height: 28px; z-index: 1; pointer-events: none; opacity: 0; transition: opacity 0.2s;
    backdrop-filter: blur(6px); -webkit-backdrop-filter: blur(6px); }
  .r-blur.show { opacity: 1; }
  .r-blur.top { top: 0; -webkit-mask-image: linear-gradient(#000, transparent); mask-image: linear-gradient(#000, transparent); }
  .r-blur.bottom { bottom: 0; -webkit-mask-image: linear-gradient(transparent, #000); mask-image: linear-gradient(transparent, #000); }
  .r-wrap { margin-top: 2px; position: relative; flex: 1; min-height: 0; display: flex; flex-direction: column; }
  .r-sb { position: absolute; top: 4px; bottom: 4px; right: -14px; width: 4px; opacity: 0; transition: opacity 0.2s; pointer-events: none; }
  .r-sb.show { opacity: 1; }
  .r-sb i { display: block; width: 4px; border-radius: 2px; background: var(--track); }
  .r-empty { margin: 10px 0 0; font-size: 12.5px; color: var(--text-soft); }
  .r-list { list-style: none; margin: 10px 0 0; padding: 0; display: flex; flex-direction: column; gap: 4px; }
  /* 悬停底色铺满整行（含右侧的计数和开关） */
  .r-list li { position: relative; display: flex; align-items: center; gap: 10px; padding: 6px 8px; margin: 0 -8px; border-radius: 12px;
    transition: opacity 0.15s, background 0.15s; }
  .r-list li:hover { background: var(--chip); }
  .r-list li.off { opacity: 0.5; }
  .r-item { flex: 1; min-width: 0; display: flex; align-items: center; gap: 10px; padding: 0; text-align: left; }
  .r-list li:hover .r-count { background: var(--chip-hover); }
  /* 间隔提醒的进度条：贴在行底，随倒计时一格一格往前走 */
  .r-bar { position: absolute; left: 52px; right: 8px; bottom: 1px; height: 3px; border-radius: 999px; background: color-mix(in srgb, var(--text-soft) 14%, transparent); overflow: hidden; pointer-events: none; }
  .r-bar i { display: block; height: 100%; border-radius: inherit; background: var(--accent-grad); transition: width 1s linear; }
  .r-list li.paused .r-bar i { background: var(--text-soft); opacity: 0.5; }
  .r-list li.soon .r-text small { color: var(--accent); font-weight: 600; animation: soonPulse 1.2s ease-in-out infinite; }
  .r-list li.soon .r-bar i { animation: soonGlow 1.2s ease-in-out infinite; }
  @keyframes soonPulse { 50% { opacity: 0.55; } }
  @keyframes soonGlow { 50% { filter: brightness(1.25); box-shadow: 0 0 8px rgba(61,123,255,0.6); } }
  .r-text small { font-variant-numeric: tabular-nums; }

  .arch-toggle { display: flex; align-items: center; gap: 7px; margin: 10px 0 -2px; padding: 0; font-size: 12px; color: var(--text-soft); }
  .arch-box { width: 15px; height: 15px; border-radius: 5px; border: 1.5px solid var(--track); display: grid; place-items: center; transition: all 0.15s; }
  .arch-toggle.on .arch-box { background: var(--accent-grad); border-color: transparent; }
  .arch-toggle.on .arch-box::after { content: ''; width: 4px; height: 7px; margin-top: -2px; border: solid #fff; border-width: 0 1.6px 1.6px 0; transform: rotate(45deg); }
  .r-arch-head { display: flex; align-items: center; justify-content: space-between; margin: 14px 0 4px; padding: 0 2px; font-size: 12px; color: var(--text-soft); }
  .r-arch-head span { display: flex; align-items: center; gap: 6px; font-weight: 650; }
  .r-arch-head i { font-style: normal; font-weight: 500; opacity: 0.7; font-variant-numeric: tabular-nums; }
  .r-delall { padding: 3px 10px; border-radius: 999px; font-size: 11.5px; color: #e5484d; background: color-mix(in srgb, #e5484d 10%, transparent); transition: all 0.15s; }
  .r-delall:hover { background: color-mix(in srgb, #e5484d 18%, transparent); }
  .r-delall.armed { background: #e5484d; color: #fff; }
  .r-list.archived { margin-top: 0; }
  .r-del { flex: none; width: 32px; height: 32px; display: grid; place-items: center; border-radius: 10px; color: var(--text-soft); transition: all 0.15s; }
  .r-del:hover { background: color-mix(in srgb, #e5484d 14%, transparent); color: #e5484d; }
  .r-tabs { display: flex; gap: 4px; margin-top: 12px; padding: 3px; border-radius: 12px; background: var(--chip); }
  .r-tabs button { flex: 1; display: flex; align-items: center; justify-content: center; gap: 4px; padding: 6px 0; border-radius: 9px; font-size: 12.5px; color: var(--text-soft); transition: all 0.15s; }
  .r-tabs button i { font-style: normal; font-size: 10.5px; opacity: 0.7; font-variant-numeric: tabular-nums; }
  .r-tabs button.on { background: var(--card); color: var(--text); font-weight: 650; box-shadow: 0 1px 4px rgba(31, 62, 120, 0.12); }

  /* 在电脑前的时长：水泡 */
  .hero { display: flex; flex-direction: column; align-items: center; padding: 0 0 2px; }
  .bubble { position: relative; width: 172px; height: 172px; border-radius: 50%; overflow: hidden;
    background: linear-gradient(160deg, color-mix(in srgb, #fff 82%, transparent), color-mix(in srgb, var(--accent-2) 10%, transparent));
    border: 3px solid color-mix(in srgb, #fff 70%, transparent);
    box-shadow: 0 10px 30px rgba(61, 123, 255, 0.18), inset 0 2px 10px rgba(255, 255, 255, 0.8); }
  .bubble.idle { opacity: 0.7; filter: grayscale(0.6); }
  .quick-row { display: flex; flex-wrap: wrap; justify-content: center; gap: 8px; margin-top: 10px; }
  .away-quick { display: flex; align-items: center; gap: 8px; padding: 4px 5px 4px 12px; border-radius: 999px;
    font-size: 12.5px; background: var(--chip); transition: background 0.15s; }
  .away-quick:hover { background: var(--chip-hover); }
  .away-quick small { font-size: inherit; color: var(--text-soft); font-variant-numeric: tabular-nums; }
  /* 胶囊里用小一号的开关 */
  .away-quick .switch { width: 32px; height: 19px; }
  .away-quick .switch i { width: 15px; height: 15px; top: 2px; left: 2px; }
  .away-quick .switch.on i { transform: translateX(13px); }
  .water { position: absolute; inset: 0; transform: translateY(calc((1 - var(--lvl)) * 100%)); transition: transform 1s linear; }
  .water::before, .water::after { content: ''; position: absolute; left: 50%; top: -20px; width: 440px; height: 440px; margin-left: -220px;
    animation: wave 11s linear infinite; }
  .water::before { border-radius: 43%; background: linear-gradient(180deg, rgba(61,123,255,0.5), rgba(34,184,240,0.4)); }
  .water::after { border-radius: 39%; background: rgba(34,211,238,0.28); animation-duration: 15s; animation-direction: reverse; }
  @keyframes wave { to { transform: rotate(360deg); } }
  .water::before, .water::after { will-change: transform; }
  main.still :global(*), main.still :global(*::before), main.still :global(*::after) { animation-play-state: paused !important; }
  .readout { position: absolute; inset: 0; z-index: 1; display: flex; flex-direction: column; align-items: center; justify-content: center; }
  .big { font-size: 44px; font-weight: 700; line-height: 1; font-variant-numeric: tabular-nums; letter-spacing: 0.01em; }
  .big.long { font-size: 36px; }
  .big.away { max-width: 150px; font-size: 30px; line-height: 1.15; text-align: center; }
  /* 数字用主题蓝渐变；比按钮的蓝深一点，压在水面上也看得清 */
  .big { background: linear-gradient(160deg, #2456d6, #1a8fd8); -webkit-background-clip: text; background-clip: text; color: transparent; }
  @media (prefers-color-scheme: dark) {
    .big { background-image: linear-gradient(160deg, #b8d0ff, #7ee3f5); }
    /* 深色下水泡底色跟着压暗，不然是一团灰白，浅色数字看不清 */
    .bubble { background: linear-gradient(160deg, rgba(120, 165, 255, 0.16), rgba(34, 211, 238, 0.06));
      border-color: rgba(160, 195, 255, 0.22); box-shadow: 0 10px 30px rgba(0, 0, 0, 0.35), inset 0 2px 10px rgba(160, 195, 255, 0.14); }
  }
  .unit { margin-top: 8px; font-size: 12.5px; color: var(--text); opacity: 0.8; }
  .r-count { flex: none; display: flex; align-items: center; gap: 2px; padding: 2px; border-radius: 999px; background: var(--chip); }
  .r-count b { min-width: 34px; text-align: center; font-size: 12.5px; font-weight: 650; font-variant-numeric: tabular-nums; }
  .r-count button { width: 22px; height: 22px; border-radius: 50%; font-size: 14px; line-height: 1; color: var(--text-soft); transition: background 0.15s; }
  .r-count button:hover:not(:disabled) { background: var(--chip-hover); color: var(--text); }
  .r-count button:disabled { opacity: 0.35; cursor: default; }
  .r-count.full { background: color-mix(in srgb, var(--ok) 22%, transparent); }
  .r-count.full b { color: var(--ok); }
  .r-icon { flex: none; width: 34px; height: 34px; display: grid; place-items: center; border-radius: 10px; background: var(--chip); font-size: 18px; }
  .r-icon img { width: 22px; height: 22px; object-fit: contain; }
  .r-text { min-width: 0; display: flex; flex-direction: column; gap: 1px; }
  .r-text b { font-size: 13.5px; font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .r-text small { font-size: 12px; color: var(--text-soft); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .upd-msg { margin-top: 10px; font-size: 12.5px; color: var(--text-soft); }
  .upd-msg.ok { color: var(--ok); }
  .upd-msg.warn { color: #d9892b; }
  .upd-msg.err { color: #e5484d; word-break: break-all; }
  .upd-msg b { color: var(--text); }
  .upd-notes { margin-top: 8px; max-height: 96px; overflow: auto; font-size: 12px; line-height: 1.55; color: var(--text-soft); white-space: pre-wrap;
    padding: 8px 10px; border-radius: 10px; background: var(--chip); user-select: text; }
  .ghost:disabled { opacity: 0.55; cursor: default; }

  /* 页面切换：每个页面是一个竖排容器，主页时撑满高度 */
  .page { display: flex; flex-direction: column; gap: 12px; }
  .content.fill > .page { height: 100%; }
  .win.gear.active { background: var(--chip-hover); color: var(--accent); }
  .win.gear svg { transition: transform 0.4s cubic-bezier(0.34, 1.4, 0.64, 1); }
  .win.gear:hover svg, .win.gear.active svg { transform: rotate(45deg); } /* 8 个齿，转 45° 后图形和原来重合，不会停在歪的角度 */
  .seg { display: flex; padding: 3px; gap: 3px; background: var(--chip); border-radius: 12px; }
  .seg.tight { margin-top: 10px; }
  .seg button { flex: 1; padding: 7px 0; border-radius: 9px; font-size: 13px; color: var(--text-soft); transition: all 0.15s; }
  .seg button.on { background: var(--card); color: var(--text); font-weight: 650; box-shadow: 0 1px 4px rgba(31, 62, 120, 0.12); }

  .group-title { margin: 2px 4px -6px; font-size: 12px; line-height: 1.4; font-weight: 650; letter-spacing: 0.4px; color: var(--text-soft); }
  .card.raise { position: relative; z-index: 5; }
  .card.raise:has(:global(.select.open)) { z-index: 30; } /* 下拉打开时，所在卡片盖到后面所有卡片之上 */ /* 让下拉菜单盖在后面的卡片之上 */
  .card { flex: none; background: var(--card); border: 1px solid var(--card-border); border-radius: 16px;
    box-shadow: var(--card-shadow); padding: 14px 16px; backdrop-filter: blur(14px); }
  .row-head { display: flex; justify-content: space-between; align-items: center; gap: 12px; }
  .sub-row { display: flex; justify-content: space-between; align-items: center; margin-top: 12px; }
  /* 用边框画线：边框会对齐到整数物理像素；用色块的话，放大字号或系统缩放时会有粗有细 */
  .divider { height: 0; border-top: 1px solid var(--track); margin: 12px 0; }
  .label { font-size: 14px; font-weight: 600; }
  .sub { font-size: 12px; color: var(--text-soft); }
  .row-head .sub { margin-top: 2px; }

  .stepper { display: flex; align-items: center; gap: 6px; font-size: 12px; color: var(--text-soft); }
  .stepper button { width: 28px; height: 28px; border-radius: 9px; background: var(--chip); font-size: 16px; line-height: 1;
    transition: background 0.15s; }
  .stepper button:hover { background: var(--chip-hover); }
  .stepper input { width: 44px; text-align: center; font: inherit; font-size: 15px; font-weight: 650; color: var(--text);
    background: transparent; border: none; border-bottom: 1.5px solid var(--track); padding: 2px 0; -moz-appearance: textfield; }
  .stepper input::-webkit-inner-spin-button { appearance: none; margin: 0; }
  .stepper input:focus { outline: none; border-bottom-color: var(--accent); }

  .chips { display: flex; gap: 8px; margin-top: 12px; }
  .chips button { padding: 6px 12px; font-size: 12.5px; border-radius: 999px; background: var(--chip); color: var(--text-soft);
    transition: all 0.15s; }
  .chips button:hover { background: var(--chip-hover); }
  .chips button.on { background: var(--accent-grad); color: #fff; box-shadow: 0 4px 12px rgba(61,123,255,0.35); }

  .switch { position: relative; width: 44px; height: 26px; border-radius: 999px; background: var(--track); transition: background 0.2s; flex: none; }
  .switch i { position: absolute; top: 3px; left: 3px; width: 20px; height: 20px; border-radius: 50%; background: var(--switch-knob);
    box-shadow: 0 2px 6px rgba(0,0,0,0.25); transition: transform 0.22s cubic-bezier(0.34, 1.4, 0.64, 1); }
  .switch.on { background: var(--switch-on); }
  .switch.on i { transform: translateX(18px); }

  /* 今日喝水进度 */
  .ghost { padding: 7px 14px; border-radius: 999px; font-size: 13px; background: var(--chip); transition: background 0.15s; }
  .ghost.small { padding: 5px 14px; font-size: 12.5px; }
  .ghost:hover { background: var(--chip-hover); }

  /* 保存提示胶囊：居中悬浮在标题栏，淡入上浮，稍后淡出 */
  .toast { position: absolute; right: 22px; top: 58px; z-index: 5; transform: translate(14px, 0) scale(0.96); opacity: 0; pointer-events: none;
    display: inline-flex; align-items: center; gap: 6px; padding: 4px 12px 4px 8px; border-radius: 999px; font-size: 12px; font-weight: 550;
    color: var(--text); background: var(--card); border: 1px solid var(--card-border); box-shadow: 0 4px 14px rgba(31, 62, 120, 0.14);
    backdrop-filter: blur(12px); transition: opacity 0.25s ease, transform 0.35s cubic-bezier(0.34, 1.4, 0.64, 1); white-space: nowrap; }
  .toast.show { opacity: 1; transform: none; }
  .toast svg { box-sizing: content-box; padding: 3px; border-radius: 50%; color: #fff; background: var(--ok); }
  .toast.err svg { background: #e5484d; }
  header { position: relative; }

  button:active:not(.switch, .r-item, .r-tabs button, .arch-toggle, .seg button) { transform: scale(0.96); }

  @keyframes pulse { 50% { opacity: 0.35; } }
</style>
