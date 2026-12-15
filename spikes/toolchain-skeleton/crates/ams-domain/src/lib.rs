//! ams-domain (SPK-2 skeleton placeholder).

/// Crate name, used by the layering proof.
pub const NAME: &str = "ams-domain";

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    #[test]
    fn name_is_stable() {
        assert_eq!(super::NAME, "ams-domain");
    }

    #[test]
    fn name_snapshot() {
        insta::assert_snapshot!(super::NAME);
    }

    proptest! {
        #[test]
        fn add_commutes(a in 0u32..1000, b in 0u32..1000) {
            prop_assert_eq!(a + b, b + a);
        }
    }
}
