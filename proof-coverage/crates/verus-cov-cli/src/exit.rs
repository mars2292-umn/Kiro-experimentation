//! The Exit_Status of a run and its exit code (Requirement 1.7).
//!
//! This is the one place the codes are defined. The user documentation lists
//! the same table:
//!
//! | Exit_Status               | Code |
//! |---------------------------|------|
//! | Success                   | 0    |
//! | Verification_Failure      | 1    |
//! | Usage_Error               | 2    |
//! | Verus_Error               | 3    |
//! | Unsupported_Configuration | 4    |
//! | Report_Write_Failure      | 5    |
//! | Internal_Error            | 6    |

/// The outcome category of a CLI run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ExitStatus {
    /// Verus verified the Target_Crate and the complete Coverage_Report was
    /// written and summarized (Requirement 1.6).
    Success,
    /// Verus reported Failed_Obligations and no other error (Requirement 2.1).
    VerificationFailure,
    /// A Verus_Cov_Option was invalid (Requirement 1.4).
    UsageError,
    /// Verus could not be started, rejected its arguments, or ended with an
    /// error other than a verification failure (Requirements 1.5, 1.12).
    VerusError,
    /// An unsupported or undeterminable Verus or Z3 version, or an
    /// unsupported Verus argument (Requirement 20).
    UnsupportedConfiguration,
    /// The Coverage_Report could not be written (Requirement 1.9).
    ReportWriteFailure,
    /// An error no other status covers (Requirement 1.10).
    InternalError,
}

impl ExitStatus {
    /// Every Exit_Status, in code order.
    pub const ALL: [ExitStatus; 7] = [
        ExitStatus::Success,
        ExitStatus::VerificationFailure,
        ExitStatus::UsageError,
        ExitStatus::VerusError,
        ExitStatus::UnsupportedConfiguration,
        ExitStatus::ReportWriteFailure,
        ExitStatus::InternalError,
    ];

    /// The process exit code: 0 for Success, a distinct code from 1 to 125
    /// for every other status (Requirement 1.7).
    pub const fn code(self) -> i32 {
        match self {
            ExitStatus::Success => 0,
            ExitStatus::VerificationFailure => 1,
            ExitStatus::UsageError => 2,
            ExitStatus::VerusError => 3,
            ExitStatus::UnsupportedConfiguration => 4,
            ExitStatus::ReportWriteFailure => 5,
            ExitStatus::InternalError => 6,
        }
    }

    /// The status with the given exit code, if any.
    pub fn from_code(code: i32) -> Option<ExitStatus> {
        ExitStatus::ALL.into_iter().find(|s| s.code() == code)
    }
}

impl From<ExitStatus> for std::process::ExitCode {
    fn from(status: ExitStatus) -> Self {
        // Every code is in 0..=6, so the conversion to u8 is exact.
        std::process::ExitCode::from(status.code() as u8)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_matches_the_design() {
        let codes: Vec<i32> = ExitStatus::ALL.iter().map(|s| s.code()).collect();
        assert_eq!(codes, [0, 1, 2, 3, 4, 5, 6]);
        for s in ExitStatus::ALL {
            assert_eq!(ExitStatus::from_code(s.code()), Some(s));
        }
        assert_eq!(ExitStatus::from_code(7), None);
    }
}
