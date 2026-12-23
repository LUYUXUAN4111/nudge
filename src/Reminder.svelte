<script>
  import { invoke } from '@tauri-apps/api/core'
  import logoUrl from './logo.png'
  import { t, setLang, resolveLang } from './i18n.svelte.js'

  // 语言由后端通过地址参数传来（已按设置/系统语言解析好）；没有就按系统语言
  setLang(new URLSearchParams(location.search).get('lang') ?? resolveLang('auto'))

  // Windows 上窗口是透明的，卡片周围要留出阴影空间；其他平台为不透明矩形
  const transparent = new URLSearchParams(location.search).has('transparent')

  // 滑入方向由后端按位置算好传来：靠哪条边就从哪条边滑入（left/right/top/bottom），不靠边则 center
  const dir = new URLSearchParams(location.search).get('dir') ?? 'center'
  // 预览（设置页点"预览"）只演示效果，关闭时不影响计时
  const preview = new URLSearchParams(location.search).has('preview')
  // 自定义提醒（间隔/定时/一次性）：后端把标题、内容、图标、稍后分钟数放在地址里；没有 rid 就是喝水提醒
  const rid = new URLSearchParams(location.search).get('rid') ?? ''
  const cTitle = new URLSearchParams(location.search).get('title') ?? ''
  const cBody = new URLSearchParams(location.search).get('body') ?? ''
  const cIcon = new URLSearchParams(location.search).get('icon') ?? ''
  const cAction = new URLSearchParams(location.search).get('action') ?? ''
  const cSnooze = new URLSearchParams(location.search).get('snooze') ?? '10'
  // 为什么现在提醒：间隔提醒带累计分钟数和当前时刻，定时/一次性带设定的时间
  const why = new URLSearchParams(location.search).get('why') ?? ''
  const now = new Date().toTimeString().slice(0, 5)
  const at = new URLSearchParams(location.search).get('at') ?? now
  const n = new URLSearchParams(location.search).get('n') ?? ''
  const whyText =
    why === 'interval' ? `${now} · ${t('whyInterval', { n })}`
    : why === 'snooze' ? `${now} · ${t('whySnooze')}`
    : why === 'daily' ? t('whyDaily', { time: at })
    : why === 'once' ? t('whyOnce', { time: at })
    : ''
  let leaving = $state(false)

  // 先播放滑出动画，再通知后端关闭窗口
  function dismiss(snooze) {
    if (leaving) return
    leaving = true
    setTimeout(() => invoke('dismiss_reminder', { snooze, preview, rid }), 260)
  }

</script>

<div class="stage" class:transparent>
  <main class="dir-{dir}" class:leaving>
    <div class="drop-wrap">
      <span class="ring r1"></span>
      <span class="ring r2"></span>
      {#if cIcon}
        <span class="drop emoji">{cIcon}</span>
      {:else}
        <img class="drop" src={logoUrl} alt="" draggable="false" />
      {/if}
    </div>
    <h1 class="custom">{cTitle}</h1>
    {#if whyText}<span class="why">{whyText}</span>{/if}
    {#if cBody}<p class="body">{cBody}</p>{/if}
    <div class="actions">
      <button class="primary" onclick={() => dismiss(false)}>{cAction || t('gotIt')}</button>
      <button class="link" onclick={() => dismiss(true)}>{t('snoozeN', { n: cSnooze })}</button>
    </div>
  </main>
</div>

<style>
  /* 滑入动画会把卡片临时移到窗口外，必须裁掉溢出，否则贴边/贴底时会出现滚动条 */
  :global(html), :global(body) { background: transparent !important; overflow: hidden; }
  .stage { height: 100vh; padding: 0; overflow: hidden; }
  /* 透明窗口四周留白用来放阴影，阴影必须完全落在留白内，否则会被窗口边缘裁成方块 */
  .stage.transparent { padding: 36px; }
  main {
    height: 100%; border-radius: 24px; padding: 16px 24px 14px; text-align: center;
    display: flex; flex-direction: column; align-items: center;
    background:
      radial-gradient(260px 160px at 50% -10%, var(--bg-glow-1), transparent 70%),
      color-mix(in srgb, var(--bg) 92%, #fff);
    border: 1px solid var(--card-border);
    box-shadow: 0 8px 24px rgba(20, 40, 90, 0.22), 0 1px 4px rgba(20, 40, 90, 0.12);
    animation: var(--enter) 0.5s cubic-bezier(0.22, 1, 0.36, 1) both;
  }
  main.dir-right { --enter: in-right; --leave: out-right; }
  main.dir-left { --enter: in-left; --leave: out-left; }
  main.dir-top { --enter: in-top; --leave: out-top; }
  main.dir-bottom { --enter: in-bottom; --leave: out-bottom; }
  main.dir-center { --enter: pop; --leave: out-center; }
  main.leaving { animation: var(--leave) 0.26s cubic-bezier(0.5, 0, 0.75, 0) both; }
  .drop-wrap { flex: none; position: relative; width: 56px; height: 56px; display: grid; place-items: center; }
  .drop { width: 46px; height: 46px; object-fit: contain; pointer-events: none; animation: bob 2.6s ease-in-out infinite; filter: drop-shadow(0 6px 10px rgba(61, 123, 255, 0.35)); }
  .drop.emoji { width: auto; height: auto; font-size: 34px; line-height: 1; }
  h1.custom { max-width: 100%; overflow-wrap: anywhere; display: -webkit-box; -webkit-line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; }
  /* 内容太长时在这里滚动，按钮不会被挤出卡片 */
  p.body { max-width: 100%; min-height: 0; overflow-y: auto; scrollbar-width: none; overflow-wrap: anywhere; white-space: pre-wrap; }
  h1, .why { flex: none; }
  .why { margin-bottom: 4px; padding: 2px 10px; border-radius: 999px; font-size: 11.5px; font-variant-numeric: tabular-nums; color: var(--text-soft); background: var(--chip); }
  .ring { position: absolute; inset: 0; border-radius: 50%; border: 2px solid var(--accent); opacity: 0; animation: ripple 2.6s ease-out infinite; }
  .r2 { animation-delay: 1.3s; }
  h1 { margin: 6px 0 4px; font-size: 21px; font-weight: 700; letter-spacing: 0.3px; }
  p { margin: 0; font-size: 13px; line-height: 1.6; color: var(--text-soft); }
  .actions { flex: none; margin-top: auto; padding-top: 6px; display: flex; flex-direction: column; align-items: center; gap: 8px; width: 100%; }
  .primary { width: 100%; padding: 11px 0; border-radius: 14px; font-size: 15px; font-weight: 600; color: #fff;
    background: var(--accent-grad); box-shadow: 0 8px 20px rgba(61, 123, 255, 0.4); transition: transform 0.12s, filter 0.15s; }
  .primary:hover { filter: brightness(1.07); }
  .primary:active { transform: scale(0.98); }
  .link { font-size: 12.5px; color: var(--text-soft); padding: 2px 8px; border-radius: 8px; }
  .link:hover { color: var(--text); }

  @keyframes -global-in-right { from { opacity: 0; transform: translateX(110%); } }
  @keyframes -global-in-left { from { opacity: 0; transform: translateX(-110%); } }
  @keyframes -global-out-right { to { opacity: 0; transform: translateX(110%); } }
  @keyframes -global-out-left { to { opacity: 0; transform: translateX(-110%); } }
  @keyframes -global-in-top { from { opacity: 0; transform: translateY(-110%); } }
  @keyframes -global-in-bottom { from { opacity: 0; transform: translateY(110%); } }
  @keyframes -global-out-top { to { opacity: 0; transform: translateY(-110%); } }
  @keyframes -global-out-bottom { to { opacity: 0; transform: translateY(110%); } }
  @keyframes -global-out-center { to { opacity: 0; transform: translateY(8px) scale(0.96); } }
  @keyframes -global-pop { from { opacity: 0; transform: translateY(10px) scale(0.96); } }
  @keyframes bob { 50% { transform: translateY(-5px); } }
  @keyframes ripple { 0% { opacity: 0.55; transform: scale(0.6); } 100% { opacity: 0; transform: scale(1.5); } }
</style>
