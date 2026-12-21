//! 提醒提示音：不依赖任何音频文件，直接合成一小段 WAV 播放。
//! Windows 用系统自带的 winmm PlaySound，macOS 用 afplay；音量通过样本幅度控制。

use std::f32::consts::TAU;

/// 可选的音效（界面里的名称在前端翻译）
pub const NAMES: [&str; 5] = ["chime", "bell", "drop", "pop", "soft"];
const SR: u32 = 44100;

/// 在 out 里叠加一个带泛音的音：起音很快，之后按指数衰减
fn add_tone(out: &mut Vec<f32>, start: f32, freq: f32, dur: f32, amp: f32, decay: f32, harm: &[(f32, f32)]) {
    let s0 = (start * SR as f32) as usize;
    let n = (dur * SR as f32) as usize;
    if out.len() < s0 + n {
        out.resize(s0 + n, 0.0);
    }
    for i in 0..n {
        let t = i as f32 / SR as f32;
        let env = (1.0 - (-t * 600.0).exp()) * (-t * decay).exp();
        let mut v = 0.0;
        for (m, a) in harm {
            v += (TAU * freq * m * t).sin() * a;
        }
        out[s0 + i] += v * env * amp;
    }
}

/// 合成一个音效，返回峰值归一到 1.0 的单声道样本
fn synth(name: &str) -> Vec<f32> {
    let mut o: Vec<f32> = vec![];
    match name {
        // 叮咚：高音 → 低音，两声清亮的钟
        "chime" => {
            add_tone(&mut o, 0.0, 1318.5, 0.9, 1.0, 5.0, &[(1.0, 1.0), (2.0, 0.25), (3.0, 0.08)]);
            add_tone(&mut o, 0.22, 987.8, 1.2, 1.0, 4.0, &[(1.0, 1.0), (2.0, 0.25), (3.0, 0.08)]);
        }
        // 铃声：一声较长的金属铃
        "bell" => {
            add_tone(&mut o, 0.0, 880.0, 1.8, 1.0, 2.6, &[(1.0, 1.0), (2.76, 0.5), (5.4, 0.25), (8.9, 0.1)]);
        }
        // 水滴：音高快速上扬的一滴
        "drop" => {
            let n = (0.45 * SR as f32) as usize;
            let mut ph = 0.0f32;
            o.resize(n, 0.0);
            for (i, s) in o.iter_mut().enumerate() {
                let t = i as f32 / SR as f32;
                let f = 380.0 + 1300.0 * (1.0 - (-t * 28.0).exp());
                ph += TAU * f / SR as f32;
                *s = ph.sin() * (-t * 11.0).exp() * (1.0 - (-t * 800.0).exp());
            }
        }
        // 轻快：三个上行的短音
        "pop" => {
            for (k, f) in [659.3f32, 784.0, 1046.5].iter().enumerate() {
                add_tone(&mut o, k as f32 * 0.11, *f, 0.35, 1.0, 12.0, &[(1.0, 1.0), (2.0, 0.15)]);
            }
        }
        // 柔和：低一些的两个音同时响，比较温和
        _ => {
            add_tone(&mut o, 0.0, 523.3, 1.4, 1.0, 3.2, &[(1.0, 1.0), (2.0, 0.12)]);
            add_tone(&mut o, 0.0, 784.0, 1.4, 0.7, 3.6, &[(1.0, 1.0), (2.0, 0.1)]);
        }
    }
    let peak = o.iter().fold(0.0f32, |m, v| m.max(v.abs())).max(1e-6);
    o.iter_mut().for_each(|v| *v /= peak);
    o
}

/// 生成 16 位单声道 WAV。volume 为 0~100。
pub fn wav(name: &str, volume: u32) -> Vec<u8> {
    let gain = (volume.min(100) as f32 / 100.0).powf(1.6) * 0.92;
    let samples = synth(name);
    let data_len = (samples.len() * 2) as u32;
    let mut w = Vec::with_capacity(44 + data_len as usize);
    w.extend_from_slice(b"RIFF");
    w.extend_from_slice(&(36 + data_len).to_le_bytes());
    w.extend_from_slice(b"WAVEfmt ");
    w.extend_from_slice(&16u32.to_le_bytes());
    w.extend_from_slice(&1u16.to_le_bytes()); // PCM
    w.extend_from_slice(&1u16.to_le_bytes()); // 单声道
    w.extend_from_slice(&SR.to_le_bytes());
    w.extend_from_slice(&(SR * 2).to_le_bytes());
    w.extend_from_slice(&2u16.to_le_bytes());
    w.extend_from_slice(&16u16.to_le_bytes());
    w.extend_from_slice(b"data");
    w.extend_from_slice(&data_len.to_le_bytes());
    for s in samples {
        w.extend_from_slice(&((s * gain * 32767.0) as i16).to_le_bytes());
    }
    w
}

#[cfg(windows)]
pub fn play(name: &str, volume: u32) {
    use std::sync::Mutex;
    // 异步播放期间缓冲区必须一直有效，所以放在静态变量里；新的一次播放前先停掉上一次
    static BUF: Mutex<Vec<u8>> = Mutex::new(Vec::new());
    #[link(name = "winmm")]
    extern "system" {
        fn PlaySoundW(psz: *const u16, hmod: isize, flags: u32) -> i32;
    }
    const SND_ASYNC: u32 = 0x1;
    const SND_NODEFAULT: u32 = 0x2;
    const SND_MEMORY: u32 = 0x4;
    const SND_PURGE: u32 = 0x40;
    if volume == 0 {
        return;
    }
    let data = wav(name, volume);
    let mut g = BUF.lock().unwrap();
    unsafe { PlaySoundW(std::ptr::null(), 0, SND_PURGE) };
    *g = data;
    unsafe { PlaySoundW(g.as_ptr() as *const u16, 0, SND_MEMORY | SND_ASYNC | SND_NODEFAULT) };
}

#[cfg(not(windows))]
pub fn play(name: &str, volume: u32) {
    if volume == 0 {
        return;
    }
    let path = std::env::temp_dir().join("gudu-reminder-sound.wav");
    if std::fs::write(&path, wav(name, volume)).is_ok() {
        #[cfg(target_os = "macos")]
        let _ = std::process::Command::new("afplay").arg(&path).spawn();
        #[cfg(all(unix, not(target_os = "macos")))]
        let _ = std::process::Command::new("paplay").arg(&path).spawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wav_is_valid_and_volume_scales() {
        for n in NAMES {
            let loud = wav(n, 100);
            let quiet = wav(n, 30);
            assert_eq!(&loud[0..4], b"RIFF");
            assert_eq!(loud.len(), quiet.len());
            assert!(loud.len() > 44 + 2000, "{n} 太短");
            let peak = |w: &[u8]| w[44..].chunks(2).map(|c| i16::from_le_bytes([c[0], c[1]]).unsigned_abs()).max().unwrap();
            assert!(peak(&loud) > peak(&quiet) * 3, "{n}: 音量没有按比例变小");
            assert!(peak(&loud) <= 32767);
        }
        // 音量 0 时是静音
        let silent = wav("chime", 0);
        assert!(silent[44..].iter().all(|b| *b == 0));
    }
}
