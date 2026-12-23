mod platform;
mod l10n;
mod sound;

use std::{
    collections::{HashMap, VecDeque},
    fs,
    path::PathBuf,
    sync::Mutex,
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, PhysicalSize, State, Theme, WebviewUrl, WebviewWindowBuilder,
    WindowEvent,
};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};
use tauri_plugin_updater::UpdaterExt;


/// 检查更新的 GitHub 仓库，格式 "用户名/仓库名"。留空表示尚未配置，设置页会提示。
/// 程序会读取 https://github.com/<仓库>/releases/latest/download/latest.json 来判断有没有新版本。
const UPDATE_REPO: &str = "LUYUXUAN4111/nudge";

/// 更新源：直连 GitHub，以及国内访问不了时备用的公共加速代理（加在 GitHub 地址前面）。
/// 代理是第三方服务，随时可能失效；更新包有签名校验，经过代理也没法被篡改。
const UPDATE_MIRRORS: [&str; 3] = ["", "https://gh-proxy.com/", "https://ghproxy.net/"];
/// 单个源下载安装包的最长时间（秒），超时就换下一个源
const DOWNLOAD_TIMEOUT_SECS: u64 = 120;

/// 把 GitHub 地址换成走指定的源
fn mirrored(mirror: usize, url: &str) -> String {
    format!("{}{url}", UPDATE_MIRRORS[mirror])
}

/// 尝试各个源的顺序：先用检查更新时连通的那个，其余按原顺序
fn mirror_order(first: usize) -> impl Iterator<Item = usize> {
    std::iter::once(first).chain((0..UPDATE_MIRRORS.len()).filter(move |i| *i != first))
}

/// "发现新版本"弹窗用的提醒 id（不在提醒列表里）
const UPDATE_ID: &str = "__update__";
/// 新版本弹窗点"稍后"之后隔多久再弹（分钟）
const UPDATE_SNOOZE_MIN: u64 = 60;

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase", default)]
struct Settings {
    /// 监测总开关：关闭后不计时、不提醒
    monitoring: bool,
    /// 是否启用离开判定（无操作或锁屏时计时清零）
    away_detect: bool,
    /// 无键鼠操作超过多久视为离开，计时清零（分钟）
    idle_threshold_min: u64,
    /// 全屏应用、游戏、演示时是否延后提醒
    fullscreen_dnd: bool,
    /// 提醒卡片位置：0.0~1.0，相对屏幕工作区（0=贴左/上边缘，1=贴右/下边缘，0.5=居中）
    pos_x: f64,
    pos_y: f64,
    /// 提醒显示在哪块显示器："cursor"=鼠标所在屏幕，"primary"=主显示器，其余为显示器标识
    monitor: String,
    autostart: bool,
    /// 界面语言："auto"=跟随系统，"zh"=简体中文，"en"=English
    language: String,
    /// 已归档的一次性提醒过多少天后自动删除；0 = 从不（单条提醒可单独设置，优先）
    archive_days: u32,
    /// 提醒弹出时是否播放提示音、哪一种（chime/bell/drop/pop/soft）、音量 0~100
    sound_enabled: bool,
    sound: String,
    sound_volume: u32,
    /// 外观："auto"=跟随系统，"light"=浅色，"dark"=深色
    theme: String,
    /// 达成每日目标时是否播放完成动画（单条间隔提醒可单独设置，优先）
    celebrate: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            monitoring: true,
            away_detect: true,
            idle_threshold_min: 5,
            fullscreen_dnd: true,
            pos_x: 1.0,
            pos_y: 1.0,
            monitor: "cursor".into(),
            autostart: false,
            language: "auto".into(),
            archive_days: 0,
            sound_enabled: true,
            sound: "chime".into(),
            sound_volume: 60,
            theme: "auto".into(),
            celebrate: true,
        }
    }
}

// 提醒卡片的逻辑尺寸。Windows 上窗口是透明的，四周留出 REMINDER_PAD 放阴影，所以窗口比卡片大一圈。
const CARD_SIZE: (f64, f64) = (364.0, 270.0);
#[cfg(windows)]
const REMINDER_PAD: f64 = 36.0;
#[cfg(not(windows))]
const REMINDER_PAD: f64 = 0.0;
// 卡片距屏幕工作区边缘的间距（逻辑像素）
const EDGE_GAP: f64 = 12.0;
// 卡片位置比例靠近边缘到这个范围内，就按"从该边滑入"处理
const EDGE_SNAP: f64 = 0.08;

/// 用户自定义的提醒（存在 reminders.json）。三种类型：
/// - interval：电脑累计使用 interval_min 分钟后提醒（离开判定或暂停监测时清零），可设每日目标次数
/// - daily：每天（或每周的指定几天）的 time 提醒
/// - once：在 date 这一天的 time 提醒一次
#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase", default)]
struct Reminder {
    id: String,
    kind: String,
    enabled: bool,
    title: String,
    body: String,
    /// 弹窗里显示的 emoji；留空则用程序图标
    icon: String,
    interval_min: u64,
    /// "HH:MM"
    time: String,
    /// 星期几触发：0=周一 .. 6=周日；空表示每天
    days: Vec<u8>,
    /// once 类型的日期 "YYYY-MM-DD"
    date: String,
    /// 弹窗里"稍后提醒"的分钟数
    snooze_min: u64,
    /// 弹窗主按钮的文字；留空用默认的"知道了"
    action_label: String,
    /// 每日目标次数（仅 interval）。0 = 不设目标。点主按钮算完成一次，达成后今天不再提醒，次日自动恢复
    goal: u32,
    /// 这条提醒单独的完成动画开关。celebrate_override 为 false 时跟随全局，为 true 时用 celebrate
    celebrate_override: bool,
    celebrate: bool,
    /// 这条提醒单独的"离开判定"。away_override 为 false 时跟随全局设置，为 true 时用下面两项（优先级更高）
    away_override: bool,
    /// 一次性提醒归档后自动删除：archive_override 为 true 时用 archive_days（0=从不），否则用全局设置
    archive_override: bool,
    archive_days: u32,
    /// 这条提醒单独的弹出位置/显示器。pos_override 为 false 时跟随全局，为 true 时用下面三项（优先级更高）
    pos_override: bool,
    pos_x: f64,
    pos_y: f64,
    monitor: String,
    away_detect: bool,
    idle_min: u64,
    /// 运行状态（由程序维护，界面原样带回即可）：今天已完成次数及其所属日期
    count: u32,
    count_date: String,
    /// 运行状态：daily 最近一次触发的日期
    last_fired: String,
    /// 运行状态：once 已经触发过
    done: bool,
}

impl Default for Reminder {
    fn default() -> Self {
        Self {
            id: String::new(),
            kind: "daily".into(),
            enabled: true,
            title: String::new(),
            body: String::new(),
            icon: String::new(),
            interval_min: 60,
            time: "09:00".into(),
            days: vec![],
            date: String::new(),
            snooze_min: 10,
            action_label: String::new(),
            goal: 0,
            celebrate_override: false,
            celebrate: true,
            away_override: false,
            archive_override: false,
            archive_days: 30,
            pos_override: false,
            pos_x: 1.0,
            pos_y: 1.0,
            monitor: "cursor".into(),
            away_detect: true,
            idle_min: 5,
            count: 0,
            count_date: String::new(),
            last_fired: String::new(),
            done: false,
        }
    }
}

/// "发现新版本"弹窗：同一个版本只主动弹一次，点"稍后"的过一阵再弹
#[derive(Default)]
struct UpdatePopup {
    version: String,
    /// 该弹出的时间（unix 秒）；None 表示没有待弹的
    due: Option<u64>,
}

impl UpdatePopup {
    fn found(&mut self, version: &str, now: u64) {
        if self.version != version {
            self.version = version.into();
            self.due = Some(now);
        }
    }

    fn snooze(&mut self, now: u64) {
        self.due = Some(now + UPDATE_SNOOZE_MIN * 60);
    }

    /// 到点且没有被全屏免打扰压着时，取出要弹的版本号
    fn take_due(&mut self, now: u64, dnd: bool) -> Option<String> {
        if dnd || !self.due.is_some_and(|at| now >= at) {
            return None;
        }
        self.due = None;
        Some(self.version.clone())
    }
}

fn update_fire(l: &str, version: &str) -> Fire {
    Fire {
        id: UPDATE_ID.into(),
        title: format!("{} v{version}", trk(l, "updTitle", "发现新版本", "New version")),
        body: trk(l, "updBody", "下载安装后程序会自动重启", "The app restarts after installing").into(),
        icon: "🎁".into(),
        snooze_min: UPDATE_SNOOZE_MIN,
        action_label: trk(l, "updAction", "立即更新", "Update now").into(),
        why: String::new(),
        pos: None,
    }
}

/// 要弹出的一条提醒
#[derive(Clone)]
struct Fire {
    id: String,
    title: String,
    body: String,
    icon: String,
    snooze_min: u64,
    action_label: String,
    /// 为什么现在提醒：拼在弹窗地址里的参数，文字由前端按语言生成
    why: String,
    /// 单独的位置（x 比例, y 比例, 显示器）；None 用全局设置
    pos: Option<(f64, f64, String)>,
}

/// 按提醒类型给出默认的提醒原因
fn why_of(r: &Reminder) -> String {
    match r.kind.as_str() {
        "interval" => why_interval(r.interval_min.max(1)),
        kind => format!("&why={kind}&at={}", enc(&r.time)),
    }
}

fn why_interval(mins: u64) -> String {
    format!("&why=interval&n={mins}")
}

fn fire_of(r: &Reminder) -> Fire {
    Fire { id: r.id.clone(), title: r.title.clone(), body: r.body.clone(), icon: r.icon.clone(), snooze_min: r.snooze_min, action_label: r.action_label.clone(), why: why_of(r),
        pos: r.pos_override.then(|| (r.pos_x, r.pos_y, r.monitor.clone())) }
}

/// 自定义提醒的运行时状态（不落盘）
#[derive(Default)]
struct CustomRt {
    /// interval 类型：各自已累计的活跃秒数
    active: HashMap<String, u64>,
    /// 稍后提醒：到点时间（unix 秒）
    snoozed: HashMap<String, u64>,
}

#[derive(Default)]
struct AppState {
    /// 已连续在电脑前的秒数（无操作超过全局阈值或锁屏就清零）
    at_pc: Mutex<u64>,
    /// 用户现在是否算离开（按全局离开判定），首页据此显示"离开中"
    away: Mutex<bool>,
    /// 新版本弹窗的状态
    update_popup: Mutex<UpdatePopup>,
    reminders: Mutex<Vec<Reminder>>,
    rt: Mutex<CustomRt>,
    /// 弹窗只有一个：多条提醒同时到点时排队，一条关掉再弹下一条
    queue: Mutex<VecDeque<Fire>>,
    /// 当前正在显示的自定义提醒 id
    custom_open: Mutex<Option<String>>,
    settings: Mutex<Settings>,
    /// 最近一次检查到的新版本（等用户确认后再下载安装）
    /// 第二项是检查时连通的更新源下标
    pending_update: Mutex<Option<(tauri_plugin_updater::Update, usize)>>,
    /// 托盘图标和菜单项：切换语言时要刷新文字
    tray_ui: Mutex<Option<TrayUi>>,
}

struct TrayUi {
    tray: tauri::tray::TrayIcon,
    open: MenuItem<tauri::Wry>,
    toggle: MenuItem<tauri::Wry>,
    test: MenuItem<tauri::Wry>,
    party: MenuItem<tauri::Wry>,
    quit: MenuItem<tauri::Wry>,
}

/// 支持的界面语言（auto 之外）
const LANGS: [&str; 10] = ["zh", "zh-TW", "en", "ja", "ko", "fr", "de", "ru", "es", "pt"];

/// 把设置里的语言（auto 或具体语言）解析成实际使用的语言。auto 时看系统语言，认不出的用 en。
fn resolve_lang(setting: &str) -> &'static str {
    if let Some(l) = LANGS.iter().find(|l| **l == setting) {
        return l;
    }
    let sys = sys_locale::get_locale().unwrap_or_default().to_lowercase();
    if sys.starts_with("zh") {
        return if ["tw", "hk", "mo", "hant"].iter().any(|k| sys.contains(k)) { "zh-TW" } else { "zh" };
    }
    for l in ["ja", "ko", "fr", "de", "ru", "es", "pt"] {
        if sys.starts_with(l) {
            return LANGS.iter().find(|x| **x == l).unwrap();
        }
    }
    "en"
}

fn lang(app: &AppHandle) -> &'static str {
    resolve_lang(&app.state::<AppState>().settings.lock().unwrap().language)
}

/// 后端少量文案的双语选择（界面文案在前端 src/i18n.js）
fn tr(l: &str, zh: &'static str, en: &'static str) -> &'static str {
    if l == "zh" || l == "zh-TW" { zh } else { en }
}

/// 先查多语言表（l10n.rs），没有就退回中英双语
fn trk(l: &str, key: &str, zh: &'static str, en: &'static str) -> &'static str {
    l10n::lookup(l, key).unwrap_or_else(|| tr(l, zh, en))
}

/// 按当前语言刷新托盘菜单和提示文字
fn apply_tray_text(app: &AppHandle) {
    let l = lang(app);
    if let Some(ui) = app.state::<AppState>().tray_ui.lock().unwrap().as_ref() {
        let _ = ui.open.set_text(trk(l, "open", "打开设置", "Open settings"));
        let _ = ui.toggle.set_text(trk(l, "toggle", "暂停 / 恢复监测", "Pause / resume monitoring"));
        let _ = ui.test.set_text(trk(l, "test", "测试提醒", "Test reminder"));
        let _ = ui.party.set_text(trk(l, "party", "预览庆祝动画", "Preview celebration"));
        let _ = ui.quit.set_text(trk(l, "quit", "退出", "Quit"));
        let _ = ui.tray.set_tooltip(Some(trk(l, "app", "提个醒", "Nudge")));
    }
}

fn settings_path(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_config_dir().ok().map(|d| d.join("settings.json"))
}

fn load_settings(app: &AppHandle) -> Settings {
    settings_path(app)
        .and_then(|p| fs::read_to_string(p).ok())
        // 记事本等工具保存的 UTF-8 文件可能带 BOM，serde_json 不接受
        .and_then(|s| serde_json::from_str(s.trim_start_matches('\u{feff}')).ok())
        .unwrap_or_default()
}

/// 跨天处理：日期变了就把杯数清零；若监测是被"达成目标"自动暂停的，则自动恢复。
/// 启动时和计时线程每秒都会调用，所以电脑睡眠、跨过午夜、次日开机都能正确恢复。
fn reminders_path(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_config_dir().ok().map(|d| d.join("reminders.json"))
}

fn load_reminders(app: &AppHandle) -> Vec<Reminder> {
    let Some(path) = reminders_path(app) else { return vec![] };
    let Ok(text) = fs::read_to_string(path) else { return vec![] };
    serde_json::from_str(text.trim_start_matches('\u{feff}')).unwrap_or_default()
}

fn write_reminders(app: &AppHandle, list: &[Reminder]) {
    if let Some(path) = reminders_path(app) {
        if let Some(dir) = path.parent() {
            let _ = fs::create_dir_all(dir);
        }
        if let Ok(json) = serde_json::to_string_pretty(list) {
            let _ = fs::write(path, json);
        }
    }
}

fn now_epoch() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// "HH:MM" → 当天第几分钟
fn parse_hm(s: &str) -> Option<u32> {
    let (h, m) = s.split_once(':')?;
    let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60 && s.len() == 5).then_some(h * 60 + m)
}

/// "YYYY-MM-DD" 的基本合法性检查
fn valid_date(s: &str) -> bool {
    let p: Vec<&str> = s.split('-').collect();
    if p.len() != 3 || s.len() != 10 {
        return false;
    }
    match (p[0].parse::<u32>(), p[1].parse::<u32>(), p[2].parse::<u32>()) {
        (Ok(y), Ok(m), Ok(d)) => (2000..=2100).contains(&y) && (1..=12).contains(&m) && (1..=31).contains(&d),
        _ => false,
    }
}

fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MonitorInfo {
    id: String,
    /// 显示器编号（与系统"显示设置"一致），文字由前端按语言拼
    index: usize,
    primary: bool,
    width: u32,
    height: u32,
}

fn monitor_id(m: &tauri::Monitor) -> String {
    m.name().cloned().unwrap_or_else(|| {
        format!("{}x{}@{},{}", m.size().width, m.size().height, m.position().x, m.position().y)
    })
}

/// 按用户选择找到目标显示器；找不到（比如已拔掉）时回退到鼠标所在屏幕，再回退主显示器。
fn pick_monitor(app: &AppHandle, id: &str) -> Option<tauri::Monitor> {
    let cursor = || {
        app.cursor_position()
            .ok()
            .and_then(|c| app.monitor_from_point(c.x, c.y).ok().flatten())
    };
    let primary = || app.primary_monitor().ok().flatten();
    match id {
        "primary" => primary(),
        "cursor" => cursor().or_else(primary),
        other => app
            .available_monitors()
            .ok()
            .and_then(|ms| ms.into_iter().find(|m| monitor_id(m) == other))
            .or_else(cursor)
            .or_else(primary),
    }
}

/// 靠近哪条边就从哪条边滑入；都不靠边则淡入弹出。左右优先于上下（角落位置从侧边滑入）。
fn slide_dir(x: f64, y: f64) -> &'static str {
    if x <= EDGE_SNAP {
        "left"
    } else if x >= 1.0 - EDGE_SNAP {
        "right"
    } else if y <= EDGE_SNAP {
        "top"
    } else if y >= 1.0 - EDGE_SNAP {
        "bottom"
    } else {
        "center"
    }
}

/// 按位置比例算出提醒窗口左上角（物理像素）。基于所选显示器的工作区（避开任务栏）。
fn reminder_origin(app: &AppHandle, fx: f64, fy: f64, monitor_sel: &str) -> Option<(f64, f64)> {
    let monitor = pick_monitor(app, monitor_sel)?;
    let scale = monitor.scale_factor();
    let area = monitor.work_area();
    let (ax, ay) = (area.position.x as f64 / scale, area.position.y as f64 / scale);
    let (aw, ah) = (area.size.width as f64 / scale, area.size.height as f64 / scale);
    let (cw, ch) = CARD_SIZE;

    let card_x = ax + EDGE_GAP + fx * (aw - cw - 2.0 * EDGE_GAP);
    let card_y = ay + EDGE_GAP + fy * (ah - ch - 2.0 * EDGE_GAP);
    Some(((card_x - REMINDER_PAD) * scale, (card_y - REMINDER_PAD) * scale))
}

/// 真正建窗口弹出提醒。preview 为 true 时只演示，不影响任何计时和状态。
fn open_popup(app: &AppHandle, spec: Fire, preview: bool) {
    let is_real = !preview;
    let (fx, fy, mon) = spec.pos.clone().unwrap_or_else(|| {
        let st = app.state::<AppState>();
        let s = st.settings.lock().unwrap();
        (s.pos_x, s.pos_y, s.monitor.clone())
    });
    // 提示音（预览/测试弹窗也会响，方便试听）
    let snd = {
        let st = app.state::<AppState>();
        let s = st.settings.lock().unwrap();
        s.sound_enabled.then(|| (s.sound.clone(), s.sound_volume))
    };
    if let Some((name, vol)) = snd {
        sound::play(&name, vol);
    }
    let ui_lang = lang(app);
    // 在独立线程里建窗口：在主线程（命令/托盘回调）里直接建会让 Windows 上的 WebView2 白屏或死锁
    let app = app.clone();
    thread::spawn(move || {
        // 已有窗口（旧位置的提醒或预览）先销毁，等标签释放后再建新的
        if let Some(old) = app.get_webview_window("reminder") {
            let _ = old.destroy();
            for _ in 0..40 {
                if app.get_webview_window("reminder").is_none() {
                    break;
                }
                thread::sleep(Duration::from_millis(50));
            }
        }
        let dir = slide_dir(fx, fy);
        // Windows 上用透明窗口 + 前端圆角卡片；其他平台保持普通不透明窗口
        let preview_q = if is_real { "" } else { "&preview=1" };
        let spec_q = format!(
            "&rid={}&title={}&body={}&icon={}&snooze={}&action={}{}",
            enc(&spec.id),
            enc(&spec.title),
            enc(&spec.body),
            enc(&spec.icon),
            spec.snooze_min,
            enc(&spec.action_label),
            spec.why
        );
        #[cfg(windows)]
        let url = format!("reminder.html?dir={dir}&transparent=1&lang={ui_lang}{preview_q}{spec_q}");
        #[cfg(not(windows))]
        let url = format!("reminder.html?dir={dir}&lang={ui_lang}{preview_q}{spec_q}");
        let win_title = spec.title.clone();

        let win_w = CARD_SIZE.0 + 2.0 * REMINDER_PAD;
        let win_h = CARD_SIZE.1 + 2.0 * REMINDER_PAD;
        let builder = WebviewWindowBuilder::new(&app, "reminder", WebviewUrl::App(url.into()))
            .title(win_title)
            .inner_size(win_w, win_h)
            .resizable(false)
            .decorations(false)
            .always_on_top(true)
            .skip_taskbar(true)
            .focused(false)
            .visible_on_all_workspaces(true)
            .theme(current_theme(&app))
            .center();
        #[cfg(windows)]
        let builder = builder.transparent(true).shadow(false);
        let built = builder.build();
        // 建窗时传入的 position 在 Windows 上不生效，所以建好后再显式移动到目标位置，
        // 并重设一次大小（目标显示器缩放比例可能与初始显示器不同）
        if let (Ok(w), Some((x, y))) = (&built, reminder_origin(&app, fx, fy, &mon)) {
            let _ = w.set_position(PhysicalPosition::new(x.round() as i32, y.round() as i32));
            let _ = w.set_size(LogicalSize::new(win_w, win_h));
        }
        if built.is_err() && is_real {
            // 窗口创建失败时放弃本次提醒，避免卡在"提醒中"状态
            *app.state::<AppState>().custom_open.lock().unwrap() = None;
        }
    });
}

/// 达成某条提醒每日目标的庆祝动画：在屏幕最上层铺一个全屏透明窗口，🎉 炸开成彩纸和表情。
/// 窗口不接收鼠标（点击穿透）、不抢焦点，几秒后自动关闭。
#[cfg(windows)]
fn show_celebration(app: &AppHandle, title: &str, cups: u32, goal: u32) {
    let mon = app.state::<AppState>().settings.lock().unwrap().monitor.clone();
    let ui_lang = lang(app);
    let title = title.to_string();
    let app = app.clone();
    // 和提醒窗口一样，在独立线程里建窗口
    thread::spawn(move || {
        if let Some(old) = app.get_webview_window("celebrate") {
            let _ = old.destroy();
            for _ in 0..40 {
                if app.get_webview_window("celebrate").is_none() {
                    break;
                }
                thread::sleep(Duration::from_millis(50));
            }
        }
        let url = format!("celebrate.html?cups={cups}&goal={goal}&title={}&lang={ui_lang}", enc(&title));
        let built = WebviewWindowBuilder::new(&app, "celebrate", WebviewUrl::App(url.into()))
            .title(trk(ui_lang, "goal", "目标达成", "Goal reached"))
            .inner_size(800.0, 600.0)
            .resizable(false)
            .decorations(false)
            .always_on_top(true)
            .skip_taskbar(true)
            .focused(false)
            .visible(false)
            .theme(current_theme(&app))
            .transparent(true)
            .shadow(false)
            .build();
        if let Ok(w) = &built {
            // 铺满目标显示器（含任务栏区域），先定好位置大小再显示，避免闪一下
            if let Some(m) = pick_monitor(&app, &mon) {
                let _ = w.set_position(PhysicalPosition::new(m.position().x, m.position().y));
                let _ = w.set_size(PhysicalSize::new(m.size().width, m.size().height));
            }
            let _ = w.set_ignore_cursor_events(true);
            let _ = w.show();
            thread::sleep(Duration::from_millis(5200));
            let _ = w.destroy();
        }
    });
}

/// 其他平台暂不支持透明全屏窗口，先不播放庆祝动画。
#[cfg(not(windows))]
fn show_celebration(_app: &AppHandle, _title: &str, _cups: u32, _goal: u32) {}

/// 百分号编码，用于把标题、内容放进窗口地址
fn enc(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

/// 设置监测开关（托盘、设置页开关都走这里）。关闭后间隔类提醒不计时、不提醒。
fn set_monitoring(app: &AppHandle, on: bool) {
    let st = app.state::<AppState>();
    let snapshot = {
        let mut s = st.settings.lock().unwrap();
        s.monitoring = on;
        s.clone()
    };
    st.rt.lock().unwrap().active.clear();
    let _ = write_settings(app, &snapshot);
    let _ = app.emit("settings-changed", ());
}

/// 弹出一条提醒；弹窗已被占用就排队
fn fire_custom(app: &AppHandle, fire: Fire) {
    let st = app.state::<AppState>();
    let open_id = st.custom_open.lock().unwrap().clone();
    if open_id.as_deref() == Some(fire.id.as_str()) {
        return;
    }
    if st.queue.lock().unwrap().iter().any(|f| f.id == fire.id) {
        return;
    }
    if open_id.is_some() {
        st.queue.lock().unwrap().push_back(fire);
        return;
    }
    *st.custom_open.lock().unwrap() = Some(fire.id.clone());
    open_popup(app, fire, false);
}

/// 弹窗关闭后，如果还有排队的提醒就弹下一条
fn pump_queue(app: &AppHandle) {
    let st = app.state::<AppState>();
    if st.custom_open.lock().unwrap().is_some() {
        return;
    }
    let next = st.queue.lock().unwrap().pop_front();
    if let Some(f) = next {
        *st.custom_open.lock().unwrap() = Some(f.id.clone());
        open_popup(app, f, false);
    }
}

/// 设置页的"预览"/托盘的"测试提醒"：用一条示例演示弹窗的位置和样子，不影响任何状态
fn show_preview(app: &AppHandle) {
    let st = app.state::<AppState>();
    if st.custom_open.lock().unwrap().is_some() && app.get_webview_window("reminder").is_some() {
        return;
    }
    let l = lang(app);
    let sample = Fire {
        id: "preview".into(),
        title: trk(l, "prevTitle", "提醒预览", "Reminder preview").into(),
        body: trk(l, "prevBody", "提醒会像这样出现在你选的位置", "Reminders will appear here, just like this").into(),
        icon: String::new(),
        snooze_min: 10,
        action_label: String::new(),
        why: why_interval(45),
        pos: None,
    };
    open_popup(app, sample, true);
}

/// 一次性提醒是否已归档（触发过，或日期已过）
fn is_archived(r: &Reminder, today: &str) -> bool {
    r.kind == "once" && (r.done || (!r.date.is_empty() && r.date.as_str() < today))
}

/// 已归档的一次性提醒是否到了该自动删除的时候：以提醒日期为起点，过了 N 天就删（N=0 从不）。
/// 这条提醒单独设置了就用它自己的，否则用全局的。
fn archive_expired(r: &Reminder, today: &str, global_days: u32) -> bool {
    if !is_archived(r, today) {
        return false;
    }
    let days = if r.archive_override { r.archive_days } else { global_days };
    if days == 0 {
        return false;
    }
    match (date_days(&r.date), date_days(today)) {
        (Some(d), Some(n)) => n - d >= days as i64,
        _ => false,
    }
}

/// 这条间隔提醒今天的目标是否已经完成（完成后今天不再提醒）
fn goal_reached(r: &Reminder) -> bool {
    r.kind == "interval" && r.goal > 0 && r.count >= r.goal
}

/// 这条间隔提醒现在是否算"离开"。离开判定有全局和单独两层：这条提醒单独设置了（away_override）就只看它自己的，
/// 优先级高于全局；没有单独设置才用全局的。
fn is_away(r: &Reminder, g_away: bool, g_limit_secs: u64, idle_secs: u64, locked: bool) -> bool {
    let (on, limit) = if r.away_override { (r.away_detect, r.idle_min.max(1) * 60) } else { (g_away, g_limit_secs) };
    on && (idle_secs >= limit || locked)
}

/// 这条提醒达标时要不要播放完成动画：单独设置了就看它自己的，否则跟随全局
fn celebrate_on(r: &Reminder, global: bool) -> bool {
    if r.celebrate_override { r.celebrate } else { global }
}

/// 设置里的外观选项对应的窗口主题；None 表示跟随系统
fn theme_of(name: &str) -> Option<Theme> {
    match name {
        "light" => Some(Theme::Light),
        "dark" => Some(Theme::Dark),
        _ => None,
    }
}

fn current_theme(app: &AppHandle) -> Option<Theme> {
    theme_of(&app.state::<AppState>().settings.lock().unwrap().theme)
}

/// 记一次完成 / 撤销一次。刚好达到目标的那一次会播放庆祝动画；达成后这条提醒今天不再打扰，次日自动恢复。
fn adjust_count(app: &AppHandle, id: &str, delta: i32) {
    let (today, _, _) = platform::local_now();
    let mut celebrate: Option<(String, u32, u32)> = None;
    {
        let st = app.state::<AppState>();
        let global_party = st.settings.lock().unwrap().celebrate;
        let mut list = st.reminders.lock().unwrap();
        let Some(r) = list.iter_mut().find(|r| r.id == id) else { return };
        if r.goal == 0 {
            return;
        }
        if r.count_date != today {
            r.count_date = today;
            r.count = 0;
        }
        let before = r.count;
        r.count = if delta > 0 { r.count + 1 } else { r.count.saturating_sub(1) };
        if delta > 0 && before < r.goal && r.count >= r.goal && celebrate_on(r, global_party) {
            celebrate = Some((r.title.clone(), r.count, r.goal));
        }
        write_reminders(app, &list);
    }
    let _ = app.emit("reminders-changed", ());
    if let Some((title, c, g)) = celebrate {
        show_celebration(app, &title, c, g);
    }
}

/// 每秒检查各条提醒。monitoring：监测总开关；g_away/g_limit：全局离开判定；idle/locked：用户当前状态；dnd：全屏免打扰中（到点的先压着）
fn tick_custom(app: &AppHandle, monitoring: bool, g_away: bool, g_limit: u64, idle: u64, locked: bool, dnd: bool) {
    let st = app.state::<AppState>();
    let (today, minute, wd) = platform::local_now();
    let now = now_epoch();
    let mut fires: Vec<Fire> = vec![];
    let mut changed = false;
    {
        let mut list = st.reminders.lock().unwrap();
        if list.is_empty() {
            return;
        }
        // 已归档且超过保留天数的一次性提醒：自动删除
        let g_days = st.settings.lock().unwrap().archive_days;
        let before = list.len();
        list.retain(|r| !archive_expired(r, &today, g_days));
        if list.len() != before {
            changed = true;
        }
        let mut rt = st.rt.lock().unwrap();
        for r in list.iter_mut() {
            // 跨天：目标计数清零，达成而暂停的提醒自动恢复
            if r.count_date != today {
                if r.count != 0 || !r.count_date.is_empty() {
                    changed = true;
                }
                r.count = 0;
                r.count_date = today.clone();
            }
            if !r.enabled {
                continue;
            }
            // 间隔提醒今天的目标已完成：不计时、不再提醒
            if goal_reached(r) {
                rt.active.insert(r.id.clone(), 0);
                rt.snoozed.remove(&r.id);
                continue;
            }
            // 稍后提醒到点了
            if let Some(&at) = rt.snoozed.get(&r.id) {
                if now >= at && !dnd {
                    rt.snoozed.remove(&r.id);
                    fires.push(Fire { why: "&why=snooze".into(), ..fire_of(r) });
                }
                continue;
            }
            match r.kind.as_str() {
                "interval" => {
                    if !monitoring || is_away(r, g_away, g_limit, idle, locked) {
                        rt.active.insert(r.id.clone(), 0); // 暂停监测或离开：清零
                        continue;
                    }
                    let c = rt.active.entry(r.id.clone()).or_insert(0);
                    *c += 1;
                    if *c >= r.interval_min.max(1) * 60 && !dnd {
                        // 全屏免打扰压后过的话，实际累计时长会比设定的间隔长
                        let why = why_interval(*c / 60);
                        *c = 0;
                        fires.push(Fire { why, ..fire_of(r) });
                    }
                }
                "daily" => {
                    let Some(t) = parse_hm(&r.time) else { continue };
                    let day_ok = r.days.is_empty() || r.days.contains(&wd);
                    if day_ok && r.last_fired != today && minute >= t && !dnd {
                        r.last_fired = today.clone();
                        changed = true;
                        fires.push(fire_of(r));
                    }
                }
                "once" => {
                    let Some(t) = parse_hm(&r.time) else { continue };
                    let due = r.date < today || (r.date == today && minute >= t);
                    if !r.done && due && !dnd {
                        r.done = true;
                        changed = true;
                        fires.push(fire_of(r));
                    }
                }
                _ => {}
            }
        }
        if changed {
            write_reminders(app, &list);
        }
    }
    if changed {
        let _ = app.emit("reminders-changed", ());
    }
    for f in fires {
        fire_custom(app, f);
    }
}

/// 后台线程：每秒检查一次。
/// 用户已经多久没动键鼠（秒）。正在全屏应用/视频/游戏里时，即使没动键鼠也算在电脑前（idle 视为 0）。
fn effective_idle(raw_idle: u64, fullscreen: bool) -> u64 {
    if fullscreen { 0 } else { raw_idle }
}

/// 下一次检查该在什么时候。按固定节拍推进而不是每次睡 1 秒：后者每轮会多出检查本身的耗时，
/// 累积起来计时越走越慢。落后太多（比如电脑刚从睡眠中醒来）就从现在重新起步，不补算。
fn next_tick(prev: Instant, now: Instant) -> Instant {
    let next = prev + Duration::from_secs(1);
    if now.saturating_duration_since(next) > Duration::from_secs(5) { now } else { next }
}

/// 全局离开判定下，用户现在是否算离开
fn is_user_away(g_away: bool, g_limit_secs: u64, idle_secs: u64, locked: bool) -> bool {
    g_away && (idle_secs >= g_limit_secs || locked)
}

fn start_timer(app: AppHandle) {
    let mut deadline = Instant::now();
    thread::spawn(move || loop {
        deadline = next_tick(deadline, Instant::now());
        thread::sleep(deadline.saturating_duration_since(Instant::now()));
        let (monitoring, g_away, g_limit, fullscreen_dnd) = {
            let st = app.state::<AppState>();
            let s = st.settings.lock().unwrap();
            (s.monitoring, s.away_detect, s.idle_threshold_min * 60, s.fullscreen_dnd)
        };
        let fullscreen = platform::is_do_not_disturb();
        let idle = effective_idle(user_idle::UserIdle::get_time().map(|i| i.as_seconds()).unwrap_or(0), fullscreen);
        let locked = platform::is_session_locked();
        let dnd = fullscreen_dnd && fullscreen;
        {
            let st = app.state::<AppState>();
            let away = is_user_away(g_away, g_limit, idle, locked);
            *st.away.lock().unwrap() = away;
            let mut c = st.at_pc.lock().unwrap();
            *c = if away { 0 } else { *c + 1 };
        }
        tick_custom(&app, monitoring, g_away, g_limit, idle, locked, dnd);
        let update = app.state::<AppState>().update_popup.lock().unwrap().take_due(now_epoch(), dnd);
        if let Some(v) = update {
            fire_custom(&app, update_fire(lang(&app), &v));
        }
        pump_queue(&app);
        // 界面跟着这个节拍刷新，不自己另外计时，数字才不会跳
        let _ = app.emit("tick", ());
    });
}

/// 关闭提醒弹窗。snooze=true 记下稍后提醒时间；否则算"完成"（有每日目标的会记一次）。预览窗口只关闭，不动任何状态。
#[tauri::command]
fn dismiss_reminder(app: AppHandle, state: State<AppState>, snooze: bool, preview: Option<bool>, rid: Option<String>) {
    let rid = rid.unwrap_or_default();
    if preview != Some(true) && !rid.is_empty() {
        *state.custom_open.lock().unwrap() = None;
        if rid == UPDATE_ID {
            if snooze {
                state.update_popup.lock().unwrap().snooze(now_epoch());
            } else {
                // 打开主窗口让用户看到下载进度，由界面走和横幅按钮相同的安装流程
                show_main(&app);
                let _ = app.emit("install-update", ());
            }
        } else if snooze {
            let mins = state.reminders.lock().unwrap().iter().find(|r| r.id == rid).map(|r| r.snooze_min);
            if let Some(m) = mins {
                state.rt.lock().unwrap().snoozed.insert(rid, now_epoch() + m.max(1) * 60);
            }
        } else {
            adjust_count(&app, &rid, 1);
        }
    }
    if let Some(w) = app.get_webview_window("reminder") {
        let _ = w.destroy();
    }
    pump_queue(&app);
}

/// 提醒列表里的 +1 / −1
#[tauri::command]
fn adjust_count_cmd(app: AppHandle, id: String, delta: i32) {
    adjust_count(&app, &id, delta.clamp(-1, 1));
}

/// 首次运行时预置的一条"喝水"提醒（之后想删就删）
fn water_preset(l: &str) -> Reminder {
    Reminder {
        id: "preset-water".into(),
        kind: "interval".into(),
        title: trk(l, "waterTitle", "喝水", "Drink water").into(),
        body: trk(l, "waterBody", "起来活动一下，顺便喝杯水吧", "Stand up, move a little and have a glass of water").into(),
        icon: "💧".into(),
        interval_min: 45,
        goal: 8,
        action_label: trk(l, "waterAction", "我喝了 ✓", "I drank ✓").into(),
        ..Default::default()
    }
}

fn write_settings(app: &AppHandle, settings: &Settings) -> Result<(), String> {
    let path = settings_path(app).ok_or("无法获取配置目录")?;
    fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
    let json = serde_json::to_string_pretty(settings).map_err(|e| e.to_string())?;
    fs::write(&path, json).map_err(|e| e.to_string())
}

/// 托盘菜单：暂停/恢复监测。写入配置并通知设置页刷新。
fn toggle_monitoring(app: &AppHandle) {
    let on = !app.state::<AppState>().settings.lock().unwrap().monitoring;
    set_monitoring(app, on);
}

#[tauri::command]
fn get_settings(state: State<AppState>) -> Settings {
    state.settings.lock().unwrap().clone()
}

#[tauri::command]
fn save_settings(app: AppHandle, state: State<AppState>, settings: Settings) -> Result<(), String> {
    let l = resolve_lang(&settings.language);
    if settings.language != "auto" && !LANGS.contains(&settings.language.as_str()) {
        return Err(tr(l, "无效的语言", "Invalid language").into());
    }
    if !sound::NAMES.contains(&settings.sound.as_str()) || settings.sound_volume > 100 {
        return Err(tr(l, "无效的提示音设置", "Invalid sound settings").into());
    }
    if !["auto", "light", "dark"].contains(&settings.theme.as_str()) {
        return Err(tr(l, "无效的外观设置", "Invalid appearance setting").into());
    }
    if settings.archive_days > 3650 {
        return Err(tr(l, "无效的自动删除天数", "Invalid auto-delete days").into());
    }
    if settings.idle_threshold_min == 0 {
        return Err(tr(l, "时间必须大于 0", "Time must be greater than 0").into());
    }
    if settings.monitor.is_empty() || settings.monitor.len() > 200 {
        return Err(tr(l, "无效的显示器", "Invalid monitor").into());
    }
    let ok = |v: f64| v.is_finite() && (0.0..=1.0).contains(&v);
    if !ok(settings.pos_x) || !ok(settings.pos_y) {
        return Err(tr(l, "无效的提醒位置", "Invalid reminder position").into());
    }
    // 监测开关由 set_monitoring 命令单独管理：设置页保存时不覆盖它，
    // 避免设置页里尚未同步的旧值把托盘刚改的开关又改回去
    let mut settings = settings;
    settings.monitoring = state.settings.lock().unwrap().monitoring;
    write_settings(&app, &settings)?;

    let launcher = app.autolaunch();
    let res = if settings.autostart { launcher.enable() } else { launcher.disable() };
    res.map_err(|e| e.to_string())?;

    *state.settings.lock().unwrap() = settings;
    apply_tray_text(&app); // 语言可能变了
    app.set_theme(current_theme(&app));
    Ok(())
}

/// 列出所有显示器，供设置页选择。按从左到右、从上到下排序。
#[tauri::command]
fn list_monitors(app: AppHandle) -> Vec<MonitorInfo> {
    let primary_id = app.primary_monitor().ok().flatten().map(|m| monitor_id(&m));
    let mut ms = app.available_monitors().unwrap_or_default();
    ms.sort_by_key(|m| (m.position().x, m.position().y));
    ms.iter()
        .enumerate()
        .map(|(i, m)| {
            // Windows 设备名形如 \\.\DISPLAY2，取末尾数字作为显示器编号，与系统"显示设置"里的编号一致
            let n = m
                .name()
                .and_then(|s| {
                    let digits: String =
                        s.chars().rev().take_while(|c| c.is_ascii_digit()).collect::<Vec<_>>().into_iter().rev().collect();
                    digits.parse::<usize>().ok()
                })
                .unwrap_or(i + 1);
            let id = monitor_id(m);
            MonitorInfo {
                index: n,
                primary: primary_id.as_deref() == Some(id.as_str()),
                width: m.size().width,
                height: m.size().height,
                id,
            }
        })
        .collect()
}

/// 设置页的监测开关。
#[tauri::command]
fn set_monitoring_cmd(app: AppHandle, on: bool) {
    set_monitoring(&app, on);
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct UpdateInfo {
    /// 是否有可用的新版本
    available: bool,
    /// 当前运行的版本
    current: String,
    /// 新版本号（无新版本时为空）
    version: String,
    /// 更新说明
    notes: String,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct UpdateProgress {
    downloaded: u64,
    total: Option<u64>,
    /// 下载完毕，正在安装
    finished: bool,
}

/// 检查是否有新版本。只检查，不下载；发现新版本后等用户在设置页确认再安装。
#[tauri::command]
async fn check_update(app: AppHandle) -> Result<UpdateInfo, String> {
    let current = app.package_info().version.to_string();
    if UPDATE_REPO.trim().is_empty() {
        return Err("not_configured".into());
    }
    let manifest = format!("https://github.com/{UPDATE_REPO}/releases/latest/download/latest.json");
    // 逐个源尝试，第一个能读到版本清单的为准
    let mut result = Err(String::new());
    let mut mirror = 0;
    for i in 0..UPDATE_MIRRORS.len() {
        let url = tauri::Url::parse(&mirrored(i, &manifest)).map_err(|e| e.to_string())?;
        let updater = app
            .updater_builder()
            .endpoints(vec![url])
            .map_err(|e| e.to_string())?
            .timeout(Duration::from_secs(15))
            .build()
            .map_err(|e| e.to_string())?;
        result = updater.check().await.map_err(|e| e.to_string());
        if result.is_ok() {
            mirror = i;
            break;
        }
    }
    let found = result?;
    let info = match &found {
        Some(u) => UpdateInfo {
            available: true,
            current,
            version: u.version.clone(),
            notes: u.body.clone().unwrap_or_default(),
        },
        None => UpdateInfo { available: false, current, version: String::new(), notes: String::new() },
    };
    *app.state::<AppState>().pending_update.lock().unwrap() = found.map(|u| (u, mirror));
    Ok(info)
}

/// 下载并安装已发现的新版本，然后重启。下载进度通过 update-progress 事件通知设置页。
/// 更新包的签名会用内置公钥校验，校验不过不会安装。
#[tauri::command]
async fn install_update(app: AppHandle) -> Result<(), String> {
    let (update, first) = app
        .state::<AppState>()
        .pending_update
        .lock()
        .unwrap()
        .clone()
        .ok_or(tr(lang(&app), "没有可安装的新版本，请先检查更新", "No update to install. Check for updates first."))?;
    // 版本清单里的下载地址指向 GitHub；下载失败（连不上、超时、内容校验不过）就换下一个源
    let origin = update.download_url.to_string();
    let mut error = String::new();
    for i in mirror_order(first) {
        let mut attempt = update.clone();
        attempt.download_url = tauri::Url::parse(&mirrored(i, &origin)).map_err(|e| e.to_string())?;
        attempt.timeout = Some(Duration::from_secs(DOWNLOAD_TIMEOUT_SECS));
        let mut downloaded: u64 = 0;
        let progress_app = app.clone();
        let result = attempt
            .download(
                move |chunk, total| {
                    downloaded += chunk as u64;
                    let _ = progress_app.emit("update-progress", UpdateProgress { downloaded, total, finished: false });
                },
                || {},
            )
            .await;
        match result {
            Ok(bytes) => {
                let _ = app.emit("update-progress", UpdateProgress { downloaded: 0, total: None, finished: true });
                attempt.install(bytes).map_err(|e| e.to_string())?;
                error.clear();
                break;
            }
            Err(e) => error = e.to_string(),
        }
    }
    if !error.is_empty() {
        return Err(error);
    }
    // Windows 上安装程序启动后会自动退出并重启应用；macOS/Linux 需要自己重启
    app.restart();
}

#[tauri::command]
fn list_reminders(state: State<AppState>) -> Vec<Reminder> {
    state.reminders.lock().unwrap().clone()
}

/// 保存整份提醒列表。返回校正后的列表（含程序维护的运行状态）。
#[tauri::command]
fn save_reminders(app: AppHandle, state: State<AppState>, list: Vec<Reminder>) -> Result<Vec<Reminder>, String> {
    let l = lang(&app);
    if list.len() > 100 {
        return Err(tr(l, "提醒最多 100 条", "At most 100 reminders").into());
    }
    let (today, minute, _) = platform::local_now();
    let old = state.reminders.lock().unwrap().clone();
    let mut list = list;
    for r in list.iter_mut() {
        r.title = r.title.trim().to_string();
        r.body = r.body.trim().to_string();
        r.icon = r.icon.trim().to_string();
        if r.id.is_empty() || r.id.len() > 64 {
            return Err(tr(l, "无效的提醒", "Invalid reminder").into());
        }
        if r.title.is_empty() || r.title.chars().count() > 60 {
            return Err(tr(l, "标题不能为空，且不超过 60 个字", "Title is required (max 60 characters)").into());
        }
        r.action_label = r.action_label.trim().to_string();
        if r.action_label.chars().count() > 20 {
            return Err(tr(l, "按钮文字过长", "Button text is too long").into());
        }
        if r.kind != "interval" {
            r.goal = 0;
            r.celebrate_override = false;
            r.away_override = false;
        }
        let pos_ok = |v: f64| v.is_finite() && (0.0..=1.0).contains(&v);
        if r.pos_override && (!pos_ok(r.pos_x) || !pos_ok(r.pos_y) || r.monitor.is_empty() || r.monitor.len() > 200) {
            return Err(tr(l, "无效的提醒位置", "Invalid reminder position").into());
        }
        if r.archive_days > 3650 {
            return Err(tr(l, "无效的自动删除天数", "Invalid auto-delete days").into());
        }
        if r.goal > 50 {
            return Err(tr(l, "每日目标需在 1~50 次之间", "Daily goal must be between 1 and 50").into());
        }
        if r.away_override && !(1..=240).contains(&r.idle_min) {
            return Err(tr(l, "离开判定时间需在 1~240 分钟之间", "Idle time must be 1-240 minutes").into());
        }
        if r.body.chars().count() > 200 || r.icon.chars().count() > 8 {
            return Err(tr(l, "内容过长", "Text is too long").into());
        }
        if !["interval", "daily", "once"].contains(&r.kind.as_str()) {
            return Err(tr(l, "无效的提醒类型", "Invalid reminder type").into());
        }
        if !(1..=240).contains(&r.snooze_min) {
            return Err(tr(l, "稍后提醒需在 1~240 分钟之间", "Snooze must be 1-240 minutes").into());
        }
        if r.kind == "interval" && !(1..=1440).contains(&r.interval_min) {
            return Err(tr(l, "间隔需在 1~1440 分钟之间", "Interval must be 1-1440 minutes").into());
        }
        if r.kind != "interval" && parse_hm(&r.time).is_none() {
            return Err(tr(l, "无效的时间", "Invalid time").into());
        }
        if r.kind == "once" && !valid_date(&r.date) {
            return Err(tr(l, "无效的日期", "Invalid date").into());
        }
        if r.days.iter().any(|d| *d > 6) {
            return Err(tr(l, "无效的星期", "Invalid weekday").into());
        }
        r.days.sort_unstable();
        r.days.dedup();
        // 计划相关的内容没变就沿用原来的运行状态；新建或改了计划，就重新算
        let o = old.iter().find(|o| o.id == r.id);
        let same = o.is_some_and(|o| {
            o.kind == r.kind
                && o.time == r.time
                && o.date == r.date
                && o.days == r.days
                && o.interval_min == r.interval_min
                && o.enabled == r.enabled
        });
        // 今天已完成的次数永远沿用旧值（改目标、改计划都不清零）；新建的从 0 开始
        match o {
            Some(o) => {
                r.count = o.count;
                r.count_date = o.count_date.clone();
            }
            None => {
                r.count = 0;
                r.count_date = String::new();
            }
        }
        if let (Some(o), true) = (o, same) {
            r.last_fired = o.last_fired.clone();
            r.done = o.done;
        } else {
            r.done = false;
            // 每天提醒：今天的时间已经过了就不再补提醒，从下一次开始
            let passed = parse_hm(&r.time).is_some_and(|t| t <= minute);
            r.last_fired = if r.kind == "daily" && passed { today.clone() } else { String::new() };
        }
    }
    {
        let mut rt = state.rt.lock().unwrap();
        let ids: Vec<&String> = list.iter().filter(|r| r.enabled).map(|r| &r.id).collect();
        rt.active.retain(|k, _| ids.contains(&k));
        rt.snoozed.retain(|k, _| ids.contains(&k));
    }
    write_reminders(&app, &list);
    *state.reminders.lock().unwrap() = list.clone();
    Ok(list)
}

/// 编辑器里的"测试"：按当前填写的内容演示一次弹窗，不影响任何状态
/// 列表里显示的"距下次提醒还有多久"
#[derive(serde::Serialize)]
struct Eta {
    /// 距离下次提醒的秒数；None = 不会再提醒（关闭 / 已完成）
    secs: Option<u64>,
    /// running 计时中；paused 监测暂停或已离开（计时暂停）；done 今日目标已达成/一次性已提醒；off 已关闭
    state: &'static str,
}

/// 公历日期 -> 从 1970-01-01 起的天数（Howard Hinnant 算法）
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

fn date_days(s: &str) -> Option<i64> {
    let mut it = s.split('-');
    let (y, m, d) = (it.next()?.parse().ok()?, it.next()?.parse().ok()?, it.next()?.parse().ok()?);
    Some(days_from_civil(y, m, d))
}

/// 计算一条提醒距下次提醒的时间。today/minute/wd 是当前本地日期、分钟数、星期（周一=0）。
fn eta_of(r: &Reminder, today: &str, minute: u32, wd: u8, active: u64, snooze_at: Option<u64>, now: u64, paused: bool) -> Eta {
    if !r.enabled {
        return Eta { secs: None, state: "off" };
    }
    if goal_reached(r) {
        return Eta { secs: None, state: "done" };
    }
    if let Some(at) = snooze_at {
        return Eta { secs: Some(at.saturating_sub(now)), state: "running" };
    }
    match r.kind.as_str() {
        "interval" => {
            let total = r.interval_min.max(1) * 60;
            Eta { secs: Some(total.saturating_sub(active)), state: if paused { "paused" } else { "running" } }
        }
        "daily" => {
            let Some(t) = parse_hm(&r.time) else { return Eta { secs: None, state: "off" } };
            for d in 0..8u32 {
                let day_ok = r.days.is_empty() || r.days.contains(&(((wd as u32 + d) % 7) as u8));
                if !day_ok {
                    continue;
                }
                if d == 0 {
                    if r.last_fired == today {
                        continue;
                    }
                    let secs = if minute >= t { 0 } else { (t - minute) as u64 * 60 };
                    return Eta { secs: Some(secs), state: "running" };
                }
                return Eta { secs: Some(((d * 1440 + t) as u64 - minute as u64) * 60), state: "running" };
            }
            Eta { secs: None, state: "off" }
        }
        "once" => {
            if r.done {
                return Eta { secs: None, state: "done" };
            }
            let Some(t) = parse_hm(&r.time) else { return Eta { secs: None, state: "off" } };
            let (Some(d), Some(n)) = (date_days(&r.date), date_days(today)) else { return Eta { secs: None, state: "off" } };
            let mins = (d - n) * 1440 + t as i64 - minute as i64;
            Eta { secs: Some(mins.max(0) as u64 * 60), state: "running" }
        }
        _ => Eta { secs: None, state: "off" },
    }
}

#[derive(Serialize)]
struct Usage {
    /// 已连续在电脑前的秒数
    secs: u64,
    away: bool,
}

/// 已连续在电脑前操作了多少秒
#[tauri::command]
fn usage_secs(state: State<AppState>) -> Usage {
    Usage { secs: *state.at_pc.lock().unwrap(), away: *state.away.lock().unwrap() }
}

#[tauri::command]
fn reminder_etas(state: State<AppState>) -> HashMap<String, Eta> {
    let (today, minute, wd) = platform::local_now();
    let now = now_epoch();
    let (monitoring, g_away, g_limit) = {
        let s = state.settings.lock().unwrap();
        (s.monitoring, s.away_detect, s.idle_threshold_min * 60)
    };
    let idle = effective_idle(
        user_idle::UserIdle::get_time().map(|i| i.as_seconds()).unwrap_or(0),
        platform::is_do_not_disturb(),
    );
    let locked = platform::is_session_locked();
    let list = state.reminders.lock().unwrap();
    let rt = state.rt.lock().unwrap();
    list.iter()
        .map(|r| {
            let paused = !monitoring || is_away(r, g_away, g_limit, idle, locked);
            let active = rt.active.get(&r.id).copied().unwrap_or(0);
            (r.id.clone(), eta_of(r, &today, minute, wd, active, rt.snoozed.get(&r.id).copied(), now, paused))
        })
        .collect()
}

#[tauri::command]
fn test_custom_reminder(app: AppHandle, state: State<AppState>, reminder: Reminder) {
    let busy = state.custom_open.lock().unwrap().is_some();
    if busy && app.get_webview_window("reminder").is_some() {
        return;
    }
    open_popup(&app, fire_of(&reminder), true);
}

/// 设置页的"试听"：按界面上当前选的音效和音量播放（不要求已保存）
#[tauri::command]
fn preview_sound(sound: String, volume: u32) {
    if sound::NAMES.contains(&sound.as_str()) {
        sound::play(&sound, volume.min(100));
    }
}

/// 界面静默检查到新版本时调用
#[tauri::command]
fn notify_update(state: State<AppState>, version: String) {
    state.update_popup.lock().unwrap().found(&version, now_epoch());
}

#[tauri::command]
fn preview_celebration(app: AppHandle, title: Option<String>, goal: Option<u32>) {
    // 编辑页传入这条提醒的标题和目标次数；设置页不传，用示例
    let title = title.unwrap_or_else(|| trk(lang(&app), "waterTitle", "喝水", "Drink water").into());
    let goal = goal.unwrap_or(8).clamp(1, 50);
    show_celebration(&app, &title, goal, goal);
}

#[tauri::command]
fn test_reminder(app: AppHandle) {
    show_preview(&app);
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            // `water-reminder.exe --remind`：让已运行的实例立刻弹一次提醒（便于调试位置）
            if args.iter().any(|a| a == "--celebrate") {
                // 预览庆祝动画（调试用）
                show_celebration(app, trk(lang(app), "waterTitle", "喝水", "Drink water"), 8, 8);
            } else if args.iter().any(|a| a == "--remind") {
                show_preview(app);
            } else {
                show_main(app);
            }
        }))
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec!["--autostart"]),
        ))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(AppState::default())
        .invoke_handler(tauri::generate_handler![
            get_settings,
            save_settings,
            list_monitors,
            dismiss_reminder,
            test_reminder,
            set_monitoring_cmd,
            adjust_count_cmd,
            check_update,
            install_update,
            list_reminders,
            save_reminders,
            test_custom_reminder,
            reminder_etas,
            preview_sound,
            preview_celebration,
            notify_update,
            usage_secs
        ])
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                match window.label() {
                    // 设置窗口：关闭只是隐藏，程序继续常驻托盘
                    "main" => {
                        api.prevent_close();
                        let _ = window.hide();
                    }
                    // 提醒窗口：只能通过按钮关闭
                    "reminder" => api.prevent_close(),
                    _ => {}
                }
            }
        })
        .setup(|app| {
            let handle = app.handle().clone();

            // macOS：只在菜单栏显示，不出现在 Dock
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);

            *app.state::<AppState>().settings.lock().unwrap() = load_settings(&handle);
            handle.set_theme(current_theme(&handle));
            // 第一次运行（还没有提醒文件）时预置一条"喝水"提醒
            let first_run = reminders_path(&handle).is_some_and(|p| !p.exists());
            let mut list = load_reminders(&handle);
            if first_run {
                list = vec![water_preset(lang(&handle))];
                write_reminders(&handle, &list);
            }
            *app.state::<AppState>().reminders.lock().unwrap() = list;

            let open = MenuItem::with_id(app, "open", "", true, None::<&str>)?;
            let toggle = MenuItem::with_id(app, "toggle", "", true, None::<&str>)?;
            let test = MenuItem::with_id(app, "test", "", true, None::<&str>)?;
            let party = MenuItem::with_id(app, "celebrate", "", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open, &toggle, &test, &party, &quit])?;

            let tray = TrayIconBuilder::new()
                .icon(app.default_window_icon().unwrap().clone())
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "open" => show_main(app),
                    "toggle" => toggle_monitoring(app),
                    "test" => show_preview(app),
                    "celebrate" => {
                        show_celebration(app, trk(lang(app), "waterTitle", "喝水", "Drink water"), 8, 8);
                    }
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        show_main(tray.app_handle());
                    }
                })
                .build(app)?;
            *app.state::<AppState>().tray_ui.lock().unwrap() = Some(TrayUi { tray, open, toggle, test, party, quit });
            apply_tray_text(&handle);

            start_timer(handle.clone());

            // 开机自启时静默驻留托盘；手动启动则显示设置窗口
            if !std::env::args().any(|a| a == "--autostart") {
                show_main(&handle);
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running the app");
}








#[cfg(test)]
mod tests {
    use super::*;

    fn interval(goal: u32, count: u32) -> Reminder {
        Reminder { kind: "interval".into(), goal, count, ..Default::default() }
    }

    #[test]
    fn celebration_follows_global_unless_overridden() {
        let r = interval(8, 0);
        assert!(celebrate_on(&r, true));
        assert!(!celebrate_on(&r, false));
        let own = Reminder { celebrate_override: true, celebrate: true, ..interval(8, 0) };
        assert!(celebrate_on(&own, false));
        let off = Reminder { celebrate_override: true, celebrate: false, ..interval(8, 0) };
        assert!(!celebrate_on(&off, true));
    }

    #[test]
    fn update_sources_fall_back_in_order() {
        let url = "https://github.com/a/b/releases/download/v1/x.exe";
        assert_eq!(mirrored(0, url), url);
        assert_eq!(mirrored(1, url), format!("https://gh-proxy.com/{url}"));
        assert!(tauri::Url::parse(&mirrored(2, url)).unwrap().as_str().ends_with(url));
        assert_eq!(mirror_order(0).collect::<Vec<_>>(), [0, 1, 2]);
        assert_eq!(mirror_order(2).collect::<Vec<_>>(), [2, 0, 1]);
    }

    #[test]
    fn update_popup_shows_once_per_version() {
        let mut p = UpdatePopup::default();
        p.found("0.2.0", 100);
        assert_eq!(p.take_due(100, true), None); // 全屏时压着
        assert_eq!(p.take_due(101, false).as_deref(), Some("0.2.0"));
        p.found("0.2.0", 200); // 下一次定时检查发现同一版本：不再打扰
        assert_eq!(p.take_due(200, false), None);
        p.snooze(200);
        assert_eq!(p.take_due(200 + 3599, false), None);
        assert_eq!(p.take_due(200 + 3600, false).as_deref(), Some("0.2.0"));
        p.found("0.3.0", 5000);
        assert_eq!(p.take_due(5000, false).as_deref(), Some("0.3.0"));
    }

    #[test]
    fn timer_keeps_a_steady_beat() {
        let t = Instant::now();
        let s = Duration::from_secs;
        // 检查耗时不会累积：下一拍仍按上一拍 +1 秒
        assert_eq!(next_tick(t, t + Duration::from_millis(30)), t + s(1));
        // 短暂卡顿：节拍不变，随后立刻补上
        assert_eq!(next_tick(t, t + s(3)), t + s(1));
        // 睡眠唤醒：从现在重新起步
        assert_eq!(next_tick(t, t + s(3600)), t + s(3600));
    }

    #[test]
    fn home_timer_respects_the_away_switch() {
        assert!(is_user_away(true, 300, 300, false));
        assert!(is_user_away(true, 300, 0, true));
        assert!(!is_user_away(false, 300, 9999, true));
    }

    #[test]
    fn away_follows_global_by_default() {
        let r = interval(0, 0);
        // 全局开、5 分钟：空闲 4 分钟不算离开，5 分钟算
        assert!(!is_away(&r, true, 300, 240, false));
        assert!(is_away(&r, true, 300, 300, false));
        // 全局关：空闲再久、锁屏都不算离开
        assert!(!is_away(&r, false, 300, 9999, true));
    }

    #[test]
    fn own_away_setting_beats_global() {
        // 全局开 5 分钟，但这条单独设为 1 分钟：空闲 90 秒就算离开
        let r = Reminder { away_override: true, away_detect: true, idle_min: 1, ..interval(0, 0) };
        assert!(is_away(&r, true, 300, 90, false));
        // 全局关，但这条单独打开：仍然生效
        assert!(is_away(&r, false, 300, 90, false));
        // 全局开，但这条单独关闭：空闲再久、锁屏都不算离开
        let off = Reminder { away_override: true, away_detect: false, ..interval(0, 0) };
        assert!(!is_away(&off, true, 300, 9999, true));
        // 单独设置时锁屏算离开
        assert!(is_away(&r, false, 300, 0, true));
    }

    #[test]
    fn goal_reached_rules() {
        assert!(!goal_reached(&interval(0, 5))); // 没设目标
        assert!(!goal_reached(&interval(8, 7)));
        assert!(goal_reached(&interval(8, 8)));
        assert!(goal_reached(&interval(8, 9)));
        let daily = Reminder { kind: "daily".into(), goal: 3, count: 3, ..Default::default() };
        assert!(!goal_reached(&daily)); // 只有间隔提醒有目标
    }

    #[test]
    fn eta_rules() {
        let iv = Reminder { enabled: true, interval_min: 10, ..interval(0, 0) };
        let e = eta_of(&iv, "2026-12-21", 600, 0, 100, None, 0, false);
        assert_eq!((e.secs, e.state), (Some(500), "running"));
        assert_eq!(eta_of(&iv, "2026-12-21", 600, 0, 100, None, 0, true).state, "paused");
        let off = Reminder { enabled: false, ..interval(2, 2) };
        assert_eq!(eta_of(&off, "d", 0, 0, 0, None, 0, false).state, "off");
        let done = Reminder { enabled: true, ..interval(2, 2) };
        assert_eq!(eta_of(&done, "d", 0, 0, 0, None, 0, false).state, "done");
        assert_eq!(eta_of(&iv, "d", 0, 0, 0, Some(130), 100, false).secs, Some(30));
        let dl = Reminder { enabled: true, kind: "daily".into(), time: "18:00".into(), ..Default::default() };
        assert_eq!(eta_of(&dl, "2026-12-21", 1020, 0, 0, None, 0, false).secs, Some(3600));
        let fired = Reminder { last_fired: "2026-12-21".into(), ..dl.clone() };
        assert_eq!(eta_of(&fired, "2026-12-21", 1080, 0, 0, None, 0, false).secs, Some(86400));
        // 工作日 18:00，周五(4) 已触发 -> 下周一，3 天
        let wk = Reminder { days: vec![0, 1, 2, 3, 4], last_fired: "t".into(), ..dl.clone() };
        assert_eq!(eta_of(&wk, "t", 1080, 4, 0, None, 0, false).secs, Some(3 * 86400));
        // 一次性：后天 09:00，现在 08:00 -> 2 天 + 1 小时
        let once = Reminder { enabled: true, kind: "once".into(), date: "2026-12-23".into(), time: "09:00".into(), ..Default::default() };
        assert_eq!(eta_of(&once, "2026-12-21", 480, 0, 0, None, 0, false).secs, Some((2 * 1440 + 60) * 60));
    }

    #[test]
    fn archive_auto_delete() {
        let once = |date: &str, done: bool| Reminder { kind: "once".into(), date: date.into(), done, ..Default::default() };
        // 未归档（日期在未来且没触发）永远不删
        assert!(!archive_expired(&once("2026-12-30", false), "2026-12-21", 1));
        // 全局 0 = 从不
        assert!(!archive_expired(&once("2026-01-01", true), "2026-12-21", 0));
        // 全局 30 天：过了 30 天才删
        assert!(!archive_expired(&once("2026-12-01", true), "2026-12-21", 30));
        assert!(archive_expired(&once("2026-11-21", true), "2026-12-21", 30));
        // 单独设置优先：单独 7 天（全局从不）会删，单独从不（全局 7 天）不删
        let own7 = Reminder { archive_override: true, archive_days: 7, ..once("2026-12-10", true) };
        assert!(archive_expired(&own7, "2026-12-21", 0));
        let own0 = Reminder { archive_override: true, archive_days: 0, ..once("2026-12-10", true) };
        assert!(!archive_expired(&own0, "2026-12-21", 7));
        // 日期已过但没触发（比如被关闭）也算归档
        assert!(archive_expired(&once("2026-12-01", false), "2026-12-21", 7) || false);
        // 非一次性不受影响
        let iv = Reminder { kind: "interval".into(), done: true, ..Default::default() };
        assert!(!archive_expired(&iv, "2026-12-21", 1));
    }

    #[test]
    fn fullscreen_counts_as_present() {
        assert_eq!(effective_idle(900, true), 0); // 全屏看视频，键鼠没动也算在场
        assert_eq!(effective_idle(900, false), 900);
        let r = interval(0, 0);
        // 全屏时不会被判定为离开；非全屏同样的空闲时长则会
        assert!(!is_away(&r, true, 300, effective_idle(900, true), false));
        assert!(is_away(&r, true, 300, effective_idle(900, false), false));
        // 但锁屏仍然算离开
        assert!(is_away(&r, true, 300, effective_idle(900, true), true));
    }

    #[test]
    fn time_and_date_parsing() {
        assert_eq!(parse_hm("09:05"), Some(545));
        assert_eq!(parse_hm("24:00"), None);
        assert_eq!(parse_hm("9:05"), None);
        assert!(valid_date("2026-12-31"));
        assert!(!valid_date("2026-13-01"));
        assert!(!valid_date("26-12-31"));
    }
}










