# 提个醒 · Nudge

**简体中文** | [English](README.en.md)

一个常驻后台的桌面提醒小工具（Windows，兼顾 macOS），基于 Tauri 2 + Svelte 5。
它会记住你"连续在电脑前"多久，到点用一个轻巧的小卡片从屏幕边缘滑出来提醒你：喝水、起身、护眼、下班打卡……

<p align="center">
  <img src="docs/img/zh-main.png" width="300" alt="主界面" />
  <img src="docs/img/zh-new.png" width="300" alt="新建提醒" />
  <img src="docs/img/zh-settings.png" width="300" alt="详细设置" />
</p>

## 功能

- **三种提醒**：间隔（用电脑累计一段时间后提醒）、定时（每天或每周固定几天）、一次性（指定日期时间，过后自动归档）。
- **每日目标次数**：间隔提醒可设目标（例如每天喝 8 次水），点"完成"计数，达标后当天不再打扰，次日自动恢复，并有庆祝动画。
- **离开判定**：无操作或锁屏时间过长就清零计时；可全局设置，单条提醒可单独覆盖（单独的优先）。
- **全屏不打扰**：全屏应用、游戏、演示、看视频时延后提醒，并把全屏视为"在场"。
- **提醒位置**：拖动小卡片自由选位置、选显示器；全局设置，也可每条单独设置。
- **提示音**：5 种合成音效，可调音量、可试听。
- **我的提醒列表**：全部 / 间隔 / 定时 / 一次性标签，实时倒计时与进度条；显示"已连续在电脑前"多久。
- **归档管理**：已完成的一次性提醒自动归档，可一键清空，也可设置多少天后自动删除。
- **外观**：深色模式、字体大小（小/中/大）、内置霞鹜文楷字体。
- **多语言**：简体中文、繁體中文、English、日本語、한국어、Français、Deutsch、Русский、Español、Português，可跟随系统。
- **常驻托盘、开机自启、自动更新**（从 GitHub Releases 检查，点"立即更新"才会安装）。

## 下载

到 [Releases](https://github.com/LUYUXUAN4111/nudge/releases) 下载安装包。

## 开发

```powershell
npm install
npm run tauri dev      # 开发运行
npm run tauri build    # 打包（Windows 生成 NSIS 安装包）
```

需要 Node 20+ 和 Rust（MSVC 工具链）。发布流程见 [RELEASING.md](RELEASING.md)。

## 许可

内置字体为霞鹜文楷（SIL OFL 1.1），许可文本见 `src/fonts/LICENSE-LXGW-WenKai.txt`。
