// SPDX-License-Identifier: GPL-3.0-only
//! Typed list of fixed actions accepted by `bluecosm-helper`.

/// Installed path of the privileged helper binary.
pub const HELPER_PATH: &str = "/usr/libexec/bluecosm/bluecosm-helper";

/// Every action that `bluecosm-helper` is allowed to run as root via `pkexec`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HelperAction {
    Status,
    Check,
    Rollback,
    RollbackAndPause,
    UpdatesOn,
    UpdatesOff,
    VirtualMachinesOn,
    VirtualMachinesOff,
    BluetoothOn,
}

impl HelperAction {
    pub const ALL: [Self; 9] = [
        Self::Status,
        Self::Check,
        Self::Rollback,
        Self::RollbackAndPause,
        Self::UpdatesOn,
        Self::UpdatesOff,
        Self::VirtualMachinesOn,
        Self::VirtualMachinesOff,
        Self::BluetoothOn,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Status => "status",
            Self::Check => "check",
            Self::Rollback => "rollback",
            Self::RollbackAndPause => "rollback-and-pause",
            Self::UpdatesOn => "updates-on",
            Self::UpdatesOff => "updates-off",
            Self::VirtualMachinesOn => "virtual-machines-on",
            Self::VirtualMachinesOff => "virtual-machines-off",
            Self::BluetoothOn => "bluetooth-on",
        }
    }

    pub fn from_arg(name: &str) -> Option<Self> {
        match name {
            "status" => Some(Self::Status),
            "check" => Some(Self::Check),
            "rollback" => Some(Self::Rollback),
            "rollback-and-pause" => Some(Self::RollbackAndPause),
            "updates-on" => Some(Self::UpdatesOn),
            "updates-off" => Some(Self::UpdatesOff),
            "virtual-machines-on" => Some(Self::VirtualMachinesOn),
            "virtual-machines-off" => Some(Self::VirtualMachinesOff),
            "bluetooth-on" => Some(Self::BluetoothOn),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::HelperAction;

    #[test]
    fn round_trips_every_action() {
        for action in HelperAction::ALL {
            assert_eq!(HelperAction::from_arg(action.as_str()), Some(action));
        }
    }

    #[test]
    fn refuses_unknown_actions() {
        for name in ["", "upgrade", "status ", "../bootc", "--help", "switch"] {
            assert_eq!(HelperAction::from_arg(name), None, "{name:?} was accepted");
        }
    }
}
