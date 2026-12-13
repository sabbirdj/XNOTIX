//! The setup program. It carries the widget and the phone app inside, and shares its look with the widget.
//! build.ps1 puts both files into the payload folder first.
//!
//!   --silent              install without a window, for this user. Doesn't ask about the firewall.
//!   --folder [path]       install here instead of in the usual place
//!   --desktop             with --silent: make a shortcut on the desktop
//!   --no-startup          with --silent: don't start with Windows

#![windows_subsystem = "windows"]
#![allow(dead_code)] // The widget uses the rest.

mod crypto;
mod firewall;
mod gfx;
mod glass;
mod install;
mod phone;
mod policy;
mod settings;
mod setup;
mod spot;
mod spring;
mod stage;
mod store;
mod win;

static PAYLOAD: install::Payload = install::Payload { exe: include_bytes!("../payload/PhoneNotify.exe"), apk: include_bytes!("../payload/Phone Notify.apk") };

fn main() {
    setup::takes_over(Some(&PAYLOAD));
}
