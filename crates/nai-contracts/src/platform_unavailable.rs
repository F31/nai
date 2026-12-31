//! Closed set of reason codes for explicit-unavailable platform entries.
//!
//! The platform capability matrix (`schemas/platform-matrix/platforms.json`)
//! registers these codes; `scripts/platform/matrix.mjs` derives the legal set
//! from [`UnavailableReason::label`] below rather than keeping a second copy of
//! the spellings. This was formerly `nai-plugin-sdk::connector`, retired
//! together with the plugin SDK.

/// §9.4 / §17.2: why a connector is not available. A **closed** set: an open
/// string would make "why not" free text that no test or gate can tell apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum UnavailableReason {
    /// §9.4: the official interface has not been verified yet.
    NoOfficialInterface,
    /// §9.3 / §13.1: the platform has not confirmed the digital-host use.
    PlatformAdmissionPending,
    /// The connector is not ported to this target OS.
    NotPortedToTargetOs,
    /// The account credentials the platform requires are absent.
    CredentialAbsent,
    /// Only a debug-build companion exists; that is not a live authorisation.
    DebugBuildOnly,
}

impl UnavailableReason {
    pub const ALL: [UnavailableReason; 5] = [
        UnavailableReason::NoOfficialInterface,
        UnavailableReason::PlatformAdmissionPending,
        UnavailableReason::NotPortedToTargetOs,
        UnavailableReason::CredentialAbsent,
        UnavailableReason::DebugBuildOnly,
    ];

    pub fn label(self) -> &'static str {
        match self {
            UnavailableReason::NoOfficialInterface => "no_official_interface",
            UnavailableReason::PlatformAdmissionPending => "platform_admission_pending",
            UnavailableReason::NotPortedToTargetOs => "not_ported_to_target_os",
            UnavailableReason::CredentialAbsent => "credential_absent",
            UnavailableReason::DebugBuildOnly => "debug_build_only",
        }
    }
}
