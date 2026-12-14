//! Gives both programs their icon, version and manifest. Writes the resource file itself, so no resource
//! compiler is needed.

use std::path::Path;

const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <dependency><dependentAssembly>
    <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/>
  </dependentAssembly></dependency>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1"><application>
    <supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/>
  </application></compatibility>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges>
    <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
  </requestedPrivileges></security></trustInfo>
</assembly>"#;

const ICON: u16 = 3;
const ICON_GROUP: u16 = 14;
const VERSION: u16 = 16;
const MANIFEST_KIND: u16 = 24;

fn resource(out: &mut Vec<u8>, kind: u16, name: u16, data: &[u8]) {
    out.extend((data.len() as u32).to_le_bytes());
    out.extend(32u32.to_le_bytes());
    for id in [kind, name] {
        out.extend(0xFFFFu16.to_le_bytes());
        out.extend(id.to_le_bytes());
    }
    out.extend([0; 4]); // Data version
    out.extend(0x1030u16.to_le_bytes());
    out.extend(0x0409u16.to_le_bytes());
    out.extend([0; 8]); // Version and characteristics
    out.extend(data);
    out.resize(out.len().next_multiple_of(4), 0);
}

/// A part of the version resource. Its length includes the parts inside it.
fn block(name: &str, value: &[u8], is_text: bool, inside: &[Vec<u8>]) -> Vec<u8> {
    let length = if is_text { value.len() / 2 } else { value.len() };
    let mut out = vec![0, 0];
    out.extend((length as u16).to_le_bytes());
    out.extend((is_text as u16).to_le_bytes());
    out.extend(wide(name));
    out.resize(out.len().next_multiple_of(4), 0);
    out.extend(value);
    for part in inside {
        out.resize(out.len().next_multiple_of(4), 0);
        out.extend(part);
    }
    let size = (out.len() as u16).to_le_bytes();
    out[..2].copy_from_slice(&size);
    out
}

fn wide(text: &str) -> Vec<u8> {
    text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect()
}

fn version(text: &str, description: &str, program: &str) -> Vec<u8> {
    let mut parts = text.split('.').map(|p| p.parse::<u32>().unwrap_or(0));
    let mut next = || parts.next().unwrap_or(0);
    let (high, low) = (next() << 16 | next(), next() << 16);
    let fixed: Vec<u8> = [0xFEEF04BD, 0x10000, high, low, high, low, 0x3F, 0, 0x40004, 1, 0, 0, 0].into_iter().flat_map(u32::to_le_bytes).collect();
    let strings = [
        ("FileDescription", description),
        ("ProductName", "XNOTIX"),
        ("CompanyName", "The XNOTIX contributors"),
        ("LegalCopyright", "Copyright (c) 2026 The XNOTIX contributors. MIT License."),
        ("FileVersion", text),
        ("ProductVersion", text),
        ("InternalName", program),
        ("OriginalFilename", &format!("{program}.exe")),
    ];
    let strings: Vec<_> = strings.iter().map(|(name, value)| block(name, &wide(value), true, &[])).collect();
    let table = block("040904B0", &[], true, &strings);
    let translation: Vec<u8> = [0x0409u16, 0x04B0].into_iter().flat_map(u16::to_le_bytes).collect();
    let inside = [block("StringFileInfo", &[], true, &[table]), block("VarFileInfo", &[], true, &[block("Translation", &translation, false, &[])])];
    block("VS_VERSION_INFO", &fixed, false, &inside)
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/app.ico");
    write("XNOTIX", "XNOTIX");
    write("XNOTIX-Setup", "XNOTIX Setup");
}

fn write(program: &str, description: &str) {
    let icon = std::fs::read("assets/app.ico").expect("the icon is missing");

    // The format starts with an empty resource.
    let mut out: Vec<u8> = [0u32, 32, 0xFFFF, 0xFFFF, 0, 0, 0, 0].into_iter().flat_map(u32::to_le_bytes).collect();
    let mut group = icon[..6].to_vec();
    let count = u16::from_le_bytes([icon[4], icon[5]]) as usize;
    for i in 0..count {
        let entry = &icon[6 + 16 * i..22 + 16 * i];
        let number = |at: usize| u32::from_le_bytes(entry[at..at + 4].try_into().unwrap()) as usize;
        let id = i as u16 + 1;
        resource(&mut out, ICON, id, &icon[number(12)..number(12) + number(8)]);
        group.extend(&entry[..12]);
        group.extend(id.to_le_bytes());
    }
    resource(&mut out, ICON_GROUP, 1, &group);
    resource(&mut out, VERSION, 1, &version(&std::env::var("CARGO_PKG_VERSION").unwrap(), description, program));
    resource(&mut out, MANIFEST_KIND, 1, MANIFEST.as_bytes());

    let path = Path::new(&std::env::var("OUT_DIR").unwrap()).join(format!("{program}.res"));
    std::fs::write(&path, out).expect("can't write the resource file");
    println!("cargo:rustc-link-arg-bin={program}={}", path.display());
}
