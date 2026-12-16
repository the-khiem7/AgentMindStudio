//! What the application reads from Windows about the user and the session: the profile folders
//! from the known-folder API (never from `USERPROFILE`, AMS-D39), the values of the override
//! variables the adapters name, and the appearance settings the window follows (dark or light,
//! high contrast, text size, animation).

use std::io;

use crate::winenv::{Hive, read_dword, read_string};

/// The profile folders and the override variables of one session, as plain text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostEnv {
    /// The profile folder (`FOLDERID_Profile`).
    pub home: String,
    /// The roaming application data folder (`FOLDERID_RoamingAppData`).
    pub appdata: String,
    /// `(name, value)` of every requested variable that is set and not empty.
    pub vars: Vec<(String, String)>,
}

impl HostEnv {
    /// Reads the known folders and the named variables of this process.
    pub fn capture(var_names: &[&str]) -> io::Result<Self> {
        let dirs = directories::BaseDirs::new()
            .ok_or_else(|| io::Error::other("the profile folder is not known"))?;
        let text = |p: &std::path::Path| {
            p.to_str()
                .map(str::to_owned)
                .ok_or_else(|| io::Error::other("a profile folder is not valid text"))
        };
        let vars = var_names
            .iter()
            .filter_map(|n| {
                std::env::var(n)
                    .ok()
                    .filter(|v| !v.is_empty())
                    .map(|v| ((*n).to_owned(), v))
            })
            .collect();
        Ok(HostEnv {
            home: text(dirs.home_dir())?,
            appdata: text(dirs.config_dir())?,
            vars,
        })
    }
}

/// The Windows appearance settings the window follows (AMS-D66, A11Y-7).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WindowsAppearance {
    /// `Some(true)` when apps use the dark theme, `None` when the setting is not readable.
    pub dark: Option<bool>,
    /// A contrast theme is active.
    pub high_contrast: bool,
    /// The animation effects are off.
    pub reduce_motion: bool,
    /// Text size factor, 1.0 to 2.25.
    pub text_scale: f32,
}

impl Default for WindowsAppearance {
    fn default() -> Self {
        WindowsAppearance {
            dark: None,
            high_contrast: false,
            reduce_motion: false,
            text_scale: 1.0,
        }
    }
}

/// Builds the appearance from the raw registry values. Pure, so the mapping is tested without a
/// registry: `apps_use_light` is `AppsUseLightTheme`, `contrast_flags` the `Flags` text of the
/// high-contrast key (bit 0 is "on"), `text_scale_percent` is `TextScaleFactor` and `min_animate`
/// is the `MinAnimate` text (`0` turns the window animations off).
pub fn appearance_from(
    apps_use_light: Option<u32>,
    contrast_flags: Option<&str>,
    text_scale_percent: Option<u32>,
    min_animate: Option<&str>,
) -> WindowsAppearance {
    let high_contrast = contrast_flags
        .and_then(|f| f.trim().parse::<u32>().ok())
        .is_some_and(|f| f & 1 == 1);
    let text_scale = text_scale_percent
        .map(|p| (p.clamp(100, 225) as f32) / 100.0)
        .unwrap_or(1.0);
    WindowsAppearance {
        dark: apps_use_light.map(|v| v == 0),
        high_contrast,
        reduce_motion: min_animate.is_some_and(|m| m.trim() == "0"),
        text_scale,
    }
}

/// Reads the appearance of the current user session from the registry. A value that cannot be
/// read keeps its default.
pub fn read_appearance() -> WindowsAppearance {
    let dword = |sub: &str, name: &str| read_dword(Hive::CurrentUser, sub, name).ok().flatten();
    let text = |sub: &str, name: &str| read_string(Hive::CurrentUser, sub, name).ok().flatten();
    appearance_from(
        dword(
            r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
            "AppsUseLightTheme",
        ),
        text(r"Control Panel\Accessibility\HighContrast", "Flags").as_deref(),
        dword(r"Software\Microsoft\Accessibility", "TextScaleFactor"),
        text(r"Control Panel\Desktop\WindowMetrics", "MinAnimate").as_deref(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dark_light_and_unreadable() {
        assert_eq!(appearance_from(Some(0), None, None, None).dark, Some(true));
        assert_eq!(appearance_from(Some(1), None, None, None).dark, Some(false));
        assert_eq!(appearance_from(None, None, None, None).dark, None);
    }

    #[test]
    fn contrast_flag_bit_zero_means_on() {
        assert!(appearance_from(None, Some("127"), None, None).high_contrast);
        assert!(appearance_from(None, Some("1"), None, None).high_contrast);
        assert!(!appearance_from(None, Some("126"), None, None).high_contrast);
        assert!(!appearance_from(None, Some("not a number"), None, None).high_contrast);
        assert!(!appearance_from(None, None, None, None).high_contrast);
    }

    #[test]
    fn text_scale_is_a_factor_clamped_to_the_supported_range() {
        let s = |p| appearance_from(None, None, Some(p), None).text_scale;
        assert!((s(100) - 1.0).abs() < 1e-6);
        assert!((s(150) - 1.5).abs() < 1e-6);
        assert!((s(225) - 2.25).abs() < 1e-6);
        assert!((s(400) - 2.25).abs() < 1e-6);
        assert!((s(10) - 1.0).abs() < 1e-6);
        assert!((appearance_from(None, None, None, None).text_scale - 1.0).abs() < 1e-6);
    }

    #[test]
    fn animation_off_is_a_zero_text_value() {
        assert!(appearance_from(None, None, None, Some("0")).reduce_motion);
        assert!(!appearance_from(None, None, None, Some("1")).reduce_motion);
        assert!(!appearance_from(None, None, None, None).reduce_motion);
    }

    #[test]
    fn the_session_reads_without_error() {
        let a = read_appearance();
        assert!((1.0..=2.25).contains(&a.text_scale));
        let h = HostEnv::capture(&["AMS_TEST_UNSET_VARIABLE"]).unwrap();
        assert!(h.home.contains(':'));
        assert!(h.appdata.starts_with(&h.home));
        assert!(h.vars.is_empty());
    }
}
