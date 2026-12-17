//! Reload guidance as data (introduction 3.3, FLOW-6): what the user does so a client sees a change
//! AMS wrote. The row of a client declares the `Reload` kind; this module turns the kinds of one
//! apply into the short list the review and the result show, strongest first, with the catalogue
//! text of `present::reload_label`. An unverified behaviour is never shown as "no action needed".

use ams_adapter_api::capability::Reload;

use crate::present::reload_label;

/// One line of guidance.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReloadGuidance {
    pub reload: Reload,
    /// The user has something to do (or the behaviour is not known).
    pub user_action: bool,
    /// The catalogue text, with no path and no client file content.
    pub text: &'static str,
}

/// How demanding a kind is: a client that must restart is more than one that needs a new session.
const fn rank(r: Reload) -> u8 {
    match r {
        Reload::None => 0,
        Reload::Automatic => 1,
        Reload::NewSession => 2,
        Reload::ReloadWindow => 3,
        Reload::RestartClient => 4,
        Reload::Unknown => 5,
    }
}

/// The guidance of one kind.
pub fn guidance(r: Reload) -> ReloadGuidance {
    ReloadGuidance {
        reload: r,
        user_action: !matches!(r, Reload::None | Reload::Automatic),
        text: reload_label(r),
    }
}

/// The guidance of every kind of one apply: each kind once, strongest first. `Unknown` comes first
/// because it is the one the user cannot rely on.
pub fn guidance_for(reloads: &[Reload]) -> Vec<ReloadGuidance> {
    let mut kinds: Vec<Reload> = reloads.to_vec();
    kinds.sort_by_key(|r| std::cmp::Reverse(rank(*r)));
    kinds.dedup();
    kinds.into_iter().map(guidance).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_none_and_automatic_need_no_action() {
        for r in [
            Reload::None,
            Reload::Automatic,
            Reload::NewSession,
            Reload::ReloadWindow,
            Reload::RestartClient,
            Reload::Unknown,
        ] {
            let g = guidance(r);
            assert_eq!(
                g.user_action,
                !matches!(r, Reload::None | Reload::Automatic),
                "{r:?}"
            );
            assert!(!g.text.is_empty());
        }
    }

    #[test]
    fn a_list_has_each_kind_once_strongest_first() {
        let g = guidance_for(&[
            Reload::Automatic,
            Reload::RestartClient,
            Reload::Automatic,
            Reload::NewSession,
            Reload::Unknown,
            Reload::RestartClient,
        ]);
        let kinds: Vec<_> = g.iter().map(|x| x.reload).collect();
        assert_eq!(
            kinds,
            vec![
                Reload::Unknown,
                Reload::RestartClient,
                Reload::NewSession,
                Reload::Automatic
            ]
        );
        assert!(guidance_for(&[]).is_empty());
    }
}
