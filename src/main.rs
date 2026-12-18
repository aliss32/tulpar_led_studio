#![windows_subsystem = "windows"]
//! Tulpar LED Studio - Tulpar T5 V23.4 tek bolgeli klavye icin LED kontrol programi.
//! InsydeDCHU.dll -> SetDCHU_Data(103, ...) yolunu kullanir (tulpar_led.ps1 ile ayni yontem).

use eframe::egui;
use egui::{Align2, Color32, FontId, Pos2, Rect, Sense, Stroke};
use std::collections::VecDeque;
use std::f64::consts::PI;
use std::ffi::c_void;
use std::os::windows::process::CommandExt;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

// ============================================================================
//  Win32 FFI (harici crate yok, surum uyumsuzlugu riski dusuk)
// ============================================================================

#[repr(C)]
struct MemoryStatusEx {
    length: u32,
    load: u32,
    total_phys: u64,
    avail_phys: u64,
    total_page: u64,
    avail_page: u64,
    total_virt: u64,
    avail_virt: u64,
    avail_ext: u64,
}
#[repr(C)]
struct PowerStatus {
    ac: u8,
    flag: u8,
    percent: u8,
    sysflag: u8,
    life: u32,
    full: u32,
}
#[repr(C)]
struct SystemTime {
    year: u16,
    month: u16,
    dow: u16,
    day: u16,
    hour: u16,
    min: u16,
    sec: u16,
    ms: u16,
}
#[repr(C)]
struct LastInputInfo {
    size: u32,
    time: u32,
}
#[repr(C)]
struct BitmapInfoHeader {
    size: u32,
    width: i32,
    height: i32,
    planes: u16,
    bitcount: u16,
    compression: u32,
    size_image: u32,
    xppm: i32,
    yppm: i32,
    clr_used: u32,
    clr_important: u32,
}
#[repr(C)]
struct BitmapInfo {
    header: BitmapInfoHeader,
    colors: [u32; 1],
}

#[repr(C)]
struct ProcessPowerThrottlingState {
    version: u32,
    control_mask: u32,
    state_mask: u32,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct RawInputDevice {
    usage_page: u16,
    usage: u16,
    flags: u32,
    hwnd_target: *mut c_void,
}
#[repr(C)]
struct RawInputHeader {
    dw_type: u32,
    dw_size: u32,
    h_device: *mut c_void,
    w_param: usize,
}
#[repr(C)]
struct RawKeyboard {
    make_code: u16,
    flags: u16,
    reserved: u16,
    vkey: u16,
    message: u32,
    extra_information: u32,
}
#[repr(C)]
struct RawInputKb {
    header: RawInputHeader,
    keyboard: RawKeyboard,
    _pad: [u8; 24],
}

#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryW(name: *const u16) -> *mut c_void;
    fn GetProcAddress(h: *mut c_void, name: *const u8) -> *mut c_void;
    fn GetLastError() -> u32;
    fn GetSystemTimes(idle: *mut u64, kernel: *mut u64, user: *mut u64) -> i32;
    fn GlobalMemoryStatusEx(buf: *mut MemoryStatusEx) -> i32;
    fn GetSystemPowerStatus(buf: *mut PowerStatus) -> i32;
    fn GetTickCount() -> u32;
    fn GetLocalTime(st: *mut SystemTime);
    fn CreateEventW(sec: *mut c_void, manual_reset: i32, initial_state: i32, name: *const u16) -> *mut c_void;
    fn OpenEventW(access: u32, inherit: i32, name: *const u16) -> *mut c_void;
    fn CloseHandle(h: *mut c_void) -> i32;
    fn GetCurrentProcess() -> *mut c_void;
    fn SetPriorityClass(proc: *mut c_void, class: u32) -> i32;
    fn SetProcessAffinityMask(proc: *mut c_void, mask: usize) -> i32;
    #[cfg(test)]
    fn GetProcessAffinityMask(proc: *mut c_void, proc_mask: *mut usize, sys_mask: *mut usize) -> i32;
    fn SetProcessDefaultCpuSets(proc: *mut c_void, ids: *const u32, count: u32) -> i32;
    fn GetSystemCpuSetInformation(
        info: *mut c_void,
        buf_len: u32,
        ret_len: *mut u32,
        proc: *mut c_void,
        flags: u32,
    ) -> i32;
    fn SetProcessInformation(
        proc: *mut c_void,
        info_class: u32,
        info: *const c_void,
        info_size: u32,
    ) -> i32;
}
#[link(name = "user32")]
extern "system" {
    fn GetKeyState(vk: i32) -> i16;
    fn GetLastInputInfo(p: *mut LastInputInfo) -> i32;
    fn GetSystemMetrics(i: i32) -> i32;
    fn GetDC(hwnd: *mut c_void) -> *mut c_void;
    fn ReleaseDC(hwnd: *mut c_void, dc: *mut c_void) -> i32;
    fn RegisterRawInputDevices(devs: *const RawInputDevice, num: u32, size: u32) -> i32;
    fn GetRegisteredRawInputDevices(devs: *mut RawInputDevice, num: *mut u32, size: u32) -> u32;
    fn GetRawInputData(
        hraw: *mut c_void,
        cmd: u32,
        data: *mut c_void,
        size: *mut u32,
        header_size: u32,
    ) -> u32;
}
#[link(name = "gdi32")]
extern "system" {
    fn CreateCompatibleDC(dc: *mut c_void) -> *mut c_void;
    fn CreateCompatibleBitmap(dc: *mut c_void, w: i32, h: i32) -> *mut c_void;
    fn SelectObject(dc: *mut c_void, obj: *mut c_void) -> *mut c_void;
    fn BitBlt(
        dst: *mut c_void,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        src: *mut c_void,
        sx: i32,
        sy: i32,
        rop: u32,
    ) -> i32;
    fn GetDIBits(
        dc: *mut c_void,
        bmp: *mut c_void,
        start: u32,
        lines: u32,
        bits: *mut c_void,
        info: *mut BitmapInfo,
        usage: u32,
    ) -> i32;
    fn DeleteObject(o: *mut c_void) -> i32;
    fn DeleteDC(dc: *mut c_void) -> i32;
}
#[link(name = "shell32")]
extern "system" {
    fn IsUserAnAdmin() -> i32;
    fn ShellExecuteW(
        hwnd: *mut c_void,
        op: *const u16,
        file: *const u16,
        params: *const u16,
        dir: *const u16,
        show: i32,
    ) -> isize;
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

// ============================================================================
//  Verimlilik Cekirdegi (E-Core) Sabitleme & Windows 11 EcoQoS (Dusuk GHz)
// ============================================================================

#[derive(Clone, Debug)]
struct EfficiencyInfo {
    e_core_count: usize,
    #[allow(dead_code)]
    e_core_mask: usize,
    eco_qos_ok: bool,
}

impl EfficiencyInfo {
    fn label(&self) -> String {
        if self.e_core_count > 0 && self.eco_qos_ok {
            format!("Eco · {} E-Core", self.e_core_count)
        } else if self.e_core_count > 0 {
            format!("{} E-Core", self.e_core_count)
        } else if self.eco_qos_ok {
            "EcoQoS".to_string()
        } else {
            "Düşük öncelik".to_string()
        }
    }
}

/// GetSystemCpuSetInformation tamponundan en dusuk EfficiencyClass'a sahip E-Core'lari ayiklar.
/// Hibrit olmayan islemcilerde (tum cekirdekler ayni sinif) bos doner.
fn extract_e_cores(buf: &[u8]) -> (Vec<u32>, usize) {
    let mut entries: Vec<(u32, u16, u8, u8)> = Vec::new();
    let mut off = 0usize;
    while off + 20 <= buf.len() {
        let size = u32::from_le_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]]) as usize;
        if size < 20 || off + size > buf.len() {
            break;
        }
        let rec_type = u32::from_le_bytes([buf[off + 4], buf[off + 5], buf[off + 6], buf[off + 7]]);
        if rec_type == 0 {
            let id = u32::from_le_bytes([buf[off + 8], buf[off + 9], buf[off + 10], buf[off + 11]]);
            let group = u16::from_le_bytes([buf[off + 12], buf[off + 13]]);
            let lp = buf[off + 14];
            let eff_class = buf[off + 18];
            entries.push((id, group, lp, eff_class));
        }
        off += size;
    }
    if entries.is_empty() {
        return (Vec::new(), 0);
    }
    let min_eff = entries.iter().map(|e| e.3).min().unwrap_or(0);
    let max_eff = entries.iter().map(|e| e.3).max().unwrap_or(0);
    if max_eff <= min_eff {
        return (Vec::new(), 0);
    }
    let mut ids = Vec::new();
    let mut mask = 0usize;
    for &(id, group, lp, eff) in &entries {
        if eff == min_eff {
            ids.push(id);
            if group == 0 && (lp as usize) < (usize::BITS as usize) {
                mask |= 1usize << (lp as usize);
            }
        }
    }
    (ids, mask)
}

/// Sureci yalnizca verimlilik (E) cekirdeklerine sabitler ve Windows 11 EcoQoS (dusuk GHz,
/// Turbo Boost engeli, 1 ms zamanlayici istisnasi) + BELOW_NORMAL oncelik uygular.
fn apply_efficiency_mode() -> EfficiencyInfo {
    const PROCESS_POWER_THROTTLING: u32 = 4;
    const EXECUTION_SPEED: u32 = 0x1;
    const IGNORE_TIMER_RESOLUTION: u32 = 0x4;
    const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x0000_4000;

    unsafe {
        let proc = GetCurrentProcess();

        // 1) Dinamik E-Core tespiti ve kesin cekirdek sabitleme
        let mut ret_len = 0u32;
        GetSystemCpuSetInformation(null_mut(), 0, &mut ret_len, proc, 0);
        let mut e_core_count = 0usize;
        let mut e_core_mask = 0usize;
        if ret_len >= 20 && ret_len < 1024 * 1024 {
            let mut buf = vec![0u8; ret_len as usize];
            if GetSystemCpuSetInformation(buf.as_mut_ptr() as *mut c_void, ret_len, &mut ret_len, proc, 0) != 0 {
                let (ids, mask) = extract_e_cores(&buf[..ret_len as usize]);
                if !ids.is_empty() {
                    let _ = SetProcessDefaultCpuSets(proc, ids.as_ptr(), ids.len() as u32);
                    if mask != 0 && SetProcessAffinityMask(proc, mask) != 0 {
                        e_core_count = ids.len();
                        e_core_mask = mask;
                    }
                }
            }
        }

        // 2) Windows 11 EcoQoS (Verimlilik Modu — dusuk frekans/voltaj, Turbo Boost acmaz)
        let state = ProcessPowerThrottlingState {
            version: 1,
            control_mask: EXECUTION_SPEED | IGNORE_TIMER_RESOLUTION,
            state_mask: EXECUTION_SPEED | IGNORE_TIMER_RESOLUTION,
        };
        let mut eco_ok = SetProcessInformation(
            proc,
            PROCESS_POWER_THROTTLING,
            &state as *const _ as *const c_void,
            std::mem::size_of::<ProcessPowerThrottlingState>() as u32,
        ) != 0;
        if !eco_ok {
            // Eski Windows 10 derlemeleri IGNORE_TIMER_RESOLUTION bilmeyebilir; sadece EXECUTION_SPEED dene
            let fallback = ProcessPowerThrottlingState {
                version: 1,
                control_mask: EXECUTION_SPEED,
                state_mask: EXECUTION_SPEED,
            };
            eco_ok = SetProcessInformation(
                proc,
                PROCESS_POWER_THROTTLING,
                &fallback as *const _ as *const c_void,
                std::mem::size_of::<ProcessPowerThrottlingState>() as u32,
            ) != 0;
        }

        // 3) Dusuk oncelik sinifi (oyun ve on plan uygulamalara aninda yol verir)
        let _ = SetPriorityClass(proc, BELOW_NORMAL_PRIORITY_CLASS);

        EfficiencyInfo {
            e_core_count,
            e_core_mask,
            eco_qos_ok: eco_ok,
        }
    }
}

// ============================================================================
//  Renk yardimcilari (tum degerler f64, RGB 0..255)
// ============================================================================

fn clamp01(x: f64) -> f64 {
    x.max(0.0).min(1.0)
}

fn hsv(h: f64, s: f64, v: f64) -> [f64; 3] {
    let h = h - h.floor();
    let hh = h * 6.0;
    let i = hh.floor() as i32;
    let f = hh - i as f64;
    let p = v * (1.0 - s);
    let q = v * (1.0 - f * s);
    let t = v * (1.0 - (1.0 - f) * s);
    let (r, g, b) = match i % 6 {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    [r * 255.0, g * 255.0, b * 255.0]
}

fn rgb_to_hsv(c: [f64; 3]) -> (f64, f64, f64) {
    let r = c[0] / 255.0;
    let g = c[1] / 255.0;
    let b = c[2] / 255.0;
    let mx = r.max(g).max(b);
    let mn = r.min(g).min(b);
    let d = mx - mn;
    let h = if d == 0.0 {
        0.0
    } else if mx == r {
        (((g - b) / d) % 6.0) / 6.0
    } else if mx == g {
        (((b - r) / d) + 2.0) / 6.0
    } else {
        (((r - g) / d) + 4.0) / 6.0
    };
    let h = if h < 0.0 { h + 1.0 } else { h };
    let s = if mx == 0.0 { 0.0 } else { d / mx };
    (h, s, mx)
}

fn lerp3(a: [f64; 3], b: [f64; 3], t: f64) -> [f64; 3] {
    let t = clamp01(t);
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

fn smoothstep(e0: f64, e1: f64, x: f64) -> f64 {
    let t = clamp01((x - e0) / (e1 - e0));
    t * t * (3.0 - 2.0 * t)
}

fn to_c32(c: [f64; 3]) -> Color32 {
    Color32::from_rgb(
        c[0].max(0.0).min(255.0) as u8,
        c[1].max(0.0).min(255.0) as u8,
        c[2].max(0.0).min(255.0) as u8,
    )
}

fn hash01(k: i64) -> f64 {
    let mut x = (k as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    x ^= x >> 29;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 32;
    (x % 1000) as f64 / 1000.0
}

fn pulse(t: f64, hz: f64) -> f64 {
    0.5 + 0.5 * (2.0 * PI * t * hz).sin()
}

fn f2u(x: f64) -> u32 {
    (x as f32).to_bits()
}
fn u2f(u: u32) -> f64 {
    f32::from_bits(u) as f64
}

// ============================================================================
//  Modlar ve ayarlar
// ============================================================================

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mode {
    Static,
    Rainbow,
    Breathe,
    KeyFlash,
    TypingHeat,
    Glow,
    IdleActive,
    System,
    Battery,
    Ping,
    Music,
    Screen,
    Fire,
    Storm,
    Heart,
    Aurora,
    DayTone,
    Pomodoro,
    Caps,
    Combine,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SysSrc {
    Cpu,
    Ram,
    Gpu,
}

impl Mode {
    const ALL: [Mode; 20] = [
        Mode::Combine,
        Mode::Rainbow,
        Mode::Breathe,
        Mode::Static,
        Mode::KeyFlash,
        Mode::TypingHeat,
        Mode::Glow,
        Mode::IdleActive,
        Mode::Screen,
        Mode::Music,
        Mode::System,
        Mode::Battery,
        Mode::Ping,
        Mode::Fire,
        Mode::Storm,
        Mode::Heart,
        Mode::Aurora,
        Mode::DayTone,
        Mode::Pomodoro,
        Mode::Caps,
    ];

    /// Combine modunda arka plan katmani olarak secilebilen modlar.
    const BASES: [Mode; 14] = [
        Mode::Screen,
        Mode::Rainbow,
        Mode::Static,
        Mode::Breathe,
        Mode::Music,
        Mode::System,
        Mode::Battery,
        Mode::Ping,
        Mode::Fire,
        Mode::Storm,
        Mode::Heart,
        Mode::Aurora,
        Mode::DayTone,
        Mode::Pomodoro,
    ];

    fn name(self) -> &'static str {
        match self {
            Mode::Static => "Sabit renk",
            Mode::Rainbow => "Rainbow",
            Mode::Breathe => "Nefes alma",
            Mode::KeyFlash => "Tuş dalgası",
            Mode::TypingHeat => "Yazma ısı haritası",
            Mode::Glow => "Birikimli parıltı",
            Mode::IdleActive => "Boşta / Aktif",
            Mode::System => "Sistem yükü",
            Mode::Battery => "Pil durumu",
            Mode::Ping => "Ağ / Ping",
            Mode::Music => "Müzik",
            Mode::Screen => "Ekran alt şeridi",
            Mode::Fire => "Şömine",
            Mode::Storm => "Fırtına",
            Mode::Heart => "Kalp atışı",
            Mode::Aurora => "Aurora",
            Mode::DayTone => "Gün saati tonu",
            Mode::Pomodoro => "Pomodoro",
            Mode::Caps => "Caps Lock göstergesi",
            Mode::Combine => "Combine (karışık)",
        }
    }

    fn desc(self) -> &'static str {
        match self {
            Mode::Static => "Tek renk, istediğin ton",
            Mode::Rainbow => "Yumuşak sürekli renk geçişi",
            Mode::Breathe => "Yavaşça parlayıp sönen ışık",
            Mode::KeyFlash => "Boşta loş, tuşa basınca patlar",
            Mode::TypingHeat => "Hızlı yazdıkça maviden kırmızıya",
            Mode::Glow => "Yazdıkça birikir, durunca söner",
            Mode::IdleActive => "Boşta nefes, uzun boşta söner",
            Mode::System => "CPU / RAM / GPU sıcaklığı",
            Mode::Battery => "Şarj ve pil seviyesi",
            Mode::Ping => "İnternet kesilince kırmızı",
            Mode::Music => "Sistem sesine göre canlanır",
            Mode::Screen => "Ekranın altındaki renk (video)",
            Mode::Fire => "Titreyen sıcak ateş ışığı",
            Mode::Storm => "Koyu mavi, arada şimşek",
            Mode::Heart => "Çift vuruşlu nabız",
            Mode::Aurora => "Yeşil-mor yavaş akış",
            Mode::DayTone => "Saate göre sıcak/soğuk beyaz",
            Mode::Pomodoro => "Çalışma ve mola zamanlayıcı",
            Mode::Caps => "Caps açıkken kırmızı",
            Mode::Combine => "Arka plan + tuş + caps birlikte",
        }
    }

    fn accent(self) -> Color32 {
        match self {
            Mode::Static => Color32::from_rgb(200, 200, 210),
            Mode::Rainbow => Color32::from_rgb(255, 90, 160),
            Mode::Breathe => Color32::from_rgb(120, 190, 255),
            Mode::KeyFlash => Color32::from_rgb(255, 210, 80),
            Mode::TypingHeat => Color32::from_rgb(255, 120, 60),
            Mode::Glow => Color32::from_rgb(255, 235, 140),
            Mode::IdleActive => Color32::from_rgb(140, 160, 255),
            Mode::System => Color32::from_rgb(90, 220, 150),
            Mode::Battery => Color32::from_rgb(120, 230, 90),
            Mode::Ping => Color32::from_rgb(70, 210, 230),
            Mode::Music => Color32::from_rgb(190, 110, 255),
            Mode::Screen => Color32::from_rgb(255, 150, 200),
            Mode::Fire => Color32::from_rgb(255, 130, 40),
            Mode::Storm => Color32::from_rgb(110, 140, 255),
            Mode::Heart => Color32::from_rgb(255, 70, 90),
            Mode::Aurora => Color32::from_rgb(80, 240, 190),
            Mode::DayTone => Color32::from_rgb(255, 200, 130),
            Mode::Pomodoro => Color32::from_rgb(255, 110, 90),
            Mode::Caps => Color32::from_rgb(255, 80, 80),
            Mode::Combine => Color32::from_rgb(160, 255, 200),
        }
    }

    fn uses_hue(self) -> bool {
        matches!(
            self,
            Mode::Static
                | Mode::Breathe
                | Mode::Glow
                | Mode::IdleActive
                | Mode::Heart
                | Mode::Caps
                | Mode::Music
        )
    }

    fn uses_speed(self) -> bool {
        matches!(
            self,
            Mode::Rainbow
                | Mode::Breathe
                | Mode::KeyFlash
                | Mode::Music
                | Mode::Fire
                | Mode::Storm
                | Mode::Heart
                | Mode::Aurora
        )
    }
}

#[derive(Clone)]
struct Settings {
    mode: Mode,
    on: bool,
    brightness: f64,
    speed: f64,
    base_hue: f64,
    white: bool,
    sys_src: SysSrc,
    idle_breathe_after: f64,
    idle_off_after: f64,
    music_gain: f64,
    screen_strip: f64,
    screen_vivid: f64,
    pomo_work: f64,
    pomo_break: f64,
    pomo_start_nonce: u32,
    pomo_reset_nonce: u32,
    ping_host: String,
    dll_path: String,
    // tus katmani (KeyFlash ve Combine ortak)
    key_idle: f64,
    key_mono: bool,
    key_white: bool,
    key_hue: f64,
    key_hold: f64,
    // combine
    cmb_base: Mode,
    cmb_keys: bool,
    cmb_caps: bool,
    caps_hue: f64,
    caps_strength: f64,
    cmb_bg: bool,
    // ekran seridi: renge gore parlaklik & cizgi gostergesi
    screen_adapt: bool,
    screen_min: f64,
    screen_gamma: f64,
    screen_show_line: bool,
    // global max FPS siniri (ms araligina cevrilerek kaynak kullanimi sinirlanir)
    max_fps: u32,
}

/// Global Max FPS degerini milisaniye gonderim araligina cevirir (orn. 30 FPS -> 33.3 ms, 24 FPS -> 41.7 ms).
fn frame_interval_ms(fps: u32) -> f64 {
    1000.0 / (fps.clamp(1, 60) as f64)
}

fn default_dll() -> String {
    let up = std::env::var("USERPROFILE").unwrap_or_else(|_| "C:\\Users\\aliha".to_string());
    let cands = [
        format!("{}\\Desktop\\tstudio\\InsydeDCHU.dll", up),
        format!("{}\\Desktop\\tstudio\\FnKey\\CC40\\InsydeDCHU.dll", up),
        format!("{}\\Desktop\\InsydeDCHU.dll", up),
    ];
    for c in &cands {
        if std::path::Path::new(c).exists() {
            return c.clone();
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let p = dir.join("InsydeDCHU.dll");
            if p.exists() {
                return p.to_string_lossy().to_string();
            }
        }
    }
    format!("{}\\Desktop\\InsydeDCHU.dll", up)
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            mode: Mode::Combine,
            on: true,
            brightness: 1.0,
            speed: 0.7,
            base_hue: 0.0,
            white: true,
            sys_src: SysSrc::Cpu,
            idle_breathe_after: 8.0,
            idle_off_after: 120.0,
            music_gain: 12.0,
            screen_strip: 6.0,
            screen_vivid: 1.0,
            pomo_work: 25.0,
            pomo_break: 5.0,
            pomo_start_nonce: 0,
            pomo_reset_nonce: 0,
            ping_host: "1.1.1.1".to_string(),
            dll_path: default_dll(),
            key_idle: 15.0,
            key_mono: true,
            key_white: true,
            key_hue: 0.0,
            key_hold: 2.0,
            cmb_base: Mode::Screen,
            cmb_keys: true,
            cmb_caps: true,
            caps_hue: 0.0,
            caps_strength: 100.0,
            cmb_bg: true,
            screen_adapt: true,
            screen_min: 1.0,
            screen_gamma: 1.0,
            screen_show_line: false,
            max_fps: 30,
        }
    }
}

// ============================================================================
//  Ayarlari kaydetme / yukleme  (%APPDATA%\TulparLedStudio\ayarlar.txt)
// ============================================================================

fn settings_path() -> Option<std::path::PathBuf> {
    let appdata = std::env::var("APPDATA").ok()?;
    Some(
        std::path::PathBuf::from(appdata)
            .join("TulparLedStudio")
            .join("ayarlar.txt"),
    )
}

fn write_settings_text(text: &str) {
    if let Some(p) = settings_path() {
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(p, text);
    }
}

impl Settings {
    fn to_text(&self) -> String {
        let src = match self.sys_src {
            SysSrc::Cpu => 0,
            SysSrc::Ram => 1,
            SysSrc::Gpu => 2,
        };
        let mut t = String::new();
        t.push_str(&format!("mode={:?}\n", self.mode));
        t.push_str(&format!("on={}\n", if self.on { 1 } else { 0 }));
        t.push_str(&format!("brightness={}\n", self.brightness));
        t.push_str(&format!("speed={}\n", self.speed));
        t.push_str(&format!("base_hue={}\n", self.base_hue));
        t.push_str(&format!("white={}\n", if self.white { 1 } else { 0 }));
        t.push_str(&format!("sys_src={}\n", src));
        t.push_str(&format!("idle_breathe_after={}\n", self.idle_breathe_after));
        t.push_str(&format!("idle_off_after={}\n", self.idle_off_after));
        t.push_str(&format!("music_gain={}\n", self.music_gain));
        t.push_str(&format!("screen_strip={}\n", self.screen_strip));
        t.push_str(&format!("screen_vivid={}\n", self.screen_vivid));
        t.push_str(&format!("pomo_work={}\n", self.pomo_work));
        t.push_str(&format!("pomo_break={}\n", self.pomo_break));
        t.push_str(&format!("ping_host={}\n", self.ping_host));
        t.push_str(&format!("dll_path={}\n", self.dll_path));
        t.push_str(&format!("key_idle={}\n", self.key_idle));
        t.push_str(&format!("key_mono={}\n", if self.key_mono { 1 } else { 0 }));
        t.push_str(&format!("key_white={}\n", if self.key_white { 1 } else { 0 }));
        t.push_str(&format!("key_hue={}\n", self.key_hue));
        t.push_str(&format!("key_hold={}\n", self.key_hold));
        t.push_str(&format!("cmb_base={:?}\n", self.cmb_base));
        t.push_str(&format!("cmb_keys={}\n", if self.cmb_keys { 1 } else { 0 }));
        t.push_str(&format!("cmb_caps={}\n", if self.cmb_caps { 1 } else { 0 }));
        t.push_str(&format!("caps_hue={}\n", self.caps_hue));
        t.push_str(&format!("caps_strength={}\n", self.caps_strength));
        t.push_str(&format!("cmb_bg={}\n", if self.cmb_bg { 1 } else { 0 }));
        t.push_str(&format!("screen_adapt={}\n", if self.screen_adapt { 1 } else { 0 }));
        t.push_str(&format!("screen_min={}\n", self.screen_min));
        t.push_str(&format!("screen_gamma={}\n", self.screen_gamma));
        t.push_str(&format!("screen_show_line={}\n", if self.screen_show_line { 1 } else { 0 }));
        t.push_str(&format!("max_fps={}\n", self.max_fps));
        t
    }

    fn save(&self) {
        write_settings_text(&self.to_text());
    }

    fn load() -> Settings {
        Settings::load_from_path(settings_path().as_deref())
    }

    fn load_from_path(path: Option<&std::path::Path>) -> Settings {
        match path.and_then(|p| std::fs::read_to_string(p).ok()) {
            Some(t) => Settings::from_text(&t),
            None => Settings::default(),
        }
    }

    fn from_text(text: &str) -> Settings {
        let mut st = Settings::default();
        for line in text.lines() {
            let mut it = line.splitn(2, '=');
            let k = it.next().unwrap_or("").trim();
            let v = it.next().unwrap_or("").trim();
            let num = v.parse::<f64>().ok();
            match k {
                "mode" => {
                    if let Some(m) = Mode::ALL.iter().find(|m| format!("{:?}", m) == v) {
                        st.mode = *m;
                    }
                }
                "on" => st.on = v == "1",
                "brightness" => {
                    if let Some(x) = num {
                        st.brightness = x.max(0.05).min(1.0);
                    }
                }
                "speed" => {
                    if let Some(x) = num {
                        st.speed = x.max(0.25).min(4.0);
                    }
                }
                "base_hue" => {
                    if let Some(x) = num {
                        st.base_hue = x.max(0.0).min(1.0);
                    }
                }
                "white" => st.white = v == "1",
                "sys_src" => {
                    st.sys_src = match v {
                        "1" => SysSrc::Ram,
                        "2" => SysSrc::Gpu,
                        _ => SysSrc::Cpu,
                    }
                }
                "idle_breathe_after" => {
                    if let Some(x) = num {
                        st.idle_breathe_after = x.max(2.0).min(120.0);
                    }
                }
                "idle_off_after" => {
                    if let Some(x) = num {
                        st.idle_off_after = x.max(10.0).min(1800.0);
                    }
                }
                "music_gain" => {
                    if let Some(x) = num {
                        st.music_gain = x.max(1.0).min(12.0);
                    }
                }
                "screen_strip" => {
                    if let Some(x) = num {
                        st.screen_strip = x.max(1.0).min(99.0);
                    }
                }
                "screen_vivid" => {
                    if let Some(x) = num {
                        st.screen_vivid = x.max(1.0).min(3.0);
                    }
                }
                "pomo_work" => {
                    if let Some(x) = num {
                        st.pomo_work = x.max(1.0).min(90.0);
                    }
                }
                "pomo_break" => {
                    if let Some(x) = num {
                        st.pomo_break = x.max(1.0).min(30.0);
                    }
                }
                "ping_host" => {
                    if !v.is_empty() {
                        st.ping_host = v.to_string();
                    }
                }
                "cmb_bg" => st.cmb_bg = v == "1",
                "screen_adapt" => st.screen_adapt = v == "1",
                "screen_min" => {
                    if let Some(x) = num {
                        st.screen_min = x.max(0.0).min(100.0);
                    }
                }
                "screen_gamma" => {
                    if let Some(x) = num {
                        st.screen_gamma = x.max(1.0).min(3.5);
                    }
                }
                "screen_show_line" => st.screen_show_line = v == "1",
                "max_fps" => {
                    if let Some(x) = num {
                        st.max_fps = (x.round() as i64).clamp(1, 60) as u32;
                    }
                }
                "key_idle" => {
                    if let Some(x) = num {
                        st.key_idle = x.max(0.0).min(50.0);
                    }
                }
                "key_mono" => st.key_mono = v == "1",
                "key_white" => st.key_white = v == "1",
                "key_hue" => {
                    if let Some(x) = num {
                        st.key_hue = x.max(0.0).min(1.0);
                    }
                }
                "key_hold" => {
                    if let Some(x) = num {
                        st.key_hold = x.max(0.3).min(6.0);
                    }
                }
                "cmb_base" => {
                    if let Some(m) = Mode::BASES.iter().find(|m| format!("{:?}", m) == v) {
                        st.cmb_base = *m;
                    }
                }
                "cmb_keys" => st.cmb_keys = v == "1",
                "cmb_caps" => st.cmb_caps = v == "1",
                "caps_hue" => {
                    if let Some(x) = num {
                        st.caps_hue = x.max(0.0).min(1.0);
                    }
                }
                "caps_strength" => {
                    if let Some(x) = num {
                        st.caps_strength = x.max(10.0).min(100.0);
                    }
                }
                "dll_path" => {
                    if std::path::Path::new(v).exists() {
                        st.dll_path = v.to_string();
                    }
                }
                _ => {}
            }
        }
        st
    }
}

// ============================================================================
//  Girdi anlik goruntusu ve saf render fonksiyonu
// ============================================================================

#[derive(Clone, Copy)]
struct Inputs {
    flash: f64,
    flash_vis: f64,
    act: f64,
    flash_hue: f64,
    typing: f64,
    glow: f64,
    idle_secs: f64,
    caps: bool,
    cpu: f64,
    ram: f64,
    gpu_temp: f64,
    battery: f64,
    charging: bool,
    battery_known: bool,
    ping_ms: f64,
    audio: f64,
    bass: f64,
    beat: f64,
    screen: [f64; 3],
    hour: f64,
    pomo_phase: u8,
    pomo_frac: f64,
    pomo_left: f64,
}

const DAY_KEYS: [(f64, [f64; 3], f64); 8] = [
    (0.0, [255.0, 110.0, 25.0], 0.20),
    (6.0, [255.0, 120.0, 35.0], 0.25),
    (9.0, [255.0, 205.0, 150.0], 0.80),
    (12.0, [215.0, 232.0, 255.0], 1.00),
    (16.0, [240.0, 236.0, 255.0], 1.00),
    (19.0, [255.0, 170.0, 90.0], 0.70),
    (22.0, [255.0, 120.0, 30.0], 0.35),
    (24.0, [255.0, 110.0, 25.0], 0.20),
];

fn day_tone(hour: f64) -> [f64; 3] {
    let h = hour.max(0.0).min(24.0);
    for k in 0..DAY_KEYS.len() - 1 {
        let a = DAY_KEYS[k];
        let b = DAY_KEYS[k + 1];
        if h >= a.0 && h <= b.0 {
            let t = if b.0 > a.0 { (h - a.0) / (b.0 - a.0) } else { 0.0 };
            let c = lerp3(a.1, b.1, t);
            let v = a.2 + (b.2 - a.2) * t;
            return [c[0] * v, c[1] * v, c[2] * v];
        }
    }
    [255.0, 120.0, 30.0]
}

/// Tus katmani rengi: bosta dusuk parlaklik, tusa basinca yumusak ama patlayarak yukselir.
fn key_color(s: &Settings, i: &Inputs) -> [f64; 3] {
    let idle = clamp01(s.key_idle / 100.0);
    let v = clamp01(idle + (1.0 - idle) * clamp01(i.flash_vis));
    if s.key_mono {
        hsv(s.key_hue, if s.key_white { 0.0 } else { 1.0 }, v)
    } else {
        hsv(i.flash_hue, 1.0, v)
    }
}

/// Parlaklik haric saf renk uretimi (parlaklik motorda uygulanir). t = saniye.
fn render(s: &Settings, i: &Inputs, t: f64) -> [f64; 3] {
    if s.mode != Mode::Combine {
        return render_mode(s, s.mode, i, t);
    }
    // Combine: arka plan + tus katmani + caps katmani ust uste
    let bg_on = s.cmb_bg;
    let base = if bg_on { render_mode(s, s.cmb_base, i, t) } else { [0.0, 0.0, 0.0] };
    let mut out = base;
    if s.cmb_keys {
        // Arka plan yoksa tus katmani surekli aktif (bosta dusuk, basinca patlar)
        let a = if bg_on { clamp01(i.act) } else { 1.0 };
        out = lerp3(base, key_color(s, i), a);
    }
    if s.cmb_caps && i.caps {
        // Parlakligi koru, sadece rengi caps rengine cevir (tus patlamasi kaybolmasin)
        let (_, _, v) = rgb_to_hsv(out);
        let caps_floor = if s.cmb_bg && s.cmb_base == Mode::Screen && s.screen_adapt {
            (s.screen_min / 100.0).max(0.10)
        } else {
            0.35
        };
        let v = v.max(caps_floor * (1.0 - clamp01(i.act)));
        let tint = hsv(s.caps_hue, 1.0, v);
        out = lerp3(out, tint, clamp01(s.caps_strength / 100.0));
    }
    out
}

fn render_mode(s: &Settings, mode: Mode, i: &Inputs, t: f64) -> [f64; 3] {
    let sat = if s.white { 0.0 } else { 1.0 };
    let sp = s.speed;
    match mode {
        Mode::Static => hsv(s.base_hue, sat, 1.0),
        Mode::Rainbow => hsv(t * sp / 10.0, 1.0, 1.0),
        Mode::Breathe => {
            let x = (1.0 - (2.0 * PI * t * sp / 4.0).cos()) / 2.0;
            hsv(s.base_hue, sat, 0.03 + 0.97 * x.powf(1.6))
        }
        Mode::KeyFlash => key_color(s, i),
        Mode::TypingHeat => {
            let ty = clamp01(i.typing);
            hsv(0.62 * (1.0 - ty), 1.0, 0.30 + 0.70 * ty)
        }
        Mode::Glow => hsv(s.base_hue, sat, 0.08 + 0.92 * clamp01(i.glow)),
        Mode::IdleActive => {
            if i.idle_secs < s.idle_breathe_after {
                lerp3(hsv(s.base_hue, sat, 0.5), hsv(i.flash_hue, 1.0, 1.0), i.flash)
            } else if i.idle_secs < s.idle_off_after {
                let x = (1.0 - (2.0 * PI * t / 4.0).cos()) / 2.0;
                hsv(s.base_hue, sat, 0.03 + 0.55 * x.powf(1.6))
            } else {
                [0.0, 0.0, 0.0]
            }
        }
        Mode::System => {
            let v = match s.sys_src {
                SysSrc::Cpu => i.cpu,
                SysSrc::Ram => i.ram,
                SysSrc::Gpu => {
                    if i.gpu_temp < 0.0 {
                        -1.0
                    } else {
                        clamp01((i.gpu_temp - 40.0) / 50.0)
                    }
                }
            };
            if v < 0.0 {
                hsv(0.75, 0.6, 0.25 + 0.2 * pulse(t, 0.4))
            } else {
                let v = clamp01(v);
                hsv(0.62 * (1.0 - v), 1.0, 0.5 + 0.5 * v)
            }
        }
        Mode::Battery => {
            if !i.battery_known {
                hsv(0.0, 0.0, 0.4)
            } else if i.charging {
                let x = (1.0 - (2.0 * PI * t / 3.0).cos()) / 2.0;
                hsv(0.33, 1.0, 0.15 + 0.85 * x)
            } else if i.battery < 0.15 {
                hsv(0.0, 1.0, 0.1 + 0.9 * pulse(t, 1.2))
            } else {
                hsv(0.33 * clamp01((i.battery - 0.15) / 0.85), 1.0, 1.0)
            }
        }
        Mode::Ping => {
            if i.ping_ms < -1.5 {
                hsv(0.0, 0.0, 0.35)
            } else if i.ping_ms < 0.0 {
                hsv(0.0, 1.0, 0.15 + 0.85 * pulse(t, 1.5))
            } else {
                let q = clamp01((i.ping_ms - 30.0) / 220.0);
                hsv(0.33 * (1.0 - q), 1.0, 1.0)
            }
        }
        Mode::Music => {
            let lvl = clamp01(i.audio);
            let v = (0.06 + 0.94 * lvl.powf(0.8)).max(0.1 + 0.9 * i.beat);
            let hue = s.base_hue + t * 0.02 * sp + i.bass * 0.25;
            hsv(hue, 1.0 - 0.35 * i.beat, clamp01(v))
        }
        Mode::Screen => i.screen,
        Mode::Fire => {
            let f = clamp01(
                0.55 + 0.25 * (t * sp * 7.1).sin()
                    + 0.12 * (t * sp * 13.7 + 1.0).sin()
                    + 0.08 * (t * sp * 23.3 + 2.0).sin(),
            );
            hsv(0.02 + 0.06 * f, 1.0, 0.25 + 0.75 * f)
        }
        Mode::Storm => {
            let tau = t * sp / 3.0;
            let k = tau.floor();
            let fr = tau - k;
            let calm = hsv(0.62, 0.9, 0.12 + 0.05 * (t * 0.8).sin());
            if hash01(k as i64) < 0.5 && fr < 0.16 {
                let env = if fr < 0.04 {
                    1.0
                } else if fr < 0.07 {
                    0.15
                } else {
                    0.9 * (1.0 - (fr - 0.07) / 0.09)
                };
                lerp3(calm, hsv(0.6, 0.12, 1.0), env)
            } else {
                calm
            }
        }
        Mode::Heart => {
            let p = (t * sp / 1.1).fract();
            let g = |c: f64, w: f64| (-((p - c) / w).powi(2)).exp();
            let env = g(0.0, 0.06).max(0.65 * g(0.22, 0.06));
            hsv(s.base_hue, sat, 0.06 + 0.94 * env)
        }
        Mode::Aurora => {
            let tt = t * sp;
            let h = 0.45 + 0.16 * (tt * 0.25).sin() + 0.05 * (tt * 0.71 + 1.0).sin();
            let v = (0.55 + 0.30 * (tt * 0.5 + 2.0).sin() + 0.15 * (tt * 1.3).sin())
                .max(0.25)
                .min(1.0);
            hsv(h, 0.85, v)
        }
        Mode::DayTone => day_tone(i.hour),
        Mode::Pomodoro => match i.pomo_phase {
            1 => {
                let f = clamp01(i.pomo_frac);
                hsv(0.33 - 0.27 * smoothstep(0.55, 1.0, f), 1.0, 1.0)
            }
            2 => hsv(0.0, 1.0, 0.3 + 0.7 * pulse(t, 1.5)),
            3 => {
                let x = (1.0 - (2.0 * PI * t / 5.0).cos()) / 2.0;
                hsv(0.58, 0.9, 0.2 + 0.8 * x)
            }
            _ => hsv(0.0, 0.0, 0.12 + 0.10 * pulse(t, 0.25)),
        },
        Mode::Caps => {
            if i.caps {
                hsv(0.0, 1.0, 1.0)
            } else {
                hsv(s.base_hue, sat, 0.35)
            }
        }
        Mode::Combine => [0.0, 0.0, 0.0],
    }
}

/// Onizleme kartlari icin sentetik girdiler.
fn demo_inputs(t: f64, s: &Settings) -> Inputs {
    let cyc = t / 1.4;
    let flash = (-(cyc.fract()) * 5.0).exp();
    let since = cyc.fract() * 1.4;
    let flash_vis = flash * (1.0 - (-since / 0.03).exp());
    let c8 = t % 8.0;
    let act = if c8 < 4.0 { clamp01(c8 / 0.2) } else { clamp01(1.0 - (c8 - 4.0) / 0.7) };
    let osc = |f: f64, ph: f64| 0.5 + 0.5 * (t * f + ph).sin();
    let c = t % 40.0;
    let (ph, fr) = if c < 20.0 {
        (1u8, c / 20.0)
    } else if c < 24.0 {
        (2u8, (c - 20.0) / 4.0)
    } else if c < 34.0 {
        (3u8, (c - 24.0) / 10.0)
    } else {
        (0u8, 0.0)
    };
    let span = (s.idle_off_after + 25.0).max(30.0);
    let audio = ((t * 6.0).sin().abs() * (t * 1.3).sin().abs()).min(1.0);
    Inputs {
        flash,
        flash_vis,
        act,
        flash_hue: (cyc.floor() * 0.06).fract(),
        typing: osc(0.6, 0.0),
        glow: osc(0.4, 1.0),
        idle_secs: (t * 8.0) % span,
        caps: (t % 6.0) < 3.0,
        cpu: osc(0.5, 0.0),
        ram: osc(0.3, 2.0),
        gpu_temp: 40.0 + 50.0 * osc(0.5, 1.0),
        battery: (t * 0.08) % 1.0,
        charging: (t % 24.0) < 6.0,
        battery_known: true,
        ping_ms: if (t % 25.0) > 22.0 { -1.0 } else { 20.0 + 200.0 * osc(0.4, 0.0) },
        audio,
        bass: audio,
        beat: (-((t / 0.5).fract()) * 6.0).exp(),
        screen: hsv((t * 0.05) % 1.0, 0.7, 0.85),
        hour: (t * 1.2) % 24.0,
        pomo_phase: ph,
        pomo_frac: fr,
        pomo_left: 0.0,
    }
}

// ============================================================================
//  Sensorler (paylasilan atomikler)
// ============================================================================

struct Sensors {
    epoch: Instant,
    gpu_temp: AtomicI32,
    gpu_needed: AtomicBool,
    ping_ms: AtomicI32,
    ping_needed: AtomicBool,
    ping_host: Mutex<String>,
    audio_level: AtomicU32,
    audio_bass: AtomicU32,
    audio_last_ms: AtomicU64,
    screen_rgb: AtomicU32,
    screen_dom_rgb: AtomicU32,
    screen_lvl_pct: AtomicU32,
    screen_backend: AtomicU32, // 0=beklemede, 1=DXGI, 2=GDI
    screen_on: AtomicBool,
    screen_show_line: AtomicBool,
    screen_strip: AtomicU32,
    screen_vivid: AtomicU32,
    screen_adapt: AtomicBool,
    screen_min: AtomicU32,
    screen_gamma: AtomicU32,
    max_fps: AtomicU32,
    tray_toggle_nonce: AtomicU32,
    main_visible: AtomicBool,
}

impl Sensors {
    fn new(start_visible: bool) -> Sensors {
        Sensors {
            epoch: Instant::now(),
            gpu_temp: AtomicI32::new(-1),
            gpu_needed: AtomicBool::new(false),
            ping_ms: AtomicI32::new(-2),
            ping_needed: AtomicBool::new(false),
            ping_host: Mutex::new("1.1.1.1".to_string()),
            audio_level: AtomicU32::new(0),
            audio_bass: AtomicU32::new(0),
            audio_last_ms: AtomicU64::new(0),
            screen_rgb: AtomicU32::new(0),
            screen_dom_rgb: AtomicU32::new(0),
            screen_lvl_pct: AtomicU32::new(0),
            screen_backend: AtomicU32::new(0),
            screen_on: AtomicBool::new(false),
            screen_show_line: AtomicBool::new(false),
            screen_strip: AtomicU32::new(f2u(6.0)),
            screen_vivid: AtomicU32::new(f2u(1.0)),
            screen_adapt: AtomicBool::new(true),
            screen_min: AtomicU32::new(f2u(1.0)),
            screen_gamma: AtomicU32::new(f2u(1.0)),
            max_fps: AtomicU32::new(30),
            tray_toggle_nonce: AtomicU32::new(0),
            main_visible: AtomicBool::new(start_visible),
        }
    }
}

fn run_hidden(cmd: &str, args: &[&str]) -> Option<String> {
    let out = std::process::Command::new(cmd)
        .args(args)
        .creation_flags(0x0800_0000)
        .output()
        .ok()?;
    Some(String::from_utf8_lossy(&out.stdout).to_string())
}

fn parse_ping_ms(out: &str) -> Option<i32> {
    for line in out.lines() {
        if line.contains("TTL=") {
            if let Some(pos) = line.find("ms") {
                let bytes: Vec<char> = line[..pos].chars().collect();
                let mut digits = String::new();
                let mut k = bytes.len();
                while k > 0 && bytes[k - 1].is_ascii_digit() {
                    digits.insert(0, bytes[k - 1]);
                    k -= 1;
                }
                if let Ok(v) = digits.parse::<i32>() {
                    return Some(v);
                }
                return Some(1);
            }
            return Some(1);
        }
    }
    None
}

fn spawn_sensor_threads(sens: Arc<Sensors>) {
    // GPU sicakligi (nvidia-smi)
    let s1 = sens.clone();
    std::thread::spawn(move || loop {
        if s1.gpu_needed.load(Ordering::Relaxed) {
            let out = run_hidden(
                "nvidia-smi",
                &["--query-gpu=temperature.gpu", "--format=csv,noheader,nounits"],
            );
            let v = out
                .and_then(|o| o.lines().next().map(|l| l.trim().to_string()))
                .and_then(|l| l.parse::<i32>().ok())
                .unwrap_or(-1);
            s1.gpu_temp.store(v, Ordering::Relaxed);
            std::thread::sleep(Duration::from_millis(2000));
        } else {
            std::thread::sleep(Duration::from_millis(2000));
        }
    });

    // Ping
    let s2 = sens.clone();
    std::thread::spawn(move || loop {
        if s2.ping_needed.load(Ordering::Relaxed) {
            let host = s2.ping_host.lock().unwrap().clone();
            let ok_host = !host.is_empty()
                && host
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == ':');
            if ok_host {
                let out = run_hidden("ping", &["-n", "1", "-w", "1000", &host]);
                let v = out.and_then(|o| parse_ping_ms(&o)).unwrap_or(-1);
                s2.ping_ms.store(v, Ordering::Relaxed);
            } else {
                s2.ping_ms.store(-1, Ordering::Relaxed);
            }
            std::thread::sleep(Duration::from_millis(2500));
        } else {
            std::thread::sleep(Duration::from_millis(2000));
        }
    });

    // Ekran cizgisi yakalama (DXGI Desktop Duplication + dusuk yuklu GDI yedek, tam ms araligi)
    let s3 = sens;
    std::thread::spawn(move || {
        let mut dxgi: Option<DxgiCapturer> = None;
        let mut dxgi_retry_at = Instant::now();
        let mut gdi = GdiLineCapturer::new();
        let mut last_cfg: (u32, u32, bool, u32, u32) = (0, 0, false, 0, 0);

        loop {
            if !s3.screen_on.load(Ordering::Relaxed) {
                if dxgi.is_some() {
                    dxgi = None;
                }
                s3.screen_backend.store(0, Ordering::Relaxed);
                std::thread::sleep(Duration::from_millis(250));
                continue;
            }

            let t_cap = Instant::now();
            let strip_u = s3.screen_strip.load(Ordering::Relaxed);
            let vivid_u = s3.screen_vivid.load(Ordering::Relaxed);
            let adapt = s3.screen_adapt.load(Ordering::Relaxed);
            let min_u = s3.screen_min.load(Ordering::Relaxed);
            let gamma_u = s3.screen_gamma.load(Ordering::Relaxed);
            let cfg = (strip_u, vivid_u, adapt, min_u, gamma_u);
            let cfg_changed = cfg != last_cfg;

            let strip = u2f(strip_u);
            let vivid = u2f(vivid_u);
            let vmin = u2f(min_u) / 100.0;
            let gamma = u2f(gamma_u);

            // DXGI baslat (Optimus/hibrit GPU'da birincil monitor adapterini otomatik bulur)
            if dxgi.is_none() && Instant::now() >= dxgi_retry_at {
                match DxgiCapturer::new() {
                    Some(d) => dxgi = Some(d),
                    None => dxgi_retry_at = Instant::now() + Duration::from_secs(3),
                }
            }

            let mut updated: Option<(LineAnalysis, u32)> = None;
            let mut dxgi_unchanged = false;

            if let Some(d) = dxgi.as_mut() {
                match d.capture_band(strip, vivid, adapt, vmin, gamma) {
                    Ok(Some(res)) => updated = Some((res, 1)),
                    Ok(None) => {
                        // Ekran degismedi: 0 GPU kopyasi! Yalnizca ayar degistiyse son seridi yeniden analiz et.
                        s3.screen_backend.store(1, Ordering::Relaxed);
                        if cfg_changed {
                            if let Some(res) = d.reanalyze_last(vivid, adapt, vmin, gamma) {
                                updated = Some((res, 1));
                            } else if let Some(res) = gdi.capture_band(strip, vivid, adapt, vmin, gamma) {
                                updated = Some((res, 2));
                            }
                        } else {
                            dxgi_unchanged = true;
                        }
                    }
                    Err(_) => {
                        // Cozunurluk degisimi / UAC / HDR: DXGI'yi birak ve GDI yedegine gec
                        dxgi = None;
                        dxgi_retry_at = Instant::now() + Duration::from_secs(3);
                    }
                }
            }

            if updated.is_none() && !dxgi_unchanged {
                if let Some(res) = gdi.capture_band(strip, vivid, adapt, vmin, gamma) {
                    updated = Some((res, 2));
                }
            }

            if let Some((res, backend)) = updated {
                last_cfg = cfg;
                let r = c255(res.out_rgb[0]);
                let g = c255(res.out_rgb[1]);
                let b = c255(res.out_rgb[2]);
                s3.screen_rgb.store((r << 16) | (g << 8) | b, Ordering::Relaxed);
                let dom = ((res.dom_rgb[0] as u32) << 16)
                    | ((res.dom_rgb[1] as u32) << 8)
                    | (res.dom_rgb[2] as u32);
                s3.screen_dom_rgb.store(dom, Ordering::Relaxed);
                s3.screen_lvl_pct.store(res.level_pct, Ordering::Relaxed);
                s3.screen_backend.store(backend, Ordering::Relaxed);
            }

            let interval_ms = frame_interval_ms(s3.max_fps.load(Ordering::Relaxed));
            let target = Duration::from_micros((interval_ms * 1000.0).round() as u64);
            if let Some(rem) = target.checked_sub(t_cap.elapsed()) {
                std::thread::sleep(rem);
            }
        }
    });
}

#[derive(Clone, Copy, Debug)]
struct LineAnalysis {
    out_rgb: [f64; 3],
    dom_rgb: [u8; 3],
    level_pct: u32,
}

#[derive(Clone, Copy, Default)]
struct ColorBin {
    count: u32,
    sum_r: f64,
    sum_g: f64,
    sum_b: f64,
}

/// Secilen yatay cizgi (3 satirlik ince bant) uzerindeki EN FAZLA BULUNAN (baskin) rengi
/// sifir heap tahsisli 112-kovali histogramla bulur ve sRGB dogrusallastirmali algisal parlaklik uygular.
fn analyze_screen_line(
    bgra: &[u8],
    width: usize,
    row_stride: usize,
    height: usize,
    vivid: f64,
    adapt: bool,
    vmin: f64,
    gamma: f64,
) -> LineAnalysis {
    const HUE_BINS: usize = 36;
    const VAL_TIERS: usize = 3;
    let mut chrom = [ColorBin::default(); HUE_BINS * VAL_TIERS];
    let mut achrom = [ColorBin::default(); 4];
    let g_exp = gamma.clamp(1.0, 3.5);
    let mut line_lin_sum = 0.0f64;
    let mut total_px = 0.0f64;

    if width == 0 || height == 0 || row_stride < width * 4 {
        return LineAnalysis { out_rgb: [0.0; 3], dom_rgb: [0; 3], level_pct: 0 };
    }

    let x_step = (width / 160).max(1);
    for y in 0..height {
        let row_off = y * row_stride;
        if row_off + width * 4 > bgra.len() {
            break;
        }
        let mut x = 0usize;
        while x < width {
            let p = row_off + x * 4;
            let b = bgra[p] as f64;
            let g = bgra[p + 1] as f64;
            let r = bgra[p + 2] as f64;
            let (h, s, v) = rgb_to_hsv([r, g, b]);
            line_lin_sum += v.powf(g_exp);
            total_px += 1.0;

            if v < 0.04 || s < 0.12 {
                let ab = if v < 0.08 {
                    0
                } else if v < 0.35 {
                    1
                } else if v < 0.75 {
                    2
                } else {
                    3
                };
                achrom[ab].count += 1;
                achrom[ab].sum_r += r;
                achrom[ab].sum_g += g;
                achrom[ab].sum_b += b;
            } else {
                let hb = ((h * HUE_BINS as f64).floor() as usize) % HUE_BINS;
                let vt = if v < 0.35 {
                    0
                } else if v < 0.72 {
                    1
                } else {
                    2
                };
                let idx = vt * HUE_BINS + hb;
                chrom[idx].count += 1;
                chrom[idx].sum_r += r;
                chrom[idx].sum_g += g;
                chrom[idx].sum_b += b;
            }
            x += x_step;
        }
    }

    if total_px <= 0.0 {
        return LineAnalysis { out_rgb: [0.0; 3], dom_rgb: [0; 3], level_pct: 0 };
    }

    // Dairesel +/-1 ton komsulugu ile en kalabalik kromatik renk kumesini bul (kirmizi 0/360 sinirini korur)
    let mut best_score = 0.0f64;
    let mut best_hb = 0usize;
    let mut best_vt = 0usize;
    for vt in 0..VAL_TIERS {
        let base = vt * HUE_BINS;
        for hb in 0..HUE_BINS {
            let c0 = chrom[base + hb].count as f64;
            if c0 == 0.0 {
                continue;
            }
            let c_prev = chrom[base + (hb + HUE_BINS - 1) % HUE_BINS].count as f64;
            let c_next = chrom[base + (hb + 1) % HUE_BINS].count as f64;
            let sc = c0 + 0.4 * c_prev + 0.4 * c_next;
            if sc > best_score {
                best_score = sc;
                best_hb = hb;
                best_vt = vt;
            }
        }
    }

    let (mut chrom_cnt, mut cr, mut cg, mut cb) = (0u32, 0.0f64, 0.0f64, 0.0f64);
    if best_score > 0.0 {
        let base = best_vt * HUE_BINS;
        for d in [HUE_BINS - 1, 0, 1] {
            let b = chrom[base + (best_hb + d) % HUE_BINS];
            chrom_cnt += b.count;
            cr += b.sum_r;
            cg += b.sum_g;
            cb += b.sum_b;
        }
    }
    let chrom_rgb = if chrom_cnt > 0 {
        [cr / chrom_cnt as f64, cg / chrom_cnt as f64, cb / chrom_cnt as f64]
    } else {
        [0.0, 0.0, 0.0]
    };

    // En kalabalik akromatik (siyah / gri / beyaz) kovayi bul
    let mut best_ab = 0usize;
    let mut achrom_cnt = 0u32;
    for (idx, b) in achrom.iter().enumerate() {
        if b.count > achrom_cnt {
            achrom_cnt = b.count;
            best_ab = idx;
        }
    }
    let achrom_rgb = if achrom_cnt > 0 {
        let b = achrom[best_ab];
        [b.sum_r / b.count as f64, b.sum_g / b.count as f64, b.sum_b / b.count as f64]
    } else {
        [0.0, 0.0, 0.0]
    };

    // Cizgide en fazla bulunan rengi sec (siyah cerceve/letterbox %70'in altindaysa baskin renk one cikar)
    let pick_chrom = chrom_cnt > 0
        && (chrom_cnt >= achrom_cnt
            || (best_ab == 0
                && (chrom_cnt as f64) >= total_px * 0.25
                && (achrom_cnt as f64) < total_px * 0.70));

    let (win_rgb, win_is_achrom) = if pick_chrom {
        (chrom_rgb, false)
    } else {
        (achrom_rgb, true)
    };

    let (h_win, s_win, win_v) = rgb_to_hsv(win_rgb);
    let (h_use, s_use) = if win_is_achrom && best_ab == 0 && chrom_cnt > 0 {
        // Siyah baskinsa bile hafif renk izi varsa gri yerine o tonu dusuk parlaklikta koru
        let (hc, sc, _) = rgb_to_hsv(chrom_rgb);
        (hc, (sc * vivid).min(1.0))
    } else if win_is_achrom {
        (h_win, s_win)
    } else {
        (h_win, (s_win * vivid).min(1.0))
    };

    let out_v = if adapt {
        let win_lin = win_v.powf(g_exp);
        let line_lin = clamp01(line_lin_sum / total_px);
        let level = if win_v < 0.06 {
            line_lin
        } else {
            clamp01(0.82 * win_lin + 0.18 * line_lin)
        };
        let vmin = clamp01(vmin);
        vmin + (1.0 - vmin) * level
    } else {
        smoothstep(0.0, 0.06, win_v)
    };

    let out_rgb = hsv(h_use, s_use, out_v);
    let dom_rgb = [c255(win_rgb[0]) as u8, c255(win_rgb[1]) as u8, c255(win_rgb[2]) as u8];
    let level_pct = (out_v * 100.0).round().clamp(0.0, 100.0) as u32;
    LineAnalysis { out_rgb, dom_rgb, level_pct }
}

fn line_band_y(sh: i32, strip_pct: f64) -> (i32, i32) {
    let pct = strip_pct.clamp(1.0, 99.0);
    let center_y = (((sh - 1).max(0) as f64) * (1.0 - pct / 100.0)).round() as i32;
    let band_h = 3.min(sh.max(1));
    let band_y = (center_y - 1).clamp(0, (sh - band_h).max(0));
    (band_y, band_h)
}

/// GPU tabanli, sifir DWM bekleme maliyetli DXGI Desktop Duplication yakalayici (sadece 3 satir kopyalar).
struct DxgiCapturer {
    ctx: windows::Win32::Graphics::Direct3D11::ID3D11DeviceContext,
    dupl: windows::Win32::Graphics::Dxgi::IDXGIOutputDuplication,
    staging: windows::Win32::Graphics::Direct3D11::ID3D11Texture2D,
    sw: u32,
    sh: u32,
    band_h: u32,
    last_band: Vec<u8>,
}

impl DxgiCapturer {
    fn new() -> Option<DxgiCapturer> {
        use windows::core::Interface;
        use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_UNKNOWN, D3D_FEATURE_LEVEL_11_0};
        use windows::Win32::Graphics::Direct3D11::{
            D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D,
            D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION,
            D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING,
        };
        use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
        use windows::Win32::Graphics::Dxgi::{
            CreateDXGIFactory1, IDXGIAdapter1, IDXGIFactory1, IDXGIOutput, IDXGIOutput1,
        };

        unsafe {
            let factory: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
            let mut chosen: Option<(IDXGIAdapter1, IDXGIOutput, u32, u32)> = None;

            let mut ai = 0u32;
            while let Ok(adapter) = factory.EnumAdapters1(ai) {
                ai += 1;
                let mut oi = 0u32;
                while let Ok(output) = adapter.EnumOutputs(oi) {
                    oi += 1;
                    if let Ok(desc) = output.GetDesc() {
                        if !desc.AttachedToDesktop.as_bool() {
                            continue;
                        }
                        let r = desc.DesktopCoordinates;
                        let w = (r.right - r.left).max(0) as u32;
                        let h = (r.bottom - r.top).max(0) as u32;
                        if w == 0 || h == 0 {
                            continue;
                        }
                        let is_primary = r.left == 0 && r.top == 0;
                        if is_primary {
                            chosen = Some((adapter.clone(), output, w, h));
                            break;
                        } else if chosen.is_none() {
                            chosen = Some((adapter.clone(), output, w, h));
                        }
                    }
                }
                if let Some((_, ref out, _, _)) = chosen {
                    if let Ok(d) = out.GetDesc() {
                        if d.DesktopCoordinates.left == 0 && d.DesktopCoordinates.top == 0 {
                            break;
                        }
                    }
                }
            }

            let (adapter, output, sw, sh) = chosen?;
            let mut device: Option<ID3D11Device> = None;
            let mut ctx: Option<ID3D11DeviceContext> = None;
            let levels = [D3D_FEATURE_LEVEL_11_0];
            D3D11CreateDevice(
                &adapter,
                D3D_DRIVER_TYPE_UNKNOWN,
                None,
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                Some(&levels),
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut ctx),
            )
            .ok()?;

            let device = device?;
            let ctx = ctx?;
            let output1: IDXGIOutput1 = output.cast().ok()?;
            let dupl = output1.DuplicateOutput(&device).ok()?;

            let band_h = 3u32.min(sh);
            let tex_desc = D3D11_TEXTURE2D_DESC {
                Width: sw,
                Height: band_h,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_STAGING,
                BindFlags: 0,
                CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                MiscFlags: 0,
            };
            let mut staging: Option<ID3D11Texture2D> = None;
            device.CreateTexture2D(&tex_desc, None, Some(&mut staging)).ok()?;
            let staging = staging?;

            Some(DxgiCapturer {
                ctx,
                dupl,
                staging,
                sw,
                sh,
                band_h,
                last_band: Vec::new(),
            })
        }
    }

    fn reanalyze_last(&self, vivid: f64, adapt: bool, vmin: f64, gamma: f64) -> Option<LineAnalysis> {
        let w = self.sw as usize;
        let h = self.band_h as usize;
        if self.last_band.len() < w * h * 4 {
            return None;
        }
        Some(analyze_screen_line(&self.last_band, w, w * 4, h, vivid, adapt, vmin, gamma))
    }

    fn capture_band(
        &mut self,
        strip_pct: f64,
        vivid: f64,
        adapt: bool,
        vmin: f64,
        gamma: f64,
    ) -> Result<Option<LineAnalysis>, ()> {
        use windows::core::Interface;
        use windows::Win32::Graphics::Direct3D11::{
            ID3D11Texture2D, D3D11_BOX, D3D11_MAPPED_SUBRESOURCE, D3D11_MAP_READ,
        };
        use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
        use windows::Win32::Graphics::Dxgi::{
            DXGI_ERROR_WAIT_TIMEOUT, DXGI_OUTDUPL_FRAME_INFO, IDXGIResource,
        };

        unsafe {
            let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
            let mut res: Option<IDXGIResource> = None;
            match self.dupl.AcquireNextFrame(0, &mut info, &mut res) {
                Ok(()) => {}
                Err(e) if e.code() == DXGI_ERROR_WAIT_TIMEOUT => return Ok(None),
                Err(_) => return Err(()),
            }

            let result = (|| -> Result<LineAnalysis, ()> {
                let res = res.ok_or(())?;
                let tex: ID3D11Texture2D = res.cast().map_err(|_| ())?;
                let mut tdesc = Default::default();
                tex.GetDesc(&mut tdesc);
                if tdesc.Width != self.sw
                    || tdesc.Height != self.sh
                    || tdesc.Format != DXGI_FORMAT_B8G8R8A8_UNORM
                {
                    return Err(());
                }

                let (band_y, band_h) = line_band_y(self.sh as i32, strip_pct);
                let src_box = D3D11_BOX {
                    left: 0,
                    top: band_y as u32,
                    front: 0,
                    right: self.sw,
                    bottom: (band_y + band_h) as u32,
                    back: 1,
                };
                self.ctx.CopySubresourceRegion(&self.staging, 0, 0, 0, 0, &tex, 0, Some(&src_box));

                let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
                self.ctx
                    .Map(&self.staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
                    .map_err(|_| ())?;

                let w = self.sw as usize;
                let h = band_h as usize;
                let pitch = mapped.RowPitch as usize;
                let total_bytes = pitch * h;
                let slice = std::slice::from_raw_parts(mapped.pData as *const u8, total_bytes);
                let analysis = analyze_screen_line(slice, w, pitch, h, vivid, adapt, vmin, gamma);

                // Ayar degisikliklerinde yeniden analiz icin kucuk 3 satirlik son bandi sakla
                self.last_band.resize(w * h * 4, 0);
                for row in 0..h {
                    let src_row = &slice[row * pitch..row * pitch + w * 4];
                    let dst_row = &mut self.last_band[row * w * 4..(row + 1) * w * 4];
                    dst_row.copy_from_slice(src_row);
                }

                self.ctx.Unmap(&self.staging, 0);
                Ok(analysis)
            })();

            let _ = self.dupl.ReleaseFrame();
            result.map(Some)
        }
    }
}

/// Kalici GDI yedek yakalayici: her karede handle olusturmaz ve HALFTONE kullanmaz (sadece 3 satir BitBlt).
struct GdiLineCapturer {
    sw: i32,
    band_h: i32,
    mem_dc: *mut c_void,
    bmp: *mut c_void,
    old_obj: *mut c_void,
    buf: Vec<u8>,
}

impl GdiLineCapturer {
    fn new() -> GdiLineCapturer {
        GdiLineCapturer {
            sw: 0,
            band_h: 3,
            mem_dc: null_mut(),
            bmp: null_mut(),
            old_obj: null_mut(),
            buf: Vec::new(),
        }
    }

    fn reset(&mut self) {
        unsafe {
            if !self.mem_dc.is_null() {
                if !self.old_obj.is_null() {
                    SelectObject(self.mem_dc, self.old_obj);
                    self.old_obj = null_mut();
                }
                if !self.bmp.is_null() {
                    DeleteObject(self.bmp);
                    self.bmp = null_mut();
                }
                DeleteDC(self.mem_dc);
                self.mem_dc = null_mut();
            }
        }
        self.sw = 0;
    }

    fn capture_band(
        &mut self,
        strip_pct: f64,
        vivid: f64,
        adapt: bool,
        vmin: f64,
        gamma: f64,
    ) -> Option<LineAnalysis> {
        unsafe {
            let sw = GetSystemMetrics(0);
            let sh = GetSystemMetrics(1);
            if sw <= 0 || sh <= 0 {
                return None;
            }
            let (band_y, band_h) = line_band_y(sh, strip_pct);
            let screen = GetDC(null_mut());
            if screen.is_null() {
                return None;
            }

            if self.sw != sw || self.band_h != band_h || self.mem_dc.is_null() || self.bmp.is_null() {
                self.reset();
                let mem = CreateCompatibleDC(screen);
                let bmp = CreateCompatibleBitmap(screen, sw, band_h);
                if mem.is_null() || bmp.is_null() {
                    if !bmp.is_null() {
                        DeleteObject(bmp);
                    }
                    if !mem.is_null() {
                        DeleteDC(mem);
                    }
                    ReleaseDC(null_mut(), screen);
                    return None;
                }
                let old = SelectObject(mem, bmp);
                self.mem_dc = mem;
                self.bmp = bmp;
                self.old_obj = old;
                self.sw = sw;
                self.band_h = band_h;
                self.buf.resize((sw * band_h * 4) as usize, 0);
            }

            let ok = BitBlt(self.mem_dc, 0, 0, sw, band_h, screen, 0, band_y, 0x00CC_0020);
            ReleaseDC(null_mut(), screen);
            if ok == 0 {
                return None;
            }

            let mut bi = BitmapInfo {
                header: BitmapInfoHeader {
                    size: std::mem::size_of::<BitmapInfoHeader>() as u32,
                    width: sw,
                    height: -band_h,
                    planes: 1,
                    bitcount: 32,
                    compression: 0,
                    size_image: 0,
                    xppm: 0,
                    yppm: 0,
                    clr_used: 0,
                    clr_important: 0,
                },
                colors: [0],
            };
            let got = GetDIBits(
                self.mem_dc,
                self.bmp,
                0,
                band_h as u32,
                self.buf.as_mut_ptr() as *mut c_void,
                &mut bi,
                0,
            );
            if got == 0 {
                return None;
            }
            Some(analyze_screen_line(
                &self.buf,
                sw as usize,
                (sw * 4) as usize,
                band_h as usize,
                vivid,
                adapt,
                vmin,
                gamma,
            ))
        }
    }
}

impl Drop for GdiLineCapturer {
    fn drop(&mut self) {
        self.reset();
    }
}

// ============================================================================
//  Ekranda Secilen Cizgi Gostergesi (WDA_EXCLUDEFROMCAPTURE + tiklama gecirgen)
// ============================================================================

static OVERLAY_PCT_X10: AtomicU32 = AtomicU32::new(120);
static OVERLAY_DOM_RGB: AtomicU32 = AtomicU32::new(0);

fn spawn_overlay_thread(sens: Arc<Sensors>, quit: Arc<AtomicBool>) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        use windows::core::PCWSTR;
        use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
        use windows::Win32::Graphics::Gdi::{
            BeginPaint, CreateSolidBrush, DeleteObject as GdiDeleteObject, EndPaint, FillRect,
            InvalidateRect, SetBkMode, SetTextColor, TextOutW, PAINTSTRUCT, TRANSPARENT,
        };
        use windows::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, PeekMessageW,
            RegisterClassW, SetLayeredWindowAttributes, SetWindowDisplayAffinity, SetWindowPos,
            ShowWindow, TranslateMessage, CS_HREDRAW, CS_VREDRAW, HWND_TOPMOST, LWA_ALPHA,
            LWA_COLORKEY, MSG, PM_REMOVE, SWP_NOACTIVATE, SWP_NOSIZE, SW_HIDE, SW_SHOWNOACTIVATE,
            WDA_EXCLUDEFROMCAPTURE, WM_ERASEBKGND, WM_PAINT, WNDCLASSW, WS_EX_LAYERED,
            WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
        };

        unsafe extern "system" fn wnd_proc(
            hwnd: HWND,
            msg: u32,
            wparam: WPARAM,
            lparam: LPARAM,
        ) -> LRESULT {
            match msg {
                WM_ERASEBKGND => LRESULT(1),
                WM_PAINT => {
                    let mut ps = PAINTSTRUCT::default();
                    let hdc = BeginPaint(hwnd, &mut ps);
                    let w = ps.rcPaint.right.max(GetSystemMetrics(0));

                    // Tamamen saydam arkaplan (magenta colorkey)
                    let key_brush = CreateSolidBrush(COLORREF(0x00FF_00FF));
                    let full = RECT { left: 0, top: 0, right: w, bottom: 24 };
                    FillRect(hdc, &full, key_brush);
                    let _ = GdiDeleteObject(key_brush);

                    // Kontrastli ince koyu cerceve + parlak camgobegi cizgi (tam ortada y=11..12)
                    let dark_brush = CreateSolidBrush(COLORREF(0x0018_1210));
                    FillRect(hdc, &RECT { left: 0, top: 9, right: w, bottom: 15 }, dark_brush);
                    let cyan_brush = CreateSolidBrush(COLORREF(0x00FF_E600)); // BGR: R=0, G=230, B=255
                    FillRect(hdc, &RECT { left: 0, top: 11, right: w, bottom: 13 }, cyan_brush);
                    let _ = GdiDeleteObject(cyan_brush);

                    // Sol ustte kucuk bilgi kutusu + canli baskin renk ornegi
                    let pill = RECT { left: 10, top: 2, right: 154, bottom: 22 };
                    FillRect(hdc, &pill, dark_brush);
                    let _ = GdiDeleteObject(dark_brush);

                    let dom = OVERLAY_DOM_RGB.load(Ordering::Relaxed);
                    let dr = (dom >> 16) & 0xFF;
                    let dg = (dom >> 8) & 0xFF;
                    let db = dom & 0xFF;
                    // Colorkey cakismasini onle (255,0,255 -> 254,0,255)
                    let dr_safe = if dr == 255 && dg == 0 && db == 255 { 254 } else { dr };
                    let sw_color = COLORREF((db << 16) | (dg << 8) | dr_safe);
                    let sw_brush = CreateSolidBrush(sw_color);
                    FillRect(hdc, &RECT { left: 15, top: 5, right: 29, bottom: 19 }, sw_brush);
                    let _ = GdiDeleteObject(sw_brush);

                    let pct = OVERLAY_PCT_X10.load(Ordering::Relaxed) as f64 / 10.0;
                    let label = format!("Alttan %{:.0}", pct);
                    let wlbl: Vec<u16> = label.encode_utf16().collect();
                    SetBkMode(hdc, TRANSPARENT);
                    SetTextColor(hdc, COLORREF(0x00FF_FFFF));
                    let _ = TextOutW(hdc, 36, 4, &wlbl);

                    let _ = EndPaint(hwnd, &ps);
                    LRESULT(0)
                }
                _ => DefWindowProcW(hwnd, msg, wparam, lparam),
            }
        }

        unsafe {
            let hinst = match GetModuleHandleW(None) {
                Ok(h) => h,
                Err(_) => return,
            };
            let cls_w = wide("TulparLineOverlayClass");
            let wc = WNDCLASSW {
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(wnd_proc),
                hInstance: hinst.into(),
                lpszClassName: PCWSTR(cls_w.as_ptr()),
                ..Default::default()
            };
            let _ = RegisterClassW(&wc);

            let sw = GetSystemMetrics(0).max(800);
            let title_w = wide("Tulpar Line Guide");
            let hwnd = match CreateWindowExW(
                WS_EX_TOPMOST
                    | WS_EX_LAYERED
                    | WS_EX_TRANSPARENT
                    | WS_EX_TOOLWINDOW
                    | WS_EX_NOACTIVATE,
                PCWSTR(cls_w.as_ptr()),
                PCWSTR(title_w.as_ptr()),
                WS_POPUP,
                0,
                0,
                sw,
                24,
                None,
                None,
                hinst,
                None,
            ) {
                Ok(h) => h,
                Err(_) => return,
            };

            // Ekran yakalamadan (hem DXGI hem GDI) tamamen gizle ki kendi cizgimizi olcmeyelim!
            let _ = SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
            let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0x00FF_00FF), 235, LWA_COLORKEY | LWA_ALPHA);

            let mut shown = false;
            let mut last_y = -9999i32;
            let mut last_sw = sw;
            let mut last_dom = u32::MAX;
            let mut last_pct_x10 = u32::MAX;

            while !quit.load(Ordering::Relaxed) {
                let mut msg = MSG::default();
                while PeekMessageW(&mut msg, hwnd, 0, 0, PM_REMOVE).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }

                let want = sens.screen_show_line.load(Ordering::Relaxed)
                    && sens.screen_on.load(Ordering::Relaxed);
                if want {
                    let cur_sw = GetSystemMetrics(0).max(800);
                    let cur_sh = GetSystemMetrics(1).max(200);
                    let pct = u2f(sens.screen_strip.load(Ordering::Relaxed)).clamp(1.0, 99.0);
                    let center_y = (((cur_sh - 1) as f64) * (1.0 - pct / 100.0)).round() as i32;
                    let win_y = (center_y - 12).clamp(0, (cur_sh - 24).max(0));
                    let pct_x10 = (pct * 10.0).round() as u32;
                    let dom = sens.screen_dom_rgb.load(Ordering::Relaxed);

                    let mut need_paint = false;
                    if win_y != last_y || cur_sw != last_sw {
                        let flags = if cur_sw != last_sw {
                            SWP_NOACTIVATE
                        } else {
                            SWP_NOACTIVATE | SWP_NOSIZE
                        };
                        let _ = SetWindowPos(hwnd, HWND_TOPMOST, 0, win_y, cur_sw, 24, flags);
                        last_y = win_y;
                        last_sw = cur_sw;
                        need_paint = true;
                    }
                    if pct_x10 != last_pct_x10 {
                        OVERLAY_PCT_X10.store(pct_x10, Ordering::Relaxed);
                        last_pct_x10 = pct_x10;
                        need_paint = true;
                    }
                    if dom != last_dom {
                        OVERLAY_DOM_RGB.store(dom, Ordering::Relaxed);
                        last_dom = dom;
                        need_paint = true;
                    }
                    if !shown {
                        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                        shown = true;
                        need_paint = true;
                    }
                    if need_paint {
                        let _ = InvalidateRect(hwnd, None, false);
                    }
                    std::thread::sleep(Duration::from_millis(33));
                } else {
                    if shown {
                        let _ = ShowWindow(hwnd, SW_HIDE);
                        shown = false;
                    }
                    std::thread::sleep(Duration::from_millis(250));
                }
            }

            let _ = DestroyWindow(hwnd);
        }
    })
}

// ============================================================================
//  Bildirim Alani (System Tray) ve Simge Durumuna Kucultunce Gizleme
// ============================================================================

const WM_TRAY_ICON: u32 = 0x8000 + 1; // WM_APP + 1
const WM_INPUT_MSG: u32 = 0x00FF;
static TRAY_CMD: AtomicU32 = AtomicU32::new(0);
static TRAY_TASKBAR_MSG: AtomicU32 = AtomicU32::new(0);
static TRAY_KEY_EVENTS: AtomicU32 = AtomicU32::new(0);
static RAW_LAST_INPUT_TICK: AtomicU32 = AtomicU32::new(0);
static RAW_KEY_DOWN: [AtomicBool; 256] = {
    const FALSE: AtomicBool = AtomicBool::new(false);
    [FALSE; 256]
};

fn clear_raw_key_down() {
    for slot in &RAW_KEY_DOWN {
        slot.store(false, Ordering::Relaxed);
    }
}

/// Surecin klavye Raw Input (0x01/0x06) kaydinin RIDEV_INPUTSINK ile hala bizim tray_hwnd'ye
/// ait olup olmadigini kontrol eder. (winit EventLoop::new bu kaydi kendi penceresiyle ezer.)
fn is_keyboard_raw_input_ours(tray_hwnd: *mut c_void) -> bool {
    const HID_USAGE_PAGE_GENERIC: u16 = 0x01;
    const HID_USAGE_GENERIC_KEYBOARD: u16 = 0x06;
    const RIDEV_INPUTSINK: u32 = 0x0000_0100;
    let dev_sz = std::mem::size_of::<RawInputDevice>() as u32;
    unsafe {
        let mut stack_buf = [RawInputDevice {
            usage_page: 0,
            usage: 0,
            flags: 0,
            hwnd_target: null_mut(),
        }; 16];
        let mut count = stack_buf.len() as u32;
        let got = GetRegisteredRawInputDevices(stack_buf.as_mut_ptr(), &mut count, dev_sz);
        if got != u32::MAX {
            let n = (got as usize).min(stack_buf.len());
            return stack_buf[..n].iter().any(|d| {
                d.usage_page == HID_USAGE_PAGE_GENERIC
                    && d.usage == HID_USAGE_GENERIC_KEYBOARD
                    && d.hwnd_target == tray_hwnd
                    && (d.flags & RIDEV_INPUTSINK) != 0
            });
        }
        if count == 0 || count > 256 {
            return false;
        }
        let mut heap_buf = vec![
            RawInputDevice {
                usage_page: 0,
                usage: 0,
                flags: 0,
                hwnd_target: null_mut(),
            };
            count as usize
        ];
        let got2 = GetRegisteredRawInputDevices(heap_buf.as_mut_ptr(), &mut count, dev_sz);
        if got2 == u32::MAX {
            return false;
        }
        let n = (got2 as usize).min(heap_buf.len());
        heap_buf[..n].iter().any(|d| {
            d.usage_page == HID_USAGE_PAGE_GENERIC
                && d.usage == HID_USAGE_GENERIC_KEYBOARD
                && d.hwnd_target == tray_hwnd
                && (d.flags & RIDEV_INPUTSINK) != 0
        })
    }
}

/// Klavye Raw Input kaydi baska pencereye (orn. winit) kaydiysa veya silindiyse
/// yalnizca klavyeyi (0x01/0x06) RIDEV_INPUTSINK ile tray_hwnd'ye geri alir (fareye dokunmaz).
fn ensure_keyboard_raw_input(tray_hwnd: *mut c_void) -> bool {
    if is_keyboard_raw_input_ours(tray_hwnd) {
        return true;
    }
    let rid = RawInputDevice {
        usage_page: 0x01,   // HID_USAGE_PAGE_GENERIC
        usage: 0x06,        // HID_USAGE_GENERIC_KEYBOARD
        flags: 0x0000_0100, // RIDEV_INPUTSINK
        hwnd_target: tray_hwnd,
    };
    let ok = unsafe {
        RegisterRawInputDevices(&rid, 1, std::mem::size_of::<RawInputDevice>() as u32) != 0
    };
    if ok {
        clear_raw_key_down();
    }
    ok
}

fn create_tray_icon() -> Option<windows::Win32::UI::WindowsAndMessaging::HICON> {
    use windows::Win32::Foundation::TRUE;
    use windows::Win32::Graphics::Gdi::{CreateBitmap, DeleteObject as GdiDeleteObject};
    use windows::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, ICONINFO};

    const S: usize = 16;
    let mut bgra = vec![0u8; S * S * 4];
    for y in 0..S {
        for x in 0..S {
            let idx = (y * S + x) * 4;
            let border = x == 0 || y == 0 || x == S - 1 || y == S - 1;
            let key_row1 = (4..=6).contains(&y) && (2..=13).contains(&x) && (x % 3 != 1);
            let key_row2 = (8..=10).contains(&y) && (2..=13).contains(&x) && (x % 3 != 2);
            let spacebar = (12..=13).contains(&y) && (4..=11).contains(&x);
            let (r, g, b, a) = if border {
                (70u8, 175u8, 255u8, 255u8)
            } else if key_row1 {
                (100, 230, 255, 255)
            } else if key_row2 {
                (235, 110, 255, 255)
            } else if spacebar {
                (255, 255, 255, 255)
            } else {
                (18, 20, 30, 255)
            };
            bgra[idx] = b;
            bgra[idx + 1] = g;
            bgra[idx + 2] = r;
            bgra[idx + 3] = a;
        }
    }
    let mask = vec![0u8; (S / 8) * S];
    unsafe {
        let color_bmp = CreateBitmap(S as i32, S as i32, 1, 32, Some(bgra.as_ptr() as *const c_void));
        let mask_bmp = CreateBitmap(S as i32, S as i32, 1, 1, Some(mask.as_ptr() as *const c_void));
        if color_bmp.0.is_null() || mask_bmp.0.is_null() {
            if !color_bmp.0.is_null() {
                let _ = GdiDeleteObject(color_bmp);
            }
            if !mask_bmp.0.is_null() {
                let _ = GdiDeleteObject(mask_bmp);
            }
            return None;
        }
        let info = ICONINFO {
            fIcon: TRUE,
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask_bmp,
            hbmColor: color_bmp,
        };
        let icon = CreateIconIndirect(&info).ok();
        let _ = GdiDeleteObject(color_bmp);
        let _ = GdiDeleteObject(mask_bmp);
        icon
    }
}

fn find_main_window(target_pid: u32) -> Option<windows::Win32::Foundation::HWND> {
    use windows::Win32::Foundation::{BOOL, HWND, LPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowTextW, GetWindowThreadProcessId,
    };

    struct Search {
        pid: u32,
        found: Option<HWND>,
    }

    unsafe extern "system" fn cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let st = &mut *(lparam.0 as *mut Search);
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == st.pid {
            let mut buf = [0u16; 128];
            let len = GetWindowTextW(hwnd, &mut buf);
            if len > 0 {
                let title = String::from_utf16_lossy(&buf[..len as usize]);
                if title == "Tulpar LED Studio" {
                    st.found = Some(hwnd);
                    return BOOL(0);
                }
            }
        }
        BOOL(1)
    }

    let mut s = Search { pid: target_pid, found: None };
    unsafe {
        let _ = EnumWindows(Some(cb), LPARAM(&mut s as *mut Search as isize));
    }
    s.found
}

fn find_any_main_window() -> Option<windows::Win32::Foundation::HWND> {
    use windows::Win32::Foundation::{BOOL, HWND, LPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowTextW};

    struct Search {
        found: Option<HWND>,
    }

    unsafe extern "system" fn cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let st = &mut *(lparam.0 as *mut Search);
        let mut buf = [0u16; 128];
        let len = GetWindowTextW(hwnd, &mut buf);
        if len > 0 {
            let title = String::from_utf16_lossy(&buf[..len as usize]);
            if title == "Tulpar LED Studio" {
                st.found = Some(hwnd);
                return BOOL(0);
            }
        }
        BOOL(1)
    }

    let mut s = Search { found: None };
    unsafe {
        let _ = EnumWindows(Some(cb), LPARAM(&mut s as *mut Search as isize));
    }
    s.found
}

fn spawn_tray_thread(
    shared: Arc<Mutex<Settings>>,
    sens: Arc<Sensors>,
    quit: Arc<AtomicBool>,
    start_in_tray: bool,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        use windows::core::PCWSTR;
        use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
        use windows::Win32::Graphics::Gdi::InvalidateRect;
        use windows::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows::Win32::System::Threading::GetCurrentProcessId;
        use windows::Win32::UI::Shell::{
            Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE,
            NOTIFYICONDATAW,
        };
        use windows::Win32::UI::WindowsAndMessaging::{
            AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon,
            DestroyMenu, DestroyWindow, DispatchMessageW, GetCursorPos, GetMessageW, IsIconic,
            IsWindow, IsWindowVisible, KillTimer, LoadIconW, PostMessageW, RegisterClassW,
            RegisterWindowMessageW, SetForegroundWindow, SetMenuDefaultItem, SetTimer, ShowWindow,
            TrackPopupMenu, TranslateMessage, HICON, IDI_APPLICATION, MF_SEPARATOR, MF_STRING,
            MSG, SW_HIDE, SW_RESTORE, SW_SHOW, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON,
            WINDOW_EX_STYLE, WM_CLOSE, WM_CONTEXTMENU, WM_LBUTTONDBLCLK, WM_LBUTTONUP, WM_NULL,
            WM_PAINT, WM_RBUTTONUP, WM_TIMER, WNDCLASSW, WS_POPUP,
        };

        unsafe extern "system" fn tray_wnd_proc(
            hwnd: HWND,
            msg: u32,
            wparam: WPARAM,
            lparam: LPARAM,
        ) -> LRESULT {
            if msg == WM_INPUT_MSG {
                // Olay tabanli sifir-CPU tus algilama (Raw Input RIDEV_INPUTSINK)
                let mut raw: RawInputKb = std::mem::zeroed();
                let mut sz = std::mem::size_of::<RawInputKb>() as u32;
                let hdr_sz = std::mem::size_of::<RawInputHeader>() as u32;
                let got = GetRawInputData(
                    lparam.0 as *mut c_void,
                    0x1000_0003, // RID_INPUT
                    &mut raw as *mut _ as *mut c_void,
                    &mut sz,
                    hdr_sz,
                );
                if got != u32::MAX && got > 0 && raw.header.dw_type == 1 {
                    RAW_LAST_INPUT_TICK.store(GetTickCount(), Ordering::Relaxed);
                    let vk = raw.keyboard.vkey as usize;
                    if vk >= 8 && vk < 255 && vk != 0x10 && vk != 0x11 && vk != 0x12 {
                        let is_up = (raw.keyboard.flags & 1) != 0; // RI_KEY_BREAK
                        if is_up {
                            RAW_KEY_DOWN[vk].store(false, Ordering::Relaxed);
                        } else if !RAW_KEY_DOWN[vk].swap(true, Ordering::Relaxed) {
                            TRAY_KEY_EVENTS.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                }
                return DefWindowProcW(hwnd, msg, wparam, lparam);
            }
            let tb_msg = TRAY_TASKBAR_MSG.load(Ordering::Relaxed);
            if tb_msg != 0 && msg == tb_msg {
                TRAY_CMD.store(4, Ordering::Release);
                return LRESULT(0);
            }
            if msg == WM_TRAY_ICON {
                let ev = (lparam.0 & 0xFFFF) as u32;
                if ev == WM_LBUTTONUP || ev == WM_LBUTTONDBLCLK {
                    TRAY_CMD.store(1, Ordering::Release);
                    return LRESULT(0);
                } else if ev == WM_RBUTTONUP || ev == WM_CONTEXTMENU {
                    if let Ok(menu) = CreatePopupMenu() {
                        let s_show = wide("Pencereyi Göster");
                        let s_toggle = wide("Işığı Aç / Kapat");
                        let s_exit = wide("Çıkış");
                        let _ = AppendMenuW(menu, MF_STRING, 1001, PCWSTR(s_show.as_ptr()));
                        let _ = AppendMenuW(menu, MF_STRING, 1002, PCWSTR(s_toggle.as_ptr()));
                        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
                        let _ = AppendMenuW(menu, MF_STRING, 1003, PCWSTR(s_exit.as_ptr()));
                        let _ = SetMenuDefaultItem(menu, 1001, 0);

                        let _ = SetForegroundWindow(hwnd);
                        let mut pt = POINT::default();
                        let _ = GetCursorPos(&mut pt);
                        let chosen = TrackPopupMenu(
                            menu,
                            TPM_RIGHTBUTTON | TPM_RETURNCMD | TPM_NONOTIFY,
                            pt.x,
                            pt.y,
                            0,
                            hwnd,
                            None,
                        );
                        let _ = PostMessageW(hwnd, WM_NULL, WPARAM(0), LPARAM(0));
                        let _ = DestroyMenu(menu);
                        match chosen.0 {
                            1001 => TRAY_CMD.store(1, Ordering::Release),
                            1002 => TRAY_CMD.store(2, Ordering::Release),
                            1003 => TRAY_CMD.store(3, Ordering::Release),
                            _ => {}
                        }
                    }
                    return LRESULT(0);
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }

        unsafe {
            let hinst = match GetModuleHandleW(None) {
                Ok(h) => h,
                Err(_) => return,
            };
            let tb_w = wide("TaskbarCreated");
            TRAY_TASKBAR_MSG.store(RegisterWindowMessageW(PCWSTR(tb_w.as_ptr())), Ordering::Relaxed);

            let cls_w = wide("TulparTrayHostClass");
            let wc = WNDCLASSW {
                lpfnWndProc: Some(tray_wnd_proc),
                hInstance: hinst.into(),
                lpszClassName: PCWSTR(cls_w.as_ptr()),
                ..Default::default()
            };
            let _ = RegisterClassW(&wc);

            let title_w = wide("TulparTrayHost");
            let tray_hwnd = match CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(cls_w.as_ptr()),
                PCWSTR(title_w.as_ptr()),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                hinst,
                None,
            ) {
                Ok(h) => h,
                Err(_) => return,
            };

            // Global klavye Raw Input kaydi (arka planda gizliyken ve oyunlarda 0% bosta CPU)
            let _ = ensure_keyboard_raw_input(tray_hwnd.0);

            let custom_icon = create_tray_icon();
            let hicon: HICON = custom_icon
                .or_else(|| LoadIconW(None, IDI_APPLICATION).ok())
                .unwrap_or_default();

            let mut tip = [0u16; 128];
            let tip_w = wide("Tulpar LED Studio (Göster / Gizle)");
            let n = tip_w.len().min(tip.len());
            tip[..n].copy_from_slice(&tip_w[..n]);

            let nid = NOTIFYICONDATAW {
                cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: tray_hwnd,
                uID: 1,
                uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
                uCallbackMessage: WM_TRAY_ICON,
                hIcon: hicon,
                szTip: tip,
                ..Default::default()
            };
            let _ = Shell_NotifyIconW(NIM_ADD, &nid);

            let my_pid = GetCurrentProcessId();
            let mut main_hwnd: Option<HWND> = None;
            let mut restore_cooldown = Instant::now();
            let mut pending_start_hide = start_in_tray;
            let mut flush_paint_at: Option<Instant> = None;
            let mut raw_reclaimed_after_main = false;
            let mut next_raw_check = Instant::now() + Duration::from_millis(250);
            let mut timer_fast = start_in_tray;
            let _ = SetTimer(tray_hwnd, 1, if timer_fast { 25 } else { 200 }, None);

            let mut msg = MSG::default();
            while !quit.load(Ordering::Relaxed) && GetMessageW(&mut msg, HWND::default(), 0, 0).as_bool() {
                let is_timer = msg.message == WM_TIMER;
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);

                // WM_INPUT sadece hizli atomik artirir; pencere denetimi yalnizca timer veya tray komutu gelince
                let cmd = TRAY_CMD.swap(0, Ordering::AcqRel);
                if cmd == 0 && !is_timer {
                    continue;
                }

                if main_hwnd.map(|h| !IsWindow(h).as_bool()).unwrap_or(true) {
                    main_hwnd = find_main_window(my_pid);
                }

                // winit EventLoop::new() surecin klavye Raw Input kaydini kendi penceresiyle ezer.
                // Ana pencere olusunca aninda geri alir, ardindan 2 sn'de bir koruma kontrolu yapar.
                if main_hwnd.is_some() && !raw_reclaimed_after_main {
                    if ensure_keyboard_raw_input(tray_hwnd.0) {
                        raw_reclaimed_after_main = true;
                    }
                    next_raw_check = Instant::now() + Duration::from_secs(2);
                } else if Instant::now() >= next_raw_check {
                    let _ = ensure_keyboard_raw_input(tray_hwnd.0);
                    let last_t = RAW_LAST_INPUT_TICK.load(Ordering::Relaxed);
                    if last_t != 0 && GetTickCount().wrapping_sub(last_t) > 1500 {
                        clear_raw_key_down();
                    }
                    next_raw_check = Instant::now()
                        + if raw_reclaimed_after_main {
                            Duration::from_secs(2)
                        } else {
                            Duration::from_millis(250)
                        };
                }

                match cmd {
                    1 => {
                        pending_start_hide = false;
                        flush_paint_at = None;
                        sens.main_visible.store(true, Ordering::Release);
                        if let Some(mh) = main_hwnd {
                            restore_cooldown = Instant::now() + Duration::from_millis(600);
                            let _ = ShowWindow(mh, SW_RESTORE);
                            let _ = ShowWindow(mh, SW_SHOW);
                            let _ = SetForegroundWindow(mh);
                            let _ = InvalidateRect(mh, None, false);
                        }
                    }
                    2 => {
                        if let Ok(mut guard) = shared.lock() {
                            guard.on = !guard.on;
                        }
                        sens.tray_toggle_nonce.fetch_add(1, Ordering::Relaxed);
                    }
                    3 => {
                        if let Some(mh) = main_hwnd {
                            let _ = PostMessageW(mh, WM_CLOSE, WPARAM(0), LPARAM(0));
                        } else {
                            quit.store(true, Ordering::Relaxed);
                        }
                    }
                    4 => {
                        let _ = Shell_NotifyIconW(NIM_ADD, &nid);
                        let _ = ensure_keyboard_raw_input(tray_hwnd.0);
                    }
                    _ => {}
                }

                // Gizlendikten 140 ms sonra tek bir WM_PAINT gonderip eframe'in ControlFlow::Poll
                // dongusunu kesin olarak ControlFlow::Wait (0.00% CPU) uykusuna dusur!
                if let Some(at) = flush_paint_at {
                    if Instant::now() >= at {
                        flush_paint_at = None;
                        if !sens.main_visible.load(Ordering::Acquire) {
                            if let Some(mh) = main_hwnd {
                                let _ = PostMessageW(mh, WM_PAINT, WPARAM(0), LPARAM(0));
                            }
                        }
                    }
                }

                // Baslangicta --tray ile acildiysa ilk gorunur oldugu anda hemen gizle;
                // normal kullanimda simge durumuna kucultulunce gorev cubugundan gizle (bildirim alaninda kalir)
                if let Some(mh) = main_hwnd {
                    if pending_start_hide && IsWindowVisible(mh).as_bool() {
                        sens.main_visible.store(false, Ordering::Release);
                        let _ = ShowWindow(mh, SW_HIDE);
                        pending_start_hide = false;
                        flush_paint_at = Some(Instant::now() + Duration::from_millis(140));
                    } else if IsWindowVisible(mh).as_bool()
                        && IsIconic(mh).as_bool()
                        && Instant::now() >= restore_cooldown
                    {
                        sens.main_visible.store(false, Ordering::Release);
                        let _ = ShowWindow(mh, SW_HIDE);
                        flush_paint_at = Some(Instant::now() + Duration::from_millis(140));
                    }
                }

                let want_fast = pending_start_hide || flush_paint_at.is_some();
                if want_fast != timer_fast {
                    timer_fast = want_fast;
                    let _ = SetTimer(tray_hwnd, 1, if timer_fast { 25 } else { 200 }, None);
                }
            }

            let _ = KillTimer(tray_hwnd, 1);
            let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
            let _ = DestroyWindow(tray_hwnd);
            if let Some(ic) = custom_icon {
                let _ = DestroyIcon(ic);
            }
        }
    })
}

// ============================================================================
//  Sistem Baslangici (Oturum Oncesi SYSTEM + Oturum Acilinca Bildirim Alani)
// ============================================================================

const GUI_ACTIVE_EVENT: &str = "Global\\TulparLedStudio_GuiActive";
const TASK_BOOT: &str = "TulparLedStudio_Boot";
const TASK_TRAY: &str = "TulparLedStudio_Tray";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct CliArgs {
    boot_led: bool,
    start_in_tray: bool,
    config_path: Option<String>,
}

fn parse_cli_args<I: IntoIterator<Item = String>>(args: I) -> CliArgs {
    let mut out = CliArgs::default();
    let mut it = args.into_iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--boot-led" => out.boot_led = true,
            "--tray" => out.start_in_tray = true,
            "--config" => {
                if let Some(p) = it.next() {
                    if !p.is_empty() {
                        out.config_path = Some(p);
                    }
                }
            }
            _ => {}
        }
    }
    out
}

fn is_gui_active() -> bool {
    const SYNCHRONIZE: u32 = 0x0010_0000;
    let w = wide(GUI_ACTIVE_EVENT);
    unsafe {
        let h = OpenEventW(SYNCHRONIZE, 0, w.as_ptr());
        if !h.is_null() {
            CloseHandle(h);
            true
        } else {
            false
        }
    }
}

struct GuiActiveGuard(*mut c_void);

impl Drop for GuiActiveGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
}

fn acquire_gui_guard() -> Option<GuiActiveGuard> {
    const ERROR_ALREADY_EXISTS: u32 = 183;
    let w = wide(GUI_ACTIVE_EVENT);
    unsafe {
        let h = CreateEventW(null_mut(), 1, 1, w.as_ptr());
        if h.is_null() {
            return Some(GuiActiveGuard(null_mut()));
        }
        if GetLastError() == ERROR_ALREADY_EXISTS {
            CloseHandle(h);
            return None;
        }
        Some(GuiActiveGuard(h))
    }
}

/// Oturum acilmadan once (Session 0 / kilit ekrani) calisacak klavye rengini hesaplar.
/// Masaustu henuz acilmadigi icin Ekran alt seridi seciliyse yumusak nefes alan guvenli aydinlatma uretir.
fn render_boot_fallback(s: &Settings, t: f64) -> [f64; 3] {
    let eff = if s.mode == Mode::Combine {
        if s.cmb_bg { s.cmb_base } else { Mode::Combine }
    } else {
        s.mode
    };
    if eff == Mode::Screen || eff == Mode::Combine || eff == Mode::KeyFlash || eff == Mode::Music {
        let sat = if s.white || s.key_white { 0.0 } else { 1.0 };
        let floor = (s.key_idle / 100.0).clamp(0.20, 0.70);
        let ceil = (floor + 0.25).min(0.90);
        let x = (1.0 - (2.0 * PI * t * s.speed.max(0.25) / 5.0).cos()) / 2.0;
        let v = floor + (ceil - floor) * x.powf(1.4);
        hsv(s.base_hue, sat, v)
    } else {
        let inp = demo_inputs(t, s);
        render_mode(s, eff, &inp, t)
    }
}

/// Oturum acilmadan once SYSTEM olarak (Session 0) tamamen penceresiz LED motorunu calistirir.
/// Kullanici oturum acip --tray basladiginda sifir titresimle (klavyeyi beyaza sifirlamadan) devredip cikar.
fn run_boot_led_loop(s: Settings) {
    if is_gui_active() {
        return;
    }
    let start = Instant::now();
    let mut led: Option<Led> = None;
    let mut next_retry = 0.0f64;
    let mut next_force = 0.0f64;

    while !is_gui_active() {
        let now = start.elapsed().as_secs_f64();
        if led.is_none() && now >= next_retry {
            match Led::load(&s.dll_path) {
                Ok(l) => led = Some(l),
                Err(_) => next_retry = now + 1.0,
            }
        }
        if now >= next_force {
            if let Some(l) = led.as_mut() {
                l.last = 0;
            }
            next_force = now + 5.0;
        }
        let mut c = render_boot_fallback(&s, now);
        let kb = if s.on { s.brightness } else { 0.0 };
        c = [c[0] * kb, c[1] * kb, c[2] * kb];
        if let Some(l) = led.as_mut() {
            l.send(c[0], c[1], c[2]);
        }
        let interval_ms = frame_interval_ms(s.max_fps);
        let sleep_us = (interval_ms * 1000.0).round() as u64;
        std::thread::sleep(Duration::from_micros(sleep_us.clamp(16_000, 100_000)));
    }
}

fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

fn build_boot_task_xml(exe_path: &str, cfg_path: &str) -> String {
    let exe_x = xml_escape(exe_path);
    let args_x = xml_escape(&format!("--boot-led --config \"{}\"", cfg_path));
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-16\"?>\r\n\
<Task version=\"1.2\" xmlns=\"http://schemas.microsoft.com/windows/2004/02/mit/task\">\r\n\
  <Triggers>\r\n\
    <BootTrigger>\r\n\
      <Enabled>true</Enabled>\r\n\
    </BootTrigger>\r\n\
  </Triggers>\r\n\
  <Principals>\r\n\
    <Principal id=\"Author\">\r\n\
      <UserId>S-1-5-18</UserId>\r\n\
      <RunLevel>HighestAvailable</RunLevel>\r\n\
    </Principal>\r\n\
  </Principals>\r\n\
  <Settings>\r\n\
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>\r\n\
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>\r\n\
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>\r\n\
    <AllowHardTerminate>true</AllowHardTerminate>\r\n\
    <StartWhenAvailable>true</StartWhenAvailable>\r\n\
    <Enabled>true</Enabled>\r\n\
    <Hidden>true</Hidden>\r\n\
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>\r\n\
  </Settings>\r\n\
  <Actions Context=\"Author\">\r\n\
    <Exec>\r\n\
      <Command>{}</Command>\r\n\
      <Arguments>{}</Arguments>\r\n\
    </Exec>\r\n\
  </Actions>\r\n\
</Task>\r\n",
        exe_x, args_x
    )
}

fn build_tray_task_xml(exe_path: &str, user_id: &str) -> String {
    let exe_x = xml_escape(exe_path);
    let user_x = xml_escape(user_id);
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-16\"?>\r\n\
<Task version=\"1.2\" xmlns=\"http://schemas.microsoft.com/windows/2004/02/mit/task\">\r\n\
  <Triggers>\r\n\
    <LogonTrigger>\r\n\
      <Enabled>true</Enabled>\r\n\
      <UserId>{user}</UserId>\r\n\
    </LogonTrigger>\r\n\
  </Triggers>\r\n\
  <Principals>\r\n\
    <Principal id=\"Author\">\r\n\
      <UserId>{user}</UserId>\r\n\
      <LogonType>InteractiveToken</LogonType>\r\n\
      <RunLevel>HighestAvailable</RunLevel>\r\n\
    </Principal>\r\n\
  </Principals>\r\n\
  <Settings>\r\n\
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>\r\n\
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>\r\n\
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>\r\n\
    <AllowHardTerminate>true</AllowHardTerminate>\r\n\
    <StartWhenAvailable>true</StartWhenAvailable>\r\n\
    <Enabled>true</Enabled>\r\n\
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>\r\n\
  </Settings>\r\n\
  <Actions Context=\"Author\">\r\n\
    <Exec>\r\n\
      <Command>{exe}</Command>\r\n\
      <Arguments>--tray</Arguments>\r\n\
    </Exec>\r\n\
  </Actions>\r\n\
</Task>\r\n",
        user = user_x,
        exe = exe_x
    )
}

fn write_utf16le_bom(path: &std::path::Path, text: &str) -> std::io::Result<()> {
    let mut bytes = Vec::with_capacity(2 + text.len() * 2);
    bytes.push(0xFF);
    bytes.push(0xFE);
    for u in text.encode_utf16() {
        bytes.extend_from_slice(&u.to_le_bytes());
    }
    std::fs::write(path, bytes)
}

fn current_windows_user() -> String {
    if let Some(out) = run_hidden("whoami", &[]) {
        let trimmed = out.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    let dom = std::env::var("USERDOMAIN").unwrap_or_default();
    let usr = std::env::var("USERNAME").unwrap_or_default();
    if !dom.is_empty() && !usr.is_empty() {
        format!("{}\\{}", dom, usr)
    } else {
        usr
    }
}

fn run_schtasks(args: &[&str]) -> (bool, String) {
    match std::process::Command::new("schtasks.exe")
        .args(args)
        .creation_flags(0x0800_0000)
        .output()
    {
        Ok(out) => {
            let msg = format!(
                "{} {}",
                String::from_utf8_lossy(&out.stdout).trim(),
                String::from_utf8_lossy(&out.stderr).trim()
            )
            .trim()
            .to_string();
            (out.status.success(), msg)
        }
        Err(e) => (false, e.to_string()),
    }
}

fn is_autostart_enabled() -> bool {
    run_schtasks(&["/Query", "/TN", TASK_TRAY]).0 && run_schtasks(&["/Query", "/TN", TASK_BOOT]).0
}

fn set_autostart(enable: bool, settings: &Settings) -> Result<(), String> {
    if !enable {
        let _ = run_schtasks(&["/Delete", "/TN", TASK_BOOT, "/F"]);
        let _ = run_schtasks(&["/Delete", "/TN", TASK_TRAY, "/F"]);
        return Ok(());
    }

    settings.save();
    let exe = std::env::current_exe()
        .map_err(|e| format!("EXE yolu alınamadı: {}", e))?
        .to_string_lossy()
        .to_string();
    let cfg = settings_path()
        .ok_or_else(|| "Ayar dosyası yolu bulunamadı".to_string())?
        .to_string_lossy()
        .to_string();
    let user = current_windows_user();
    if user.is_empty() {
        return Err("Windows kullanıcı adı alınamadı".to_string());
    }

    let tmp = std::env::temp_dir();
    let boot_xml_p = tmp.join("tulpar_led_boot_task.xml");
    let tray_xml_p = tmp.join("tulpar_led_tray_task.xml");
    write_utf16le_bom(&boot_xml_p, &build_boot_task_xml(&exe, &cfg))
        .map_err(|e| format!("Boot XML yazılamadı: {}", e))?;
    write_utf16le_bom(&tray_xml_p, &build_tray_task_xml(&exe, &user))
        .map_err(|e| format!("Tray XML yazılamadı: {}", e))?;

    let boot_xml_s = boot_xml_p.to_string_lossy().to_string();
    let tray_xml_s = tray_xml_p.to_string_lossy().to_string();
    let (ok_boot, msg_boot) = run_schtasks(&["/Create", "/TN", TASK_BOOT, "/XML", &boot_xml_s, "/F"]);
    let (ok_tray, msg_tray) = run_schtasks(&["/Create", "/TN", TASK_TRAY, "/XML", &tray_xml_s, "/F"]);
    let _ = std::fs::remove_file(&boot_xml_p);
    let _ = std::fs::remove_file(&tray_xml_p);

    if !ok_boot {
        return Err(format!("Oturum öncesi görev oluşturulamadı: {}", msg_boot));
    }
    if !ok_tray {
        return Err(format!("Oturum sonrası tepsi görevi oluşturulamadı: {}", msg_tray));
    }
    Ok(())
}

/// Sistem sesini (loopback) dinleyip seviye ve bas enerjisi uretir.
fn start_audio(sens: Arc<Sensors>) {
    std::thread::spawn(move || {
        use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
        let host = cpal::default_host();
        let dev = match host.default_output_device() {
            Some(d) => d,
            None => return,
        };
        let cfg = match dev.default_output_config() {
            Ok(c) => c,
            Err(_) => return,
        };
        let channels = (cfg.channels() as usize).max(1);
        let sr = cfg.sample_rate().0 as f32;
        let fmt = cfg.sample_format();
        let config: cpal::StreamConfig = cfg.into();
        let alpha = 1.0 - (-2.0 * std::f32::consts::PI * 150.0 / sr).exp();
        let s2 = sens.clone();
        let mut lp = 0.0f32;
        let err_fn = |_e: cpal::StreamError| {};
        let stream = match fmt {
            cpal::SampleFormat::F32 => dev.build_input_stream(
                &config,
                move |data: &[f32], _: &cpal::InputCallbackInfo| {
                    let mut sum = 0.0f32;
                    let mut bsum = 0.0f32;
                    let mut n = 0usize;
                    for frame in data.chunks(channels) {
                        let m: f32 = frame.iter().sum::<f32>() / channels as f32;
                        sum += m * m;
                        lp += alpha * (m - lp);
                        bsum += lp * lp;
                        n += 1;
                    }
                    if n > 0 {
                        let rms = (sum / n as f32).sqrt();
                        let bass = (bsum / n as f32).sqrt();
                        s2.audio_level.store(rms.to_bits(), Ordering::Relaxed);
                        s2.audio_bass.store(bass.to_bits(), Ordering::Relaxed);
                        s2.audio_last_ms
                            .store(s2.epoch.elapsed().as_millis() as u64, Ordering::Relaxed);
                    }
                },
                err_fn,
                None,
            ),
            _ => return,
        };
        if let Ok(st) = stream {
            let _ = st.play();
            loop {
                std::thread::sleep(Duration::from_secs(1));
            }
        }
    });
}

// ============================================================================
//  LED surucusu (InsydeDCHU.dll)
// ============================================================================

type SetDataFn = unsafe extern "C" fn(i32, *const u8, i32) -> i32;

struct Led {
    f: SetDataFn,
    last: u32,
}

fn c255(v: f64) -> u32 {
    v.max(0.0).min(255.0).round() as u32
}

impl Led {
    fn load(path: &str) -> Result<Led, String> {
        unsafe {
            let w = wide(path);
            let h = LoadLibraryW(w.as_ptr());
            if h.is_null() {
                return Err(format!("DLL yüklenemedi (Win32 hata {}): {}", GetLastError(), path));
            }
            let p = GetProcAddress(h, b"SetDCHU_Data\0".as_ptr());
            if p.is_null() {
                return Err("SetDCHU_Data bulunamadı".to_string());
            }
            let f: SetDataFn = std::mem::transmute::<*mut c_void, SetDataFn>(p);
            Ok(Led { f, last: 0 })
        }
    }

    /// true donerse gercekten gonderildi.
    fn send(&mut self, r: f64, g: f64, b: f64) -> bool {
        let ri = c255(r);
        let gi = c255(g);
        let bs = (0.7843137254901961 * c255(b) as f64).round() as u32;
        let v: u32 = (0xF0u32 << 24) | (bs << 16) | (ri << 8) | gi;
        if v == self.last {
            return false;
        }
        self.last = v;
        let bytes = v.to_le_bytes();
        unsafe {
            (self.f)(103, bytes.as_ptr(), 4);
        }
        true
    }
}

// ============================================================================
//  Motor: tum efektleri hesaplayip klavyeye gonderir
// ============================================================================

#[derive(Clone, Default)]
struct Status {
    color: [u8; 3],
    info: String,
    error: String,
    send_ms: f64,
}

fn info_text(s: &Settings, i: &Inputs, sens: &Sensors) -> String {
    let screen_summary = || {
        let be = match sens.screen_backend.load(Ordering::Relaxed) {
            1 => "DXGI",
            2 => "GDI",
            _ => "...",
        };
        let dom = sens.screen_dom_rgb.load(Ordering::Relaxed);
        let lvl = sens.screen_lvl_pct.load(Ordering::Relaxed);
        format!(
            "{} · Çizgi %{:.0} · Baskın #{:02X}{:02X}{:02X} · Parlaklık %{}",
            be,
            s.screen_strip,
            (dom >> 16) & 0xFF,
            (dom >> 8) & 0xFF,
            dom & 0xFF,
            lvl
        )
    };
    match s.mode {
        Mode::System => match s.sys_src {
            SysSrc::Cpu => format!("CPU yükü %{:.0}", i.cpu * 100.0),
            SysSrc::Ram => format!("RAM kullanımı %{:.0}", i.ram * 100.0),
            SysSrc::Gpu => {
                if i.gpu_temp < 0.0 {
                    "GPU sıcaklığı okunamadı (nvidia-smi bulunamadı mı?)".to_string()
                } else {
                    format!("GPU {:.0} °C", i.gpu_temp)
                }
            }
        },
        Mode::Battery => {
            if !i.battery_known {
                "Pil bilgisi yok".to_string()
            } else if i.charging {
                format!("Şarjda, pil %{:.0}", i.battery * 100.0)
            } else {
                format!("Pil %{:.0}", i.battery * 100.0)
            }
        }
        Mode::Ping => {
            if i.ping_ms < -1.5 {
                "Ping bekleniyor".to_string()
            } else if i.ping_ms < 0.0 {
                "Bağlantı YOK".to_string()
            } else {
                format!("Ping {:.0} ms", i.ping_ms)
            }
        }
        Mode::Music => format!("Ses seviyesi %{:.0}", i.audio * 100.0),
        Mode::Screen => screen_summary(),
        Mode::TypingHeat => format!("Yazma hızı %{:.0}", i.typing * 100.0),
        Mode::Combine => {
            if s.cmb_bg && s.cmb_base == Mode::Screen {
                format!(
                    "{}{}",
                    screen_summary(),
                    if s.cmb_keys && i.act > 0.5 { " • yazıyor" } else { "" }
                )
            } else {
                format!(
                    "Arka plan: {}{}",
                    if s.cmb_bg { s.cmb_base.name() } else { "yok" },
                    if s.cmb_keys && i.act > 0.5 { " • yazıyor" } else { "" }
                )
            }
        }
        Mode::IdleActive => format!("Boşta {:.0} sn", i.idle_secs),
        Mode::DayTone => format!("Saat {:02}:{:02}", i.hour as i32, ((i.hour.fract()) * 60.0) as i32),
        Mode::Caps => {
            if i.caps {
                "Caps Lock AÇIK".to_string()
            } else {
                "Caps Lock kapalı".to_string()
            }
        }
        Mode::Pomodoro => match i.pomo_phase {
            1 => format!("Çalışma: {:02}:{:02} kaldı", (i.pomo_left / 60.0) as i32, (i.pomo_left % 60.0) as i32),
            2 => "Süre doldu! Mola zamanı".to_string(),
            3 => "Mola".to_string(),
            _ => "Durdu. Sağdan Başlat'a bas".to_string(),
        },
        _ => String::new(),
    }
}

fn engine(
    shared: Arc<Mutex<Settings>>,
    status: Arc<Mutex<Status>>,
    sens: Arc<Sensors>,
    quit: Arc<AtomicBool>,
) {
    let mut led: Option<Led> = None;
    let mut led_path = String::new();
    let mut err = String::new();
    let mut next_retry = 0.0f64;
    let mut next_force = 0.0f64;

    let mut keys: VecDeque<f64> = VecDeque::new();
    let mut flash = 0.0f64;
    let mut flash_hue = 0.0f64;
    let mut glow = 0.0f64;
    let mut flash_vis = 0.0f64;
    let mut act = 0.0f64;
    let mut last_press = -1000.0f64;
    let mut typing = 0.0f64;

    let mut last = 0.0f64;
    let mut cpu = 0.0f64;
    let mut ram = 0.0f64;
    let mut next_sys = 0.0f64;
    let mut prev_cpu: (u64, u64, u64) = (0, 0, 0);

    let mut battery = 0.0f64;
    let mut charging = false;
    let mut battery_known = false;
    let mut next_batt = 0.0f64;

    let mut audio_lvl = 0.0f64;
    let mut bass_avg = 0.0f64;
    let mut beat = 0.0f64;
    let mut audio_started = false;

    let mut screen_s = [0.0f64; 3];

    let mut pomo_phase = 0u8;
    let mut pomo_start = 0.0f64;
    let mut seen: Option<(u32, u32)> = None;

    let mut send_ms = 0.0f64;
    let mut last_host = String::new();

    while !quit.load(Ordering::Relaxed) {
        let s = shared.lock().unwrap().clone();
        let now = sens.epoch.elapsed().as_secs_f64();
        let mut dt = now - last;
        last = now;
        if dt > 0.5 {
            dt = 0.5;
        }
        if dt < 0.0001 {
            dt = 0.0001;
        }

        // sensor bayraklari
        // Combine modunda sensorler arka plan katmanina gore acilir
        let eff = if s.mode == Mode::Combine {
            if s.cmb_bg { s.cmb_base } else { Mode::Combine }
        } else {
            s.mode
        };
        sens.gpu_needed
            .store(eff == Mode::System && s.sys_src == SysSrc::Gpu, Ordering::Relaxed);
        sens.ping_needed.store(eff == Mode::Ping, Ordering::Relaxed);
        sens.screen_on.store(eff == Mode::Screen, Ordering::Relaxed);
        sens.screen_show_line
            .store(s.screen_show_line && eff == Mode::Screen, Ordering::Relaxed);
        sens.screen_strip.store(f2u(s.screen_strip), Ordering::Relaxed);
        sens.screen_vivid.store(f2u(s.screen_vivid), Ordering::Relaxed);
        sens.screen_adapt.store(s.screen_adapt, Ordering::Relaxed);
        sens.screen_min.store(f2u(s.screen_min), Ordering::Relaxed);
        sens.screen_gamma.store(f2u(s.screen_gamma), Ordering::Relaxed);
        sens.max_fps.store(s.max_fps.clamp(1, 60), Ordering::Relaxed);
        if s.ping_host != last_host {
            last_host = s.ping_host.clone();
            *sens.ping_host.lock().unwrap() = last_host.clone();
            sens.ping_ms.store(-2, Ordering::Relaxed);
        }
        if eff == Mode::Music && !audio_started {
            start_audio(sens.clone());
            audio_started = true;
        }

        // LED surucusu
        if s.dll_path != led_path || (led.is_none() && now >= next_retry) {
            led_path = s.dll_path.clone();
            match Led::load(&led_path) {
                Ok(l) => {
                    led = Some(l);
                    err.clear();
                }
                Err(e) => {
                    led = None;
                    err = e;
                    next_retry = now + 2.0;
                }
            }
        }
        if now >= next_force {
            if let Some(l) = led.as_mut() {
                l.last = 0;
            }
            next_force = now + 5.0;
        }

        // CPU / RAM (yalnizca System modunda okunur)
        if eff == Mode::System && now >= next_sys {
            next_sys = now + 0.5;
            let (mut idle, mut ker, mut usr) = (0u64, 0u64, 0u64);
            unsafe {
                GetSystemTimes(&mut idle, &mut ker, &mut usr);
            }
            let total = (ker + usr).saturating_sub(prev_cpu.1 + prev_cpu.2);
            let idl = idle.saturating_sub(prev_cpu.0);
            if prev_cpu.1 != 0 && total > 0 {
                cpu = clamp01(1.0 - idl as f64 / total as f64);
            }
            prev_cpu = (idle, ker, usr);
            let mut ms: MemoryStatusEx = unsafe { std::mem::zeroed() };
            ms.length = std::mem::size_of::<MemoryStatusEx>() as u32;
            unsafe {
                if GlobalMemoryStatusEx(&mut ms) != 0 {
                    ram = ms.load as f64 / 100.0;
                }
            }
        }
        // Pil (yalnizca Battery modunda okunur)
        if eff == Mode::Battery && now >= next_batt {
            next_batt = now + 2.0;
            let mut ps: PowerStatus = unsafe { std::mem::zeroed() };
            unsafe {
                if GetSystemPowerStatus(&mut ps) != 0 {
                    battery_known = ps.percent <= 100 && ps.flag != 128 && ps.flag != 255;
                    battery = (ps.percent.min(100)) as f64 / 100.0;
                    charging = ps.ac == 1;
                }
            }
        }
        // Saat (yalnizca DayTone modunda okunur)
        let hour = if eff == Mode::DayTone {
            let mut st: SystemTime = unsafe { std::mem::zeroed() };
            unsafe {
                GetLocalTime(&mut st);
            }
            st.hour as f64 + st.min as f64 / 60.0
        } else {
            12.0
        };

        // Bosta, caps (yalnizca ilgili modlarda okunur)
        let mut idle_secs = 0.0f64;
        if eff == Mode::IdleActive {
            let mut li = LastInputInfo { size: 8, time: 0 };
            unsafe {
                if GetLastInputInfo(&mut li) != 0 {
                    idle_secs = GetTickCount().wrapping_sub(li.time) as f64 / 1000.0;
                }
            }
        }
        let caps = if s.mode == Mode::Caps || (s.mode == Mode::Combine && s.cmb_caps) {
            unsafe { (GetKeyState(0x14) & 1) != 0 }
        } else {
            false
        };

        // Yazma (Raw Input olaylarindan sifir-CPU tuketimle okunur)
        let pressed = TRAY_KEY_EVENTS.swap(0, Ordering::Relaxed);
        for _ in 0..pressed.min(16) {
            keys.push_back(now);
            last_press = now;
            flash = 1.0;
            flash_hue = (flash_hue + 0.06).fract();
            glow = (glow + 0.07).min(1.0);
        }
        while let Some(&f) = keys.front() {
            if now - f > 3.0 {
                keys.pop_front();
            } else {
                break;
            }
        }
        let kps = keys.len() as f64 / 3.0;
        let target = clamp01(kps / 7.0);
        typing += (target - typing) * (1.0 - (-dt / 0.3).exp());
        flash *= (-dt / (0.4 / s.speed.max(0.25))).exp();
        glow *= (-dt / 2.5).exp();
        // Gorsel parlama: yumusak yukselis (~0.1 sn), sonra dogal sonum
        if flash > flash_vis {
            flash_vis += (flash - flash_vis) * (1.0 - (-dt / 0.03).exp());
        } else {
            flash_vis = flash;
        }
        // Yazma etkinligi: tusa basinca hizla 1, birakinca key_hold sn sonra yavasca 0
        let act_target = if now - last_press < s.key_hold { 1.0 } else { 0.0 };
        let act_tau = if act_target > act { 0.05 } else { 0.7 };
        act += (act_target - act) * (1.0 - (-dt / act_tau).exp());

        // Ses
        let age_ms = (sens.epoch.elapsed().as_millis() as u64)
            .saturating_sub(sens.audio_last_ms.load(Ordering::Relaxed));
        let (raw, braw) = if audio_started && age_ms < 250 {
            (
                f32::from_bits(sens.audio_level.load(Ordering::Relaxed)) as f64,
                f32::from_bits(sens.audio_bass.load(Ordering::Relaxed)) as f64,
            )
        } else {
            (0.0, 0.0)
        };
        if raw > audio_lvl {
            audio_lvl = raw;
        } else {
            audio_lvl += (raw - audio_lvl) * (1.0 - (-dt / 0.15).exp());
        }
        bass_avg += (braw - bass_avg) * (1.0 - (-dt / 1.0).exp());
        if braw > bass_avg * 1.35 && braw > 0.01 {
            beat = 1.0;
        }
        beat *= (-dt / 0.18).exp();

        // Ekran rengi (hizli tepki + sabit sahnede sifir titresim icin yakinsama)
        let packed = sens.screen_rgb.load(Ordering::Relaxed);
        let target_screen = [
            ((packed >> 16) & 0xFF) as f64,
            ((packed >> 8) & 0xFF) as f64,
            (packed & 0xFF) as f64,
        ];
        let k = 1.0 - (-dt / 0.12).exp();
        for c in 0..3 {
            let diff = target_screen[c] - screen_s[c];
            if diff.abs() < 0.4 {
                screen_s[c] = target_screen[c];
            } else {
                screen_s[c] += diff * k;
            }
        }

        // Pomodoro
        let (sn, rn) = (s.pomo_start_nonce, s.pomo_reset_nonce);
        match seen {
            None => seen = Some((sn, rn)),
            Some((a, b)) => {
                if sn != a {
                    pomo_phase = 1;
                    pomo_start = now;
                }
                if rn != b {
                    pomo_phase = 0;
                }
                seen = Some((sn, rn));
            }
        }
        let mut pomo_frac = 0.0f64;
        let mut pomo_left = 0.0f64;
        let ph = pomo_phase;
        match ph {
            1 => {
                let dur = (s.pomo_work * 60.0).max(1.0);
                let el = now - pomo_start;
                pomo_frac = el / dur;
                pomo_left = (dur - el).max(0.0);
                if el >= dur {
                    pomo_phase = 2;
                    pomo_start = now;
                }
            }
            2 => {
                let el = now - pomo_start;
                pomo_frac = el / 8.0;
                if el >= 8.0 {
                    pomo_phase = 3;
                    pomo_start = now;
                }
            }
            3 => {
                let dur = (s.pomo_break * 60.0).max(1.0);
                let el = now - pomo_start;
                pomo_frac = el / dur;
                pomo_left = (dur - el).max(0.0);
                if el >= dur {
                    pomo_phase = 0;
                }
            }
            _ => {}
        }

        let inp = Inputs {
            flash,
            flash_vis,
            act,
            flash_hue,
            typing,
            glow,
            idle_secs,
            caps,
            cpu,
            ram,
            gpu_temp: sens.gpu_temp.load(Ordering::Relaxed) as f64,
            battery,
            charging,
            battery_known,
            ping_ms: sens.ping_ms.load(Ordering::Relaxed) as f64,
            audio: (audio_lvl * s.music_gain).min(1.0),
            bass: (braw * s.music_gain).min(1.0),
            beat,
            screen: screen_s,
            hour,
            pomo_phase,
            pomo_frac,
            pomo_left,
        };

        let mut c = render(&s, &inp, now);
        let kb = if s.on { s.brightness } else { 0.0 };
        c = [c[0] * kb, c[1] * kb, c[2] * kb];

        if let Some(l) = led.as_mut() {
            let t0 = Instant::now();
            if l.send(c[0], c[1], c[2]) {
                send_ms = t0.elapsed().as_secs_f64() * 1000.0;
            }
        }

        {
            let mut stt = status.lock().unwrap();
            stt.color = [c255(c[0]) as u8, c255(c[1]) as u8, c255(c[2]) as u8];
            if sens.main_visible.load(Ordering::Relaxed) {
                stt.info = info_text(&s, &inp, &sens);
            }
            stt.error = err.clone();
            stt.send_ms = send_ms;
        }

        // Bir sonraki kareye kadar tam ms araliginda tek blok uyku (0 gereksiz uyanma!)
        let interval_ms = frame_interval_ms(s.max_fps);
        let next_frame = now + interval_ms / 1000.0;
        while !quit.load(Ordering::Relaxed) {
            let tn = sens.epoch.elapsed().as_secs_f64();
            if tn >= next_frame {
                break;
            }
            let rem_us = ((next_frame - tn) * 1_000_000.0).clamp(500.0, 100_000.0) as u64;
            std::thread::sleep(Duration::from_micros(rem_us));
        }
    }

    // Cikis: klavyeyi beyaza dondur
    if let Some(l) = led.as_mut() {
        l.last = 0;
        l.send(255.0, 255.0, 255.0);
    }
}

// ============================================================================
//  GUI
// ============================================================================

fn draw_keyboard(ui: &mut egui::Ui, rgb: [u8; 3]) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(w, 132.0), Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 14.0, Color32::from_rgb(9, 9, 13));
    p.rect_filled(
        rect,
        14.0,
        Color32::from_rgba_unmultiplied(rgb[0], rgb[1], rgb[2], 30),
    );
    let rows: [usize; 4] = [14, 14, 13, 12];
    let pad = 12.0f32;
    let gap = 4.0f32;
    let kw = ((rect.width() - pad * 2.0) / 14.0 - gap).max(6.0);
    let kh = ((rect.height() - pad * 2.0) / 5.0 - gap).max(6.0);
    let fill = Color32::from_rgba_unmultiplied(rgb[0], rgb[1], rgb[2], 60);
    let line = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
    for (ri, n) in rows.iter().enumerate() {
        let row_w = *n as f32 * (kw + gap) - gap;
        let x0 = rect.center().x - row_w / 2.0;
        let y = rect.top() + pad + ri as f32 * (kh + gap);
        for k in 0..*n {
            let r = Rect::from_min_size(
                Pos2::new(x0 + k as f32 * (kw + gap), y),
                egui::vec2(kw, kh),
            );
            p.rect_filled(r, 4.0, fill);
            p.rect_stroke(r, 4.0, Stroke::new(1.3_f32, line));
        }
    }
    let sw = kw * 6.0 + gap * 5.0;
    let sy = rect.top() + pad + 4.0 * (kh + gap);
    let r = Rect::from_min_size(
        Pos2::new(rect.center().x - sw / 2.0, sy),
        egui::vec2(sw, kh),
    );
    p.rect_filled(r, 4.0, fill);
    p.rect_stroke(r, 4.0, Stroke::new(1.3_f32, line));
}

fn draw_card(ui: &mut egui::Ui, m: Mode, selected: bool, base: &Settings, t: f64) -> bool {
    let size = egui::vec2(206.0, 108.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let p = ui.painter_at(rect);
    let bg = if resp.hovered() {
        Color32::from_rgb(36, 36, 50)
    } else {
        Color32::from_rgb(26, 26, 36)
    };
    p.rect_filled(rect, 12.0, bg);

    let strip = Rect::from_min_size(rect.min + egui::vec2(8.0, 8.0), egui::vec2(size.x - 16.0, 44.0));
    let mut ps = base.clone();
    ps.mode = m;
    let n = 40usize;
    let w = strip.width() / n as f32;
    for k in 0..n {
        let tt = t - (n - 1 - k) as f64 * 0.07;
        let inp = demo_inputs(tt, &ps);
        let c = render(&ps, &inp, tt);
        let x0 = strip.left() + w * k as f32;
        let r = Rect::from_min_max(
            Pos2::new(x0, strip.top()),
            Pos2::new(x0 + w + 0.6, strip.bottom()),
        );
        p.rect_filled(r, 0.0, to_c32(c));
    }
    p.rect_filled(
        Rect::from_min_size(rect.min + egui::vec2(8.0, 57.0), egui::vec2(26.0, 3.0)),
        2.0,
        m.accent(),
    );
    p.text(
        rect.min + egui::vec2(8.0, 64.0),
        Align2::LEFT_TOP,
        m.name(),
        FontId::proportional(15.0),
        Color32::WHITE,
    );
    p.text(
        rect.min + egui::vec2(8.0, 85.0),
        Align2::LEFT_TOP,
        m.desc(),
        FontId::proportional(11.5),
        Color32::from_gray(150),
    );
    if selected {
        p.rect_stroke(rect, 12.0, Stroke::new(2.5_f32, m.accent()));
    }
    resp.clicked()
}

fn hue_slider(ui: &mut egui::Ui, hue: &mut f64) {
    let w = ui.available_width().min(280.0);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 24.0), Sense::click_and_drag());
    let p = ui.painter_at(rect);
    let n = 72usize;
    let sw = rect.width() / n as f32;
    for k in 0..n {
        let c = to_c32(hsv(k as f64 / n as f64, 1.0, 1.0));
        let x0 = rect.left() + sw * k as f32;
        p.rect_filled(
            Rect::from_min_max(Pos2::new(x0, rect.top()), Pos2::new(x0 + sw + 0.6, rect.bottom())),
            0.0,
            c,
        );
    }
    if resp.dragged() || resp.clicked() {
        if let Some(pos) = resp.interact_pointer_pos() {
            *hue = ((pos.x - rect.left()) / rect.width()).max(0.0).min(1.0) as f64;
        }
    }
    let mx = rect.left() + rect.width() * (*hue as f32);
    p.line_segment(
        [Pos2::new(mx, rect.top() - 2.0), Pos2::new(mx, rect.bottom() + 2.0)],
        Stroke::new(3.0_f32, Color32::WHITE),
    );
    p.rect_stroke(rect, 3.0, Stroke::new(1.0_f32, Color32::from_gray(90)));
}

/// Tus katmani ayarlari (Tus dalgasi modu ve Combine ortak kullanir).
fn key_panel(ui: &mut egui::Ui, s: &mut Settings, show_hold: bool) {
    ui.checkbox(&mut s.key_mono, "Tek renk (renk değişmesin)");
    if s.key_mono {
        ui.checkbox(&mut s.key_white, "Beyaz");
        if !s.key_white {
            ui.label("Tuş rengi");
            hue_slider(ui, &mut s.key_hue);
        }
    } else {
        ui.label(
            egui::RichText::new("Her tuşta renk kayar (çok renkli)")
                .small()
                .color(Color32::from_gray(130)),
        );
    }
    ui.add(
        egui::Slider::new(&mut s.key_idle, 0.0..=50.0)
            .text("Boşta parlaklık %")
            .fixed_decimals(0),
    );
    if show_hold {
        ui.add(
            egui::Slider::new(&mut s.key_hold, 0.3..=6.0)
                .text("Yazma bitince arka plana dön (sn)")
                .fixed_decimals(1),
        );
    }
}

impl App {
    /// LED kontrol arayuzu: sag ayar paneli + merkez efekt kartlari
    fn draw_led_tab(&mut self, ctx: &egui::Context, t: f64) {
        egui::SidePanel::right("opts").min_width(310.0).show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
            ui.add_space(8.0);
            let m = self.settings.mode;
            let eff = if m == Mode::Combine {
                if self.settings.cmb_bg { self.settings.cmb_base } else { Mode::Combine }
            } else {
                m
            };
            ui.heading(egui::RichText::new(m.name()).color(m.accent()));
            ui.label(egui::RichText::new(m.desc()).color(Color32::from_gray(150)));
            ui.separator();

            if m == Mode::Combine {
                ui.label(egui::RichText::new("Birlikte çalışacak katmanları tikle:").color(Color32::from_gray(170)));
                ui.add_space(4.0);
                ui.checkbox(&mut self.settings.cmb_bg, "Arka plan katmanı (tuşa basılmazken)");
                if self.settings.cmb_bg {
                    egui::ComboBox::from_label("Arka plan modu")
                        .selected_text(self.settings.cmb_base.name())
                        .show_ui(ui, |ui| {
                            for b in Mode::BASES.iter() {
                                ui.selectable_value(&mut self.settings.cmb_base, *b, b.name());
                            }
                        });
                }
                ui.add_space(6.0);
                ui.checkbox(&mut self.settings.cmb_keys, "Tuş katmanı (yazarken devreye girer)");
                if self.settings.cmb_keys { key_panel(ui, &mut self.settings, true); }
                ui.add_space(6.0);
                ui.checkbox(&mut self.settings.cmb_caps, "Caps Lock katmanı");
                if self.settings.cmb_caps {
                    ui.label("Caps rengi");
                    hue_slider(ui, &mut self.settings.caps_hue);
                    ui.add(egui::Slider::new(&mut self.settings.caps_strength, 10.0..=100.0).text("Renk gücü %").fixed_decimals(0));
                }
                if self.settings.cmb_bg {
                    ui.add_space(6.0); ui.separator();
                    ui.label(egui::RichText::new(format!("Arka plan ayarları: {}", eff.name())).strong());
                    ui.add_space(4.0);
                }
            } else if m == Mode::KeyFlash {
                key_panel(ui, &mut self.settings, false);
                ui.add_space(6.0);
            }

            if eff.uses_hue() {
                ui.label("Renk tonu");
                hue_slider(ui, &mut self.settings.base_hue);
                ui.checkbox(&mut self.settings.white, "Beyaz (renksiz)");
                ui.add_space(6.0);
            }
            if eff.uses_speed() || (m == Mode::Combine && self.settings.cmb_keys) {
                ui.add(egui::Slider::new(&mut self.settings.speed, 0.25..=4.0).text("Hız"));
                ui.add_space(6.0);
            }

            match eff {
                Mode::System => {
                    let label = match self.settings.sys_src { SysSrc::Cpu => "CPU yükü", SysSrc::Ram => "RAM kullanımı", SysSrc::Gpu => "GPU sıcaklığı" };
                    egui::ComboBox::from_label("Kaynak").selected_text(label).show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.settings.sys_src, SysSrc::Cpu, "CPU yükü");
                        ui.selectable_value(&mut self.settings.sys_src, SysSrc::Ram, "RAM kullanımı");
                        ui.selectable_value(&mut self.settings.sys_src, SysSrc::Gpu, "GPU sıcaklığı (nvidia-smi)");
                    });
                    ui.label("Mavi = düşük, kırmızı = yüksek.");
                }
                Mode::IdleActive => {
                    ui.add(egui::Slider::new(&mut self.settings.idle_breathe_after, 2.0..=120.0).text("Nefese geç (sn)"));
                    ui.add(egui::Slider::new(&mut self.settings.idle_off_after, 10.0..=1800.0).logarithmic(true).text("Sön (sn)"));
                }
                Mode::Music => {
                    ui.add(egui::Slider::new(&mut self.settings.music_gain, 1.0..=12.0).text("Hassasiyet"));
                    ui.label("Sistemden çalan sesi dinler (YouTube, Spotify...).");
                }
                Mode::Screen => {
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::Slider::new(&mut self.settings.screen_strip, 1.0..=99.0)
                                .text("Çizgi %")
                                .fixed_decimals(0),
                        );
                        ui.checkbox(&mut self.settings.screen_show_line, "Ekranda göster");
                    });
                    ui.label(
                        egui::RichText::new("Seçili çizgi üzerindeki en fazla bulunan (baskın) renk DXGI ile okunur; gösterge çizgisi yakalamadan gizlenir.")
                            .small()
                            .color(Color32::from_gray(130)),
                    );
                    ui.add_space(4.0);
                    ui.add(egui::Slider::new(&mut self.settings.screen_vivid, 1.0..=3.0).text("Canlılık"));
                    ui.add_space(4.0);
                    ui.checkbox(&mut self.settings.screen_adapt, "Rengin parlaklığına göre klavye parlaklığını ayarla");
                    if self.settings.screen_adapt {
                        ui.add(
                            egui::Slider::new(&mut self.settings.screen_min, 0.0..=100.0)
                                .text("Minimum parlaklık %")
                                .fixed_decimals(0),
                        );
                        ui.add(
                            egui::Slider::new(&mut self.settings.screen_gamma, 1.0..=3.5)
                                .text("Koyu renk bastırma (gamma)")
                                .fixed_decimals(1),
                        );
                        ui.label(
                            egui::RichText::new("sRGB algısal parlaklık: renk siyaha yaklaştıkça minimum parlaklığa (%1 varsayılan) iner, parlak renge yaklaştıkça %100'e çıkar. Combine modunda da çalışır.")
                                .small()
                                .color(Color32::from_gray(130)),
                        );
                    }
                }
                Mode::Pomodoro => {
                    ui.add(egui::Slider::new(&mut self.settings.pomo_work, 1.0..=90.0).text("Çalışma dk"));
                    ui.add(egui::Slider::new(&mut self.settings.pomo_break, 1.0..=30.0).text("Mola dk"));
                    ui.horizontal(|ui| {
                        if ui.button("▶ Başlat").clicked() { self.settings.pomo_start_nonce += 1; }
                        if ui.button("■ Sıfırla").clicked() { self.settings.pomo_reset_nonce += 1; }
                    });
                }
                Mode::Ping => {
                    ui.label("Hedef adres");
                    ui.text_edit_singleline(&mut self.settings.ping_host);
                }
                _ => {}
            }

            ui.add_space(14.0);
            ui.separator();
            ui.label(egui::RichText::new("InsydeDCHU.dll yolu").color(Color32::from_gray(150)));
            ui.text_edit_singleline(&mut self.settings.dll_path);
            ui.label(egui::RichText::new("Control Center / CC40 kapalı olmalı.").small().color(Color32::from_gray(120)));
            ui.add_space(8.0);
            });
        });

        egui::CentralPanel::default().show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(10.0, 10.0);
                ui.horizontal_wrapped(|ui| {
                    for m in Mode::ALL.iter() {
                        let selected = self.settings.mode == *m;
                        if draw_card(ui, *m, selected, &self.settings, t) { self.settings.mode = *m; }
                    }
                });
            });
        });
    }

}

struct App {
    settings: Settings,
    shared: Arc<Mutex<Settings>>,
    status: Arc<Mutex<Status>>,
    sens: Arc<Sensors>,
    seen_tray_toggle: u32,
    auto_start: bool,
    auto_start_msg: String,
    eco_label: String,
    hide_on_first_frame: bool,
    t0: Instant,
    saved_text: String,
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.hide_on_first_frame {
            self.hide_on_first_frame = false;
            self.sens.main_visible.store(false, Ordering::Release);
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }
        let cur_toggle = self.sens.tray_toggle_nonce.load(Ordering::Relaxed);
        if cur_toggle != self.seen_tray_toggle {
            self.seen_tray_toggle = cur_toggle;
            self.settings.on = self.shared.lock().unwrap().on;
        }
        // KRITIK: Pencere gizli veya simge durumundaysa request_repaint_after CAGIRMA!
        // Aksi halde eframe 0.29 ControlFlow::Poll dongusune girip 1 cekirdegi %100 yakar.
        let (minimized, focused) = ctx.input(|i| {
            let vp = i.viewport();
            (vp.minimized.unwrap_or(false), vp.focused.unwrap_or(true))
        });
        if minimized || !self.sens.main_visible.load(Ordering::Acquire) {
            *self.shared.lock().unwrap() = self.settings.clone();
            return;
        }
        let t = self.t0.elapsed().as_secs_f64();
        let st = self.status.lock().unwrap().clone();
        let dirty = self.settings.to_text() != self.saved_text;

        // ----------------------------------------------------------------
        //  UST PANEL: baslik + klavye + global kontroller
        // ----------------------------------------------------------------
        egui::TopBottomPanel::top("top").show(ctx, |ui| {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.heading(
                    egui::RichText::new("TULPAR LED STUDIO")
                        .color(Color32::from_rgb(130, 200, 255))
                        .strong(),
                );
                ui.label(
                    egui::RichText::new("tek bölgeli klavye LED kontrolü")
                        .color(Color32::from_gray(140)),
                );
            });
            ui.add_space(4.0);
            draw_keyboard(ui, st.color);
            ui.add_space(6.0);

            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut self.settings.on, "Işık açık");
                ui.add(
                    egui::Slider::new(&mut self.settings.brightness, 0.05..=1.0)
                        .text("Parlaklık")
                        .fixed_decimals(2),
                );
                ui.separator();
                let interval_ms = frame_interval_ms(self.settings.max_fps);
                ui.add(
                    egui::Slider::new(&mut self.settings.max_fps, 1..=60)
                        .text("Max FPS")
                        .suffix(" FPS"),
                );
                ui.label(
                    egui::RichText::new(format!("({:.1} ms)", interval_ms))
                        .color(Color32::from_rgb(130, 200, 255)),
                );
                ui.separator();
                if ui.button("Kaydet").clicked() {
                    self.settings.save();
                    self.saved_text = self.settings.to_text();
                }
                if dirty {
                    ui.colored_label(
                        Color32::from_rgb(255, 200, 90),
                        "● kaydedilmemiş değişiklik var",
                    );
                } else {
                    ui.colored_label(Color32::from_gray(130), "✓ kaydedildi (program bu ayarla açılır)");
                }
                ui.separator();
                let resp = ui
                    .checkbox(&mut self.auto_start, "Sistem başlangıcında çalıştır")
                    .on_hover_text(
                        "Etkinleştirildiğinde bilgisayar açılır açılmaz (oturum açılmadan önce) klavye ışığını başlatır; oturum açıldığında görev çubuğu yerine bildirim alanına küçültülmüş olarak devam eder.",
                    );
                if resp.changed() {
                    match set_autostart(self.auto_start, &self.settings) {
                        Ok(()) => {
                            if self.auto_start {
                                self.saved_text = self.settings.to_text();
                                self.auto_start_msg =
                                    "Başlangıç aktif (oturum öncesi + tepsi)".to_string();
                            } else {
                                self.auto_start_msg = "Başlangıç kapatıldı".to_string();
                            }
                        }
                        Err(e) => {
                            self.auto_start = !self.auto_start;
                            self.auto_start_msg = format!("Hata: {}", e);
                        }
                    }
                }
                if !self.auto_start_msg.is_empty() {
                    let col = if self.auto_start_msg.starts_with("Hata:") {
                        Color32::from_rgb(255, 110, 110)
                    } else {
                        Color32::from_rgb(120, 210, 150)
                    };
                    ui.colored_label(col, &self.auto_start_msg);
                }
            });
            ui.add_space(6.0);
        });

        // ----------------------------------------------------------------
        //  ALT PANEL: durum cubugu
        // ----------------------------------------------------------------
        egui::TopBottomPanel::bottom("bottom").show(ctx, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if st.error.is_empty() {
                    ui.colored_label(Color32::from_rgb(110, 220, 130), "● LED bağlı");
                    ui.label(format!("gönderim {:.1} ms", st.send_ms));
                } else {
                    ui.colored_label(Color32::from_rgb(255, 100, 100), format!("● {}", st.error));
                }
                ui.separator();
                ui.colored_label(Color32::from_rgb(110, 210, 150), &self.eco_label);
                ui.separator();
                ui.label(format!(
                    "{} FPS ({:.1} ms)",
                    self.settings.max_fps,
                    frame_interval_ms(self.settings.max_fps)
                ));
                ui.separator();
                ui.label(&st.info);
                ui.separator();
                ui.label(format!(
                    "#{:02X}{:02X}{:02X}",
                    st.color[0], st.color[1], st.color[2]
                ));
            });
            ui.add_space(4.0);
        });

        // ----------------------------------------------------------------
        //  ANA ICERIK: Sadece Klavye LED Kontrolu
        // ----------------------------------------------------------------
        self.draw_led_tab(ctx, t);

        *self.shared.lock().unwrap() = self.settings.clone();
        let interval_ms = frame_interval_ms(self.settings.max_fps);
        if !focused {
            ctx.request_repaint_after(Duration::from_millis(interval_ms.max(150.0).round() as u64));
        } else {
            ctx.request_repaint_after(Duration::from_micros(
                (interval_ms.max(16.666) * 1000.0).round() as u64,
            ));
        }
    }
}

fn setup_style(ctx: &egui::Context) {
    let mut v = egui::Visuals::dark();
    v.panel_fill = Color32::from_rgb(16, 16, 22);
    v.window_fill = Color32::from_rgb(20, 20, 28);
    v.extreme_bg_color = Color32::from_rgb(10, 10, 14);
    ctx.set_visuals(v);
}

fn main() -> Result<(), eframe::Error> {
    // Sureci hemen yalnizca Verimlilik (E) cekirdeklerine sabitle ve Windows 11 EcoQoS ac!
    let eco = apply_efficiency_mode();

    let raw_args: Vec<String> = std::env::args().skip(1).collect();
    let cli = parse_cli_args(raw_args.clone());

    // Oturum oncesi (SYSTEM / Session 0) penceresiz LED modu:
    if cli.boot_led {
        let s = Settings::load_from_path(
            cli.config_path
                .as_deref()
                .map(std::path::Path::new)
                .or_else(|| settings_path().as_deref().map(|_| std::path::Path::new("")))
                .filter(|p| !p.as_os_str().is_empty())
                .or(None),
        );
        let s = if cli.config_path.is_some() {
            s
        } else {
            Settings::load()
        };
        run_boot_led_loop(s);
        return Ok(());
    }

    // Yonetici degilse ayni argumanlarla kendini yonetici olarak yeniden baslat.
    unsafe {
        if IsUserAnAdmin() == 0 {
            if let Ok(exe) = std::env::current_exe() {
                let wexe = wide(&exe.to_string_lossy());
                let verb = wide("runas");
                let joined = raw_args
                    .iter()
                    .map(|a| {
                        if a.contains(' ') {
                            format!("\"{}\"", a)
                        } else {
                            a.clone()
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(" ");
                let wparams = wide(&joined);
                let p_ptr = if joined.is_empty() {
                    null()
                } else {
                    wparams.as_ptr()
                };
                ShellExecuteW(null_mut(), verb.as_ptr(), wexe.as_ptr(), p_ptr, null(), 1);
            }
            return Ok(());
        }
    }

    // Tek ornek korumasi: zaten calisan bir etkilesimli ornek varsa onu one getir ve cik.
    let _gui_guard = match acquire_gui_guard() {
        Some(g) => g,
        None => {
            if !cli.start_in_tray {
                if let Some(mh) = find_any_main_window() {
                    use windows::Win32::UI::WindowsAndMessaging::{
                        SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOW,
                    };
                    unsafe {
                        let _ = ShowWindow(mh, SW_RESTORE);
                        let _ = ShowWindow(mh, SW_SHOW);
                        let _ = SetForegroundWindow(mh);
                    }
                }
            }
            return Ok(());
        }
    };

    let settings = if let Some(ref p) = cli.config_path {
        Settings::load_from_path(Some(std::path::Path::new(p)))
    } else {
        Settings::load()
    };
    let first_text = settings.to_text();
    let auto_start = is_autostart_enabled();
    let shared = Arc::new(Mutex::new(settings.clone()));
    let status = Arc::new(Mutex::new(Status::default()));
    let sens = Arc::new(Sensors::new(!cli.start_in_tray));
    sens.max_fps.store(settings.max_fps.clamp(1, 60), Ordering::Relaxed);
    let quit = Arc::new(AtomicBool::new(false));

    spawn_sensor_threads(sens.clone());
    let overlay_thread = spawn_overlay_thread(sens.clone(), quit.clone());
    let tray_thread = spawn_tray_thread(shared.clone(), sens.clone(), quit.clone(), cli.start_in_tray);

    let eng = {
        let (a, b, c, d) = (shared.clone(), status.clone(), sens.clone(), quit.clone());
        std::thread::spawn(move || engine(a, b, c, d))
    };

    let mut vp = egui::ViewportBuilder::default()
        .with_inner_size([1150.0, 760.0])
        .with_min_inner_size([900.0, 620.0]);
    if cli.start_in_tray {
        vp = vp.with_active(false);
    }
    let options = eframe::NativeOptions {
        viewport: vp,
        ..Default::default()
    };

    let app = App {
        settings,
        shared,
        status,
        sens,
        seen_tray_toggle: 0,
        auto_start,
        auto_start_msg: String::new(),
        eco_label: eco.label(),
        hide_on_first_frame: cli.start_in_tray,
        t0: Instant::now(),
        saved_text: first_text,
    };

    let res = eframe::run_native(
        "Tulpar LED Studio",
        options,
        Box::new(move |cc| {
            setup_style(&cc.egui_ctx);
            Ok(Box::new(app))
        }),
    );

    quit.store(true, Ordering::Relaxed);
    let _ = eng.join();
    let _ = overlay_thread.join();
    let _ = tray_thread.join();
    res
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid_bgra(r: u8, g: u8, b: u8, w: usize, h: usize) -> Vec<u8> {
        let mut buf = Vec::with_capacity(w * h * 4);
        for _ in 0..(w * h) {
            buf.extend_from_slice(&[b, g, r, 255]);
        }
        buf
    }

    fn split_bgra(colors: &[(u8, u8, u8, usize)], h: usize) -> (Vec<u8>, usize) {
        let w: usize = colors.iter().map(|c| c.3).sum();
        let mut buf = Vec::with_capacity(w * h * 4);
        for _ in 0..h {
            for &(r, g, b, cnt) in colors {
                for _ in 0..cnt {
                    buf.extend_from_slice(&[b, g, r, 255]);
                }
            }
        }
        (buf, w)
    }

    #[test]
    fn test_fps_to_ms_conversion() {
        assert!((frame_interval_ms(30) - (1000.0 / 30.0)).abs() < 1e-6);
        assert!((frame_interval_ms(24) - (1000.0 / 24.0)).abs() < 1e-6);
        assert!((frame_interval_ms(60) - (1000.0 / 60.0)).abs() < 1e-6);
        assert!((frame_interval_ms(0) - 1000.0).abs() < 1e-6);
        assert!((frame_interval_ms(200) - (1000.0 / 60.0)).abs() < 1e-6);
    }

    #[test]
    fn test_defaults_and_persistence() {
        let d = Settings::default();
        assert_eq!(d.mode, Mode::Combine);
        assert!(d.on);
        assert!((d.brightness - 1.0).abs() < 1e-6);
        assert!((d.speed - 0.7).abs() < 1e-6);
        assert!(d.white);
        assert!((d.music_gain - 12.0).abs() < 1e-6);
        assert!((d.screen_strip - 6.0).abs() < 1e-6);
        assert!((d.screen_vivid - 1.0).abs() < 1e-6);
        assert!((d.key_idle - 15.0).abs() < 1e-6);
        assert!(d.key_mono);
        assert!(d.key_white);
        assert!((d.key_hold - 2.0).abs() < 1e-6);
        assert_eq!(d.cmb_base, Mode::Screen);
        assert!(d.cmb_bg);
        assert!(d.cmb_keys);
        assert!(d.cmb_caps);
        assert!((d.caps_strength - 100.0).abs() < 1e-6);
        assert!(d.screen_adapt);
        assert!(!d.screen_show_line);
        assert!((d.screen_min - 1.0).abs() < 1e-6);
        assert!((d.screen_gamma - 1.0).abs() < 1e-6);
        assert_eq!(d.max_fps, 30);

        let mut custom = d.clone();
        custom.screen_min = 100.0;
        custom.screen_strip = 75.0;
        custom.screen_show_line = true;
        custom.screen_gamma = 2.8;
        custom.max_fps = 24;
        custom.screen_adapt = false;
        let round = Settings::from_text(&custom.to_text());
        assert!(!round.screen_adapt);
        assert!(round.screen_show_line);
        assert!((round.screen_min - 100.0).abs() < 1e-6);
        assert!((round.screen_strip - 75.0).abs() < 1e-6);
        assert!((round.screen_gamma - 2.8).abs() < 1e-6);
        assert_eq!(round.max_fps, 24);

        let clamped = Settings::from_text("screen_min=150\nscreen_strip=200\nscreen_gamma=9\nmax_fps=0\n");
        assert!((clamped.screen_min - 100.0).abs() < 1e-6);
        assert!((clamped.screen_strip - 99.0).abs() < 1e-6);
        assert!((clamped.screen_gamma - 3.5).abs() < 1e-6);
        assert_eq!(clamped.max_fps, 1);
    }

    #[test]
    fn test_dominant_color_mode_selection() {
        // 70% kirmizi + 30% yesil -> camur kahverengi degil, SAF KIRMIZI secmeli!
        let (buf, w) = split_bgra(&[(220, 0, 0, 112), (0, 220, 0, 48)], 3);
        let res = analyze_screen_line(&buf, w, w * 4, 3, 1.4, true, 0.05, 2.2);
        assert!(res.dom_rgb[0] > 200 && res.dom_rgb[1] < 20 && res.dom_rgb[2] < 20, "expected red, got {:?}", res.dom_rgb);

        // Kirmizi 358 derece ve 2 derece sinirina bolunmus (%60) + %40 mavi -> kirmizi kazanmali!
        let (buf2, w2) = split_bgra(&[(230, 0, 8, 48), (230, 8, 0, 48), (0, 40, 230, 64)], 3);
        let res2 = analyze_screen_line(&buf2, w2, w2 * 4, 3, 1.4, true, 0.05, 2.2);
        assert!(res2.dom_rgb[0] > 200 && res2.dom_rgb[2] < 30, "expected red across hue seam, got {:?}", res2.dom_rgb);

        // %80 beyaz + %20 mavi -> beyaz kazanmali!
        let (buf3, w3) = split_bgra(&[(250, 250, 250, 128), (0, 60, 240, 32)], 3);
        let res3 = analyze_screen_line(&buf3, w3, w3 * 4, 3, 1.4, true, 0.05, 2.2);
        assert!(res3.out_rgb[0] > 220.0 && res3.out_rgb[1] > 220.0 && res3.out_rgb[2] > 220.0, "expected white, got {:?}", res3.out_rgb);
    }

    #[test]
    fn test_perceptual_adaptive_brightness_curve() {
        let levels = [0u8, 40, 80, 128, 175, 215, 255];
        let mut vs = Vec::new();
        for &r in &levels {
            let buf = solid_bgra(r, 0, 0, 160, 3);
            let res = analyze_screen_line(&buf, 160, 160 * 4, 3, 1.4, true, 0.05, 2.2);
            let (_, _, v) = rgb_to_hsv(res.out_rgb);
            vs.push(v);
        }
        assert!((vs[0] - 0.05).abs() < 0.01, "black should be ~5%, got {}", vs[0]);
        assert!(vs[2] < 0.16, "dark red (80) should be genuinely dim (<16%), got {}", vs[2]);
        assert!(vs[3] > 0.20 && vs[3] < 0.32, "mid-dark red (128) should be ~26%, got {}", vs[3]);
        assert!((vs[6] - 1.0).abs() < 0.01, "bright red (255) should be 100%, got {}", vs[6]);
        for i in 0..(vs.len() - 1) {
            assert!(vs[i] < vs[i + 1], "not strictly monotonic at {}: {:?}", i, vs);
        }

        // Tam parlak mavi de %100'e ulasabilmeli (Rec.709 mavi kisitlamasi olmamali!)
        let blue_buf = solid_bgra(0, 0, 255, 160, 3);
        let blue_res = analyze_screen_line(&blue_buf, 160, 160 * 4, 3, 1.4, true, 0.05, 2.2);
        assert_eq!(blue_res.level_pct, 100);

        // adapt = false -> koyu kirmizida tam parlaklik, saf siyahta 0
        let fixed_dark = analyze_screen_line(&solid_bgra(80, 0, 0, 160, 3), 160, 160 * 4, 3, 1.4, false, 0.05, 2.2);
        assert_eq!(fixed_dark.level_pct, 100);
        let fixed_black = analyze_screen_line(&solid_bgra(0, 0, 0, 160, 3), 160, 160 * 4, 3, 1.4, false, 0.05, 2.2);
        assert_eq!(fixed_black.level_pct, 0);
    }

    #[test]
    fn test_combine_mode_uses_screen_adaptive_brightness() {
        let mut s = Settings::default();
        s.mode = Mode::Combine;
        s.cmb_bg = true;
        s.cmb_base = Mode::Screen;
        s.cmb_keys = false;
        s.cmb_caps = false;
        s.screen_adapt = true;
        s.screen_min = 5.0;

        let mut i_dark = demo_inputs(0.0, &s);
        i_dark.screen = analyze_screen_line(&solid_bgra(64, 0, 0, 160, 3), 160, 160 * 4, 3, s.screen_vivid, true, s.screen_min / 100.0, s.screen_gamma).out_rgb;
        let mut i_bright = i_dark;
        i_bright.screen = analyze_screen_line(&solid_bgra(255, 0, 0, 160, 3), 160, 160 * 4, 3, s.screen_vivid, true, s.screen_min / 100.0, s.screen_gamma).out_rgb;

        let out_dark = render(&s, &i_dark, 0.0);
        let out_bright = render(&s, &i_bright, 0.0);
        let (_, _, vd) = rgb_to_hsv(out_dark);
        let (_, _, vb) = rgb_to_hsv(out_bright);
        assert!(vd < 0.30 && vb > 0.99, "Combine Screen dark={} bright={}", vd, vb);
    }

    #[test]
    fn test_cli_arg_parsing() {
        let empty = parse_cli_args(Vec::<String>::new());
        assert_eq!(empty, CliArgs { boot_led: false, start_in_tray: false, config_path: None });

        let tray = parse_cli_args(vec!["--tray".to_string()]);
        assert!(tray.start_in_tray && !tray.boot_led);

        let boot = parse_cli_args(vec![
            "--boot-led".to_string(),
            "--config".to_string(),
            r"C:\Users\aliha\AppData\Roaming\TulparLedStudio\ayarlar.txt".to_string(),
        ]);
        assert!(boot.boot_led && !boot.start_in_tray);
        assert_eq!(
            boot.config_path.as_deref(),
            Some(r"C:\Users\aliha\AppData\Roaming\TulparLedStudio\ayarlar.txt")
        );
    }

    #[test]
    fn test_task_scheduler_xml_generation() {
        let boot_xml = build_boot_task_xml(
            r"C:\Apps\A&B\TulparLedStudio_v4.exe",
            r"C:\Users\aliha\AppData\Roaming\TulparLedStudio\ayarlar.txt",
        );
        assert!(boot_xml.contains("<BootTrigger>"));
        assert!(boot_xml.contains("<UserId>S-1-5-18</UserId>"));
        assert!(boot_xml.contains("<RunLevel>HighestAvailable</RunLevel>"));
        assert!(boot_xml.contains("<DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>"));
        assert!(boot_xml.contains("<StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>"));
        assert!(boot_xml.contains("<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>"));
        assert!(boot_xml.contains("A&amp;B"));
        assert!(boot_xml.contains("--boot-led --config &quot;"));

        let tray_xml = build_tray_task_xml(r"C:\Apps\TulparLedStudio_v4.exe", r"PC\aliha");
        assert!(tray_xml.contains("<LogonTrigger>"));
        assert!(tray_xml.contains("<LogonType>InteractiveToken</LogonType>"));
        assert!(tray_xml.contains("<RunLevel>HighestAvailable</RunLevel>"));
        assert!(tray_xml.contains("<Arguments>--tray</Arguments>"));
        assert!(tray_xml.contains("<DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>"));
        assert!(tray_xml.contains("<UserId>PC\\aliha</UserId>"));
    }

    #[test]
    fn test_boot_led_prelogin_fallback() {
        let d = Settings::default(); // Mode::Combine + Screen base
        let c = render_boot_fallback(&d, 0.5);
        let (_, _, v) = rgb_to_hsv(c);
        assert!(v >= 0.19 && v <= 0.91, "pre-login glow should be clearly visible, got {}", v);

        let mut static_s = Settings::default();
        static_s.mode = Mode::Static;
        static_s.white = false;
        static_s.base_hue = 0.0; // red
        let cr = render_boot_fallback(&static_s, 0.5);
        assert!(cr[0] > 250.0 && cr[1] < 5.0 && cr[2] < 5.0);
    }

    #[test]
    fn test_e_core_extraction_and_live_eco_mode() {
        // Sentetik 6P + 8E (i7-12700H benzeri) CpuSet tamponu
        let mut buf = Vec::new();
        for lp in 0u8..20u8 {
            let mut rec = [0u8; 32];
            rec[0..4].copy_from_slice(&32u32.to_le_bytes()); // size
            rec[4..8].copy_from_slice(&0u32.to_le_bytes());  // CpuSetInformation
            rec[8..12].copy_from_slice(&(0x100u32 + lp as u32).to_le_bytes()); // id
            rec[12..14].copy_from_slice(&0u16.to_le_bytes()); // group 0
            rec[14] = lp;
            rec[18] = if lp < 12 { 1 } else { 0 }; // 0..11 P-core, 12..19 E-core
            buf.extend_from_slice(&rec);
        }
        let (ids, mask) = extract_e_cores(&buf);
        assert_eq!(ids.len(), 8);
        assert_eq!(mask, 0xFF000);

        // Homojen (tek sinifli) islemcide bos donmeli
        let mut homo = Vec::new();
        for lp in 0u8..8u8 {
            let mut rec = [0u8; 32];
            rec[0..4].copy_from_slice(&32u32.to_le_bytes());
            rec[8..12].copy_from_slice(&(0x100u32 + lp as u32).to_le_bytes());
            rec[14] = lp;
            rec[18] = 0;
            homo.extend_from_slice(&rec);
        }
        let (h_ids, h_mask) = extract_e_cores(&homo);
        assert!(h_ids.is_empty() && h_mask == 0);

        // Gercek donanimda canli E-Core sabitleme + EcoQoS testi!
        let info = apply_efficiency_mode();
        println!("LIVE_ECO_TEST: e_core_count={} mask=0x{:X} eco_qos_ok={} label={}",
            info.e_core_count, info.e_core_mask, info.eco_qos_ok, info.label());
        assert!(info.eco_qos_ok, "Windows EcoQoS etkinlestirilemedi");
        if info.e_core_count > 0 {
            let (mut pm, mut sm) = (0usize, 0usize);
            let ok = unsafe { GetProcessAffinityMask(GetCurrentProcess(), &mut pm, &mut sm) };
            assert_ne!(ok, 0);
            assert_eq!(pm, info.e_core_mask, "Process affinity E-Core maskesiyle eslesmedi");
        }
    }

    #[test]
    fn test_raw_keyboard_reclaim_after_overwrite() {
        use windows::core::PCWSTR;
        use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
        use windows::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassW, WINDOW_EX_STYLE,
            WNDCLASSW, WS_POPUP,
        };

        unsafe extern "system" fn test_wnd_proc(
            h: HWND,
            m: u32,
            w: WPARAM,
            l: LPARAM,
        ) -> LRESULT {
            DefWindowProcW(h, m, w, l)
        }

        unsafe {
            let hinst = GetModuleHandleW(None).expect("GetModuleHandleW");
            let cls_w = wide("TulparRawInputTestClass");
            let wc = WNDCLASSW {
                lpfnWndProc: Some(test_wnd_proc),
                hInstance: hinst.into(),
                lpszClassName: PCWSTR(cls_w.as_ptr()),
                ..Default::default()
            };
            let _ = RegisterClassW(&wc);

            let t1 = wide("TulparTestTray");
            let t2 = wide("TulparTestWinit");
            let tray_win = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(cls_w.as_ptr()),
                PCWSTR(t1.as_ptr()),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                hinst,
                None,
            )
            .expect("tray_win");
            let winit_sim_win = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(cls_w.as_ptr()),
                PCWSTR(t2.as_ptr()),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                hinst,
                None,
            )
            .expect("winit_sim_win");

            // 1) Bizim tray penceresi klavye Raw Input'u alir
            assert!(ensure_keyboard_raw_input(tray_win.0));
            assert!(is_keyboard_raw_input_ours(tray_win.0));

            // 2) winit EventLoop::new() simulasyonu: fare (0x02) + klavye (0x06) RIDEV_DEVNOTIFY ile ezer
            let winit_devs = [
                RawInputDevice {
                    usage_page: 0x01,
                    usage: 0x02,
                    flags: 0x0000_2000, // RIDEV_DEVNOTIFY
                    hwnd_target: winit_sim_win.0,
                },
                RawInputDevice {
                    usage_page: 0x01,
                    usage: 0x06,
                    flags: 0x0000_2000, // RIDEV_DEVNOTIFY (RIDEV_INPUTSINK yok!)
                    hwnd_target: winit_sim_win.0,
                },
            ];
            let reg_ok = RegisterRawInputDevices(
                winit_devs.as_ptr(),
                winit_devs.len() as u32,
                std::mem::size_of::<RawInputDevice>() as u32,
            );
            assert_ne!(reg_ok, 0, "winit Raw Input simulasyonu basarisiz");
            assert!(
                !is_keyboard_raw_input_ours(tray_win.0),
                "winit kaydi klavye Raw Input'u ezmis olmali"
            );

            // 3) Kendi kendini onaran geri alma: yalnizca klavyeyi RIDEV_INPUTSINK ile tray_win'e geri al
            assert!(ensure_keyboard_raw_input(tray_win.0));
            assert!(
                is_keyboard_raw_input_ours(tray_win.0),
                "ensure_keyboard_raw_input klavyeyi geri alamadi"
            );

            // 4) winit'in fare Raw Input kaydinin bozulmadigini dogrula
            let mut devs = [RawInputDevice {
                usage_page: 0,
                usage: 0,
                flags: 0,
                hwnd_target: null_mut(),
            }; 16];
            let mut cnt = devs.len() as u32;
            let got = GetRegisteredRawInputDevices(
                devs.as_mut_ptr(),
                &mut cnt,
                std::mem::size_of::<RawInputDevice>() as u32,
            );
            assert_ne!(got, u32::MAX);
            let mouse_preserved = devs[..(got as usize).min(devs.len())].iter().any(|d| {
                d.usage_page == 0x01 && d.usage == 0x02 && d.hwnd_target == winit_sim_win.0
            });
            assert!(mouse_preserved, "winit fare Raw Input kaydi korunmali");

            println!(
                "LIVE_RAW_INPUT_TEST: reclaimed=true mouse_preserved={}",
                mouse_preserved
            );

            // Temizlik
            let remove_devs = [
                RawInputDevice {
                    usage_page: 0x01,
                    usage: 0x02,
                    flags: 0x0000_0001, // RIDEV_REMOVE
                    hwnd_target: null_mut(),
                },
                RawInputDevice {
                    usage_page: 0x01,
                    usage: 0x06,
                    flags: 0x0000_0001, // RIDEV_REMOVE
                    hwnd_target: null_mut(),
                },
            ];
            let _ = RegisterRawInputDevices(
                remove_devs.as_ptr(),
                remove_devs.len() as u32,
                std::mem::size_of::<RawInputDevice>() as u32,
            );
            let _ = DestroyWindow(tray_win);
            let _ = DestroyWindow(winit_sim_win);
        }
    }
}
