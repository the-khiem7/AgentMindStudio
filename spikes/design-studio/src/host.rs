// Host-side reads of Windows accessibility settings and proof helpers. Read only; nothing is changed.
use crate::{DiffLine, Mark, Seg};
use slint::{ModelRc, SharedString, VecModel};

pub struct Settings {
    pub high_contrast: bool,
    pub animations: bool,
    pub text_scale: f32,
}

#[cfg(windows)]
mod win {
    #[repr(C)]
    pub struct HighContrastW {
        pub cb_size: u32,
        pub flags: u32,
        pub default_scheme: *mut u16,
    }
    pub const SPI_GETHIGHCONTRAST: u32 = 0x0042;
    pub const SPI_GETCLIENTAREAANIMATION: u32 = 0x1042;
    pub const HCF_HIGHCONTRASTON: u32 = 0x1;
    pub const HKEY_CURRENT_USER: isize = 0x8000_0001u32 as i32 as isize;
    pub const RRF_RT_REG_DWORD: u32 = 0x10;
    #[link(name = "user32")]
    extern "system" {
        pub fn SystemParametersInfoW(action: u32, param: u32, pv: *mut core::ffi::c_void, win_ini: u32) -> i32;
    }
    #[link(name = "advapi32")]
    extern "system" {
        pub fn RegGetValueW(
            key: isize,
            sub: *const u16,
            value: *const u16,
            flags: u32,
            ty: *mut u32,
            data: *mut core::ffi::c_void,
            len: *mut u32,
        ) -> i32;
    }
    pub fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }
}

#[cfg(windows)]
pub fn read_settings() -> Settings {
    use win::*;
    let mut hc = HighContrastW {
        cb_size: std::mem::size_of::<HighContrastW>() as u32,
        flags: 0,
        default_scheme: std::ptr::null_mut(),
    };
    let hc_ok = unsafe { SystemParametersInfoW(SPI_GETHIGHCONTRAST, hc.cb_size, &mut hc as *mut _ as *mut _, 0) } != 0;
    let mut anim: i32 = 1;
    let anim_ok =
        unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, &mut anim as *mut _ as *mut _, 0) } != 0;
    // Settings > Accessibility > Text size writes HKCU\Software\Microsoft\Accessibility\TextScaleFactor (100 to 225)
    let (sub, val) = (wide("Software\\Microsoft\\Accessibility"), wide("TextScaleFactor"));
    let mut data: u32 = 100;
    let mut len: u32 = 4;
    let rc = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            sub.as_ptr(),
            val.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            &mut data as *mut _ as *mut _,
            &mut len,
        )
    };
    Settings {
        high_contrast: hc_ok && hc.flags & HCF_HIGHCONTRASTON != 0,
        animations: !anim_ok || anim != 0,
        text_scale: if rc == 0 { data as f32 / 100.0 } else { 1.0 },
    }
}

#[cfg(not(windows))]
pub fn read_settings() -> Settings {
    Settings { high_contrast: false, animations: true, text_scale: 1.0 }
}

/// n synthetic raw-diff lines with a repeating mix of marks and one emphasised segment on changed lines.
pub fn synthetic_diff(n: usize) -> ModelRc<DiffLine> {
    let marks = [Mark::Same, Mark::Same, Mark::Same, Mark::Changed, Mark::Added, Mark::Removed, Mark::Preserved];
    let lines: Vec<DiffLine> = (0..n)
        .map(|i| {
            let mark = marks[i % marks.len()];
            let segs = vec![
                Seg { text: format!("    \"server-{i}\": {{ \"type\": \"local\", ").into(), emph: false, old_only: false },
                Seg {
                    text: format!("\"command\": [\"ams-fake-tool\", \"--n\", \"{i}\"]").into(),
                    emph: mark == Mark::Changed,
                    old_only: false,
                },
                Seg { text: " },".into(), emph: false, old_only: false },
            ];
            DiffLine {
                mark,
                old_no: if mark == Mark::Added { SharedString::default() } else { (i + 1).to_string().into() },
                new_no: if mark == Mark::Removed { SharedString::default() } else { (i + 1).to_string().into() },
                segs: ModelRc::new(VecModel::from(segs)),
                note: SharedString::default(),
            }
        })
        .collect();
    ModelRc::new(VecModel::from(lines))
}

/// Frame-to-frame gaps while the window was redrawing (gaps over 100 ms are idle time and are dropped).
pub fn print_frame_stats(frames: &[std::time::Instant]) {
    if frames.len() < 2 {
        return;
    }
    let mut gaps: Vec<f64> = frames.windows(2).map(|w| (w[1] - w[0]).as_secs_f64() * 1000.0).collect();
    gaps.retain(|g| *g < 100.0);
    gaps.sort_by(|a, b| a.partial_cmp(b).unwrap());
    if gaps.is_empty() {
        return;
    }
    let p = |q: f64| gaps[((gaps.len() - 1) as f64 * q).round() as usize];
    println!(
        "frames={} active_gaps={} median_ms={:.1} p95_ms={:.1} max_ms={:.1}",
        frames.len(),
        gaps.len(),
        p(0.5),
        p(0.95),
        gaps[gaps.len() - 1]
    );
}
