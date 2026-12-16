//! Domain layer: entities, identity rules, drift and compatibility classification, the operation
//! state machine and capability rows. Pure: no filesystem, process, network or clock access, and
//! no dependency on any other product crate.

/// Crate name, used by the layering and wiring checks.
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
