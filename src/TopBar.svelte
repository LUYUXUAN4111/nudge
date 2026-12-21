<script>
  // 次级页面顶栏：返回按钮 + 标题。滚动时固定在顶部，底部是半透明模糊，内容从下面滑过时柔和地淡出。
  import { t } from './i18n.svelte.js'
  let { title, onback } = $props()
</script>

<div class="topbar">
  <button class="back" onclick={onback} aria-label={t('back')}>
    <svg width="14" height="14" viewBox="0 0 14 14"><path d="M9 3L5 7l4 4" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" /></svg>
    {t('back')}
  </button>
  <h2>{title}</h2>
</div>

<style>
  /* .scroll 上方有 6px 内边距：用负外边距抵消，静止时位置不变；sticky 的 top 也要减去这 6px，滚动后才真正贴住窗口顶部、上方不露出内容 */
  .topbar { position: sticky; top: -6px; z-index: 20; display: flex; align-items: center; gap: 10px; margin-top: -6px; padding: 6px 0 4px; }
  .topbar::before { content: ''; position: absolute; z-index: -1; left: -22px; right: -22px; top: -8px; bottom: -16px; pointer-events: none;
    backdrop-filter: blur(10px); -webkit-backdrop-filter: blur(10px);
    background: linear-gradient(color-mix(in srgb, var(--bg) 70%, transparent) 55%, transparent);
    -webkit-mask-image: linear-gradient(#000 55%, transparent); mask-image: linear-gradient(#000 55%, transparent); }
  h2 { margin: 0; font-size: 15px; font-weight: 650; }
  .back { display: flex; align-items: center; gap: 2px; padding: 5px 10px 5px 6px; border-radius: 999px; font-size: 12.5px;
    color: var(--text-soft); background: var(--chip); transition: background 0.15s; }
  .back:hover { background: var(--chip-hover); }
</style>
