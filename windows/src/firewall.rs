//! Lets the phone through Windows Firewall. Only an administrator can change it, so a second copy of
//! the program does just that, after Windows has asked the user.

use crate::old_name::OldPlaces;
use crate::phone::DEFAULT_PORT;
use crate::win::{is_same, wide};
use std::path::Path;
use windows::Win32::Foundation::*;
use windows::Win32::NetworkManagement::WindowsFirewall::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Ole::IEnumVARIANT;
use windows::Win32::System::Threading::*;
use windows::Win32::System::Variant::{VARIANT, VariantClear};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;
use windows::core::{BSTR, Interface, PCWSTR, Result, w};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Answer {
    Changed,
    /// The user didn't allow it.
    Declined,
    Failed,
}

/// Every rule for this program, including those Windows made when it asked about the network.
fn rules_for(all: &INetFwRules, exe: &Path) -> Result<Vec<INetFwRule>> {
    // Most rules are for other programs, and the name alone says so.
    let file = exe.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
    let wanted = |path: String| path.to_lowercase().ends_with(&file) && is_same(Path::new(&path), exe);
    let mut found = vec![];
    unsafe {
        let list: IEnumVARIANT = all._NewEnum()?.cast()?;
        loop {
            let (mut item, mut count) = ([VARIANT::default()], 0);
            if list.Next(&mut item, &mut count).is_err() || count == 0 {
                return Ok(found);
            }
            let rule = item[0].Anonymous.Anonymous.Anonymous.pdispVal.as_ref().and_then(|r| r.cast::<INetFwRule>().ok());
            let _ = VariantClear(&mut item[0]);
            let Some(rule) = rule else { continue };
            if rule.ApplicationName().is_ok_and(|name| wanted(String::from_utf16_lossy(&name))) {
                found.push(rule);
            }
        }
    }
}

fn policy() -> Result<INetFwPolicy2> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        CoCreateInstance(&NetFwPolicy2, None, CLSCTX_INPROC_SERVER)
    }
}

pub fn has_rules(exe: &Path) -> bool {
    policy().and_then(|p| rules_for(&unsafe { p.Rules() }?, exe)).is_ok_and(|rules| !rules.is_empty())
}

/// Whether the phone can reach this program already.
pub fn is_allowed(exe: &Path) -> bool {
    let Ok(rules) = policy().and_then(|p| rules_for(&unsafe { p.Rules() }?, exe)) else { return false };
    let active = |action: NET_FW_ACTION| {
        rules.iter().any(|rule| unsafe {
            rule.Enabled().is_ok_and(|on| on.as_bool()) && rule.Direction() == Ok(NET_FW_RULE_DIR_IN) && rule.Action() == Ok(action)
        })
    };
    // Windows makes blocking rules when its question is closed, and those always win.
    active(NET_FW_ACTION_ALLOW) && !active(NET_FW_ACTION_BLOCK)
}

/// Only our port, and only for devices in the same network.
fn new_rule(exe: &Path, protocol: NET_FW_IP_PROTOCOL) -> Result<INetFwRule> {
    unsafe {
        let rule: INetFwRule = CoCreateInstance(&NetFwRule, None, CLSCTX_INPROC_SERVER)?;
        rule.SetName(&BSTR::from("XNOTIX"))?;
        rule.SetDescription(&BSTR::from("Lets your phone send its notifications to the XNOTIX widget."))?;
        rule.SetApplicationName(&BSTR::from(exe.to_string_lossy().as_ref()))?;
        rule.SetProtocol(protocol.0)?;
        rule.SetLocalPorts(&BSTR::from(DEFAULT_PORT.to_string()))?;
        rule.SetRemoteAddresses(&BSTR::from("LocalSubnet"))?;
        rule.SetDirection(NET_FW_RULE_DIR_IN)?;
        // Windows calls most home networks "public" until the user changes that.
        rule.SetProfiles(NET_FW_PROFILE2_ALL.0)?;
        rule.SetAction(NET_FW_ACTION_ALLOW)?;
        rule.SetEnabled(VARIANT_TRUE)?;
        Ok(rule)
    }
}

/// Needs administrator rights.
fn change(exe: &Path, allow: bool) -> Result<()> {
    unsafe {
        let all = policy()?.Rules()?;
        let mut unneeded = rules_for(&all, exe)?;
        // The widget had another name once. Its rules go when the new one comes.
        if let Some(old) = OldPlaces::new(None).exe().filter(|_| allow) {
            unneeded.extend(rules_for(&all, &old)?);
        }
        for (index, rule) in unneeded.iter().enumerate() {
            // Rules can only be removed by name, and other programs' rules may have the same one.
            let name = BSTR::from(format!("XNOTIX, to remove {} {index}", GetCurrentProcessId()));
            rule.SetName(&name)?;
            all.Remove(&name)?;
        }
        if allow {
            for protocol in [NET_FW_IP_PROTOCOL_TCP, NET_FW_IP_PROTOCOL_UDP] {
                all.Add(&new_rule(exe, protocol)?)?;
            }
        }
        Ok(())
    }
}

/// What the second copy of the program does. Returns its exit code.
pub fn helper(what: &str, exe: &Path) -> i32 {
    // It runs as administrator, so it never touches another program's rules.
    if exe.file_name().is_none_or(|name| !name.eq_ignore_ascii_case(crate::install::EXE)) {
        return 2;
    }
    if change(exe, what == "allow").is_ok() { 0 } else { 1 }
}

/// Starts the second copy from `program` and waits for it. Windows asks the user first.
pub fn ask(owner: HWND, program: &Path, allow: bool, exe: &Path) -> Answer {
    let file = wide(&program.to_string_lossy());
    let parameters = wide(&format!("--firewall {} \"{}\"", if allow { "allow" } else { "forget" }, exe.display()));
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let mut info = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
            hwnd: owner,
            lpVerb: w!("runas"),
            lpFile: PCWSTR(file.as_ptr()),
            lpParameters: PCWSTR(parameters.as_ptr()),
            nShow: SW_HIDE.0,
            ..Default::default()
        };
        if ShellExecuteExW(&mut info).is_err() {
            return if GetLastError() == ERROR_CANCELLED { Answer::Declined } else { Answer::Failed };
        }
        let mut code = 1;
        WaitForSingleObject(info.hProcess, 60_000);
        let _ = GetExitCodeProcess(info.hProcess, &mut code);
        let _ = CloseHandle(info.hProcess);
        if code == 0 { Answer::Changed } else { Answer::Failed }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reading works without administrator rights. Nothing is changed here.
    #[test]
    fn reads_rules_and_fills_one_in() {
        let nobody = Path::new(r"C:\Nobody\XNOTIX.exe");
        assert!(!is_allowed(nobody) && !has_rules(nobody));
        let all = unsafe { policy().unwrap().Rules() }.unwrap();
        assert!(unsafe { all.Count() }.unwrap() > 10);

        for protocol in [NET_FW_IP_PROTOCOL_TCP, NET_FW_IP_PROTOCOL_UDP] {
            let rule = new_rule(nobody, protocol).unwrap();
            unsafe {
                assert_eq!(rule.LocalPorts().unwrap(), "45871");
                assert_eq!(rule.RemoteAddresses().unwrap(), "LocalSubnet");
                assert_eq!(rule.ApplicationName().unwrap(), nobody.to_str().unwrap());
            }
        }
    }

    #[test]
    fn helper_refuses_other_programs() {
        assert_eq!(helper("allow", Path::new(r"C:\Windows\explorer.exe")), 2);
    }
}
