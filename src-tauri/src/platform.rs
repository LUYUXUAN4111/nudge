//! 平台相关检测：锁屏、全屏/演示（免打扰）。非 Windows 平台暂返回 false。

/// 是否处于锁屏（或 UAC 等安全桌面）状态。
#[cfg(windows)]
pub fn is_session_locked() -> bool {
    use windows_sys::Win32::System::StationsAndDesktops::{CloseDesktop, OpenInputDesktop};
    unsafe {
        // 锁屏时输入桌面是 Winlogon 桌面，普通进程打开会失败
        let h = OpenInputDesktop(0, 0, 0x0100 /* DESKTOP_SWITCHDESKTOP */);
        if (h as usize) == 0 {
            true
        } else {
            CloseDesktop(h);
            false
        }
    }
}

/// 用户是否正在全屏应用、游戏或演示中（此时不应打扰）。
#[cfg(windows)]
pub fn is_do_not_disturb() -> bool {
    use windows_sys::Win32::UI::Shell::SHQueryUserNotificationState;
    let mut state = 0;
    let hr = unsafe { SHQueryUserNotificationState(&mut state) };
    // 2=全屏应用(BUSY) 3=D3D 独占全屏 4=演示模式
    hr >= 0 && matches!(state, 2 | 3 | 4)
}

#[cfg(not(windows))]
pub fn is_session_locked() -> bool {
    false
}

#[cfg(not(windows))]
pub fn is_do_not_disturb() -> bool {
    false
}

/// 本地当前时间：(日期 YYYY-MM-DD, 当天第几分钟 0~1439, 星期 0=周一..6=周日)。以系统时区为准。
#[cfg(windows)]
pub fn local_now() -> (String, u32, u8) {
    use windows_sys::Win32::System::SystemInformation::GetLocalTime;
    let mut t: windows_sys::Win32::Foundation::SYSTEMTIME = unsafe { std::mem::zeroed() };
    unsafe { GetLocalTime(&mut t) };
    // wDayOfWeek：0=周日 .. 6=周六 → 转成 0=周一 .. 6=周日
    let wd = ((t.wDayOfWeek + 6) % 7) as u8;
    (
        format!("{:04}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay),
        t.wHour as u32 * 60 + t.wMinute as u32,
        wd,
    )
}

#[cfg(not(windows))]
pub fn local_now() -> (String, u32, u8) {
    unsafe {
        let now = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&now, &mut tm);
        let wd = ((tm.tm_wday + 6) % 7) as u8;
        (
            format!("{:04}-{:02}-{:02}", tm.tm_year + 1900, tm.tm_mon + 1, tm.tm_mday),
            tm.tm_hour as u32 * 60 + tm.tm_min as u32,
            wd,
        )
    }
}
