//! Write authority for read-only mode (INV-16, AMS-D36): a value that only the mode switch can
//! create, after the user's confirmation. The write-capable roots and the `ModeGate` take it.

/// Created only by the mode switch after the user's confirmation.
#[derive(Debug)]
pub struct WriteAuthority(());

/// The one place that mints a [`WriteAuthority`].
#[derive(Debug)]
pub struct ModeSwitch;

impl ModeSwitch {
    /// Stand-in for "the user confirmed that writing is allowed".
    pub fn grant_write_after_confirmation() -> WriteAuthority {
        WriteAuthority(())
    }
}
