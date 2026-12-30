// SPDX-License-Identifier: GPL-3.0-only
//! Runs a fixed list of system actions as root, for Bluecosm's desktop.
//!
//! Callers start it through pkexec. The polkit policy in system/ decides which of
//! these actions need a password. Anything that isn't on the list is refused.

#![forbid(unsafe_code)]

use std::os::unix::process::CommandExt;
use std::process::{Command, ExitCode};

use bluecosm_helpers::action::HelperAction;

const BOOTC: &str = "/usr/bin/bootc";
const SYSTEMCTL: &str = "/usr/bin/systemctl";

/// All that libvirt needs to run virtual machines. Their sockets come along by themselves.
const VIRTUAL_MACHINES_ON: &[&str] = &[
    "enable",
    "--now",
    "virtqemud.service",
    "virtnetworkd.service",
    "virtstoraged.service",
    "virtnodedevd.service",
    "virtnwfilterd.service",
    "virtsecretd.service",
    "virtinterfaced.service",
];
/// The sockets have to be named here, because they would start the services again.
const VIRTUAL_MACHINES_OFF: &[&str] = &[
    "disable",
    "--now",
    "virtqemud.service",
    "virtqemud.socket",
    "virtqemud-ro.socket",
    "virtqemud-admin.socket",
    "virtnetworkd.service",
    "virtnetworkd.socket",
    "virtnetworkd-ro.socket",
    "virtnetworkd-admin.socket",
    "virtstoraged.service",
    "virtstoraged.socket",
    "virtstoraged-ro.socket",
    "virtstoraged-admin.socket",
    "virtnodedevd.service",
    "virtnodedevd.socket",
    "virtnodedevd-ro.socket",
    "virtnodedevd-admin.socket",
    "virtnwfilterd.service",
    "virtnwfilterd.socket",
    "virtnwfilterd-ro.socket",
    "virtnwfilterd-admin.socket",
    "virtsecretd.service",
    "virtsecretd.socket",
    "virtsecretd-ro.socket",
    "virtsecretd-admin.socket",
    "virtinterfaced.service",
    "virtinterfaced.socket",
    "virtinterfaced-ro.socket",
    "virtinterfaced-admin.socket",
    "virtlogd.service",
    "virtlogd.socket",
    "virtlogd-admin.socket",
    "virtlockd.service",
    "virtlockd.socket",
    "virtlockd-admin.socket",
];

fn command_for(action: HelperAction) -> (&'static str, &'static [&'static str]) {
    match action {
        HelperAction::Status => (BOOTC, &["status", "--format=json", "--format-version=1"]),
        HelperAction::Check => (BOOTC, &["upgrade", "--check"]),
        HelperAction::Rollback => (BOOTC, &["rollback"]),
        HelperAction::UpdatesOn => (SYSTEMCTL, &["enable", "--now", "uupd.timer"]),
        HelperAction::UpdatesOff => (SYSTEMCTL, &["disable", "--now", "uupd.timer"]),
        HelperAction::VirtualMachinesOn => (SYSTEMCTL, VIRTUAL_MACHINES_ON),
        HelperAction::VirtualMachinesOff => (SYSTEMCTL, VIRTUAL_MACHINES_OFF),
        HelperAction::BluetoothOn => (SYSTEMCTL, &["enable", "--now", "bluetooth.service"]),
    }
}

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let [name] = args.as_slice() else {
        eprintln!("bluecosm-helper takes one action");
        return ExitCode::from(2);
    };
    let Some(action) = HelperAction::from_arg(name) else {
        eprintln!("bluecosm-helper doesn't know the action {name:?}");
        return ExitCode::from(2);
    };
    let (program, arguments) = command_for(action);
    // Only returns when the program could not be started
    let error = Command::new(program).args(arguments).exec();
    eprintln!("{program}: {error}");
    ExitCode::FAILURE
}

#[cfg(test)]
mod tests {
    use super::{HelperAction, VIRTUAL_MACHINES_OFF, VIRTUAL_MACHINES_ON, command_for};

    #[test]
    fn refuses_anything_else() {
        for name in ["", "upgrade", "status ", "../bootc", "--help", "switch"] {
            assert!(
                HelperAction::from_arg(name).is_none(),
                "{name:?} was accepted"
            );
        }
        assert!(HelperAction::from_arg("rollback").is_some());
    }

    #[test]
    fn handles_every_action() {
        for action in HelperAction::ALL {
            let (program, args) = command_for(action);
            assert!(!program.is_empty());
            assert!(!args.is_empty());
        }
    }

    #[test]
    fn switches_off_all_it_switches_on() {
        for service in &VIRTUAL_MACHINES_ON[2..] {
            let socket = service.replace(".service", ".socket");
            assert!(VIRTUAL_MACHINES_OFF.contains(service));
            assert!(VIRTUAL_MACHINES_OFF.contains(&socket.as_str()));
        }
    }
}
