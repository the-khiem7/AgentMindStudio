//! Exit codes of the `ams` process. They are part of the contract: the second start of
//! single instance reports its result through them, and scripts may read them.

use std::process::ExitCode;

/// Why the process ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Exit {
    /// Normal end, `--version`, `--help`, or a second start that handed its arguments to the
    /// running instance.
    Ok,
    /// The application could not start or the user interface ended with an error.
    Failure,
    /// The command line is not valid.
    Usage,
    /// Another instance holds the name but its pipe did not appear within 3 s (AMS-D69).
    InstanceNoResponse,
    /// The other instance received the arguments but did not answer `OK`.
    InstanceNoAck,
    /// The arguments could not be handed to the running instance (too large or a pipe error).
    InstanceForwardFailed,
    /// The process runs elevated, which AMS refuses (AMS-Q4).
    Elevated,
    /// The user interface panicked; the panic was logged and the shutdown path ran.
    Panicked,
}

impl Exit {
    /// The process exit code.
    pub fn code(self) -> u8 {
        match self {
            Exit::Ok => 0,
            Exit::Failure => 1,
            Exit::Usage => 2,
            Exit::InstanceNoResponse => 3,
            Exit::InstanceNoAck => 4,
            Exit::InstanceForwardFailed => 5,
            Exit::Elevated => 6,
            Exit::Panicked => 101,
        }
    }
}

impl From<Exit> for ExitCode {
    fn from(e: Exit) -> ExitCode {
        ExitCode::from(e.code())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_distinct_and_stable() {
        let all = [
            (Exit::Ok, 0),
            (Exit::Failure, 1),
            (Exit::Usage, 2),
            (Exit::InstanceNoResponse, 3),
            (Exit::InstanceNoAck, 4),
            (Exit::InstanceForwardFailed, 5),
            (Exit::Elevated, 6),
            (Exit::Panicked, 101),
        ];
        for (e, c) in all {
            assert_eq!(e.code(), c);
        }
        let mut codes: Vec<u8> = all.iter().map(|(e, _)| e.code()).collect();
        codes.sort_unstable();
        codes.dedup();
        assert_eq!(codes.len(), all.len());
    }
}
