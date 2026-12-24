// Embed the assistant's portrait as a native Windows icon.
use std::{env, fs, path::PathBuf};
fn record(dst: &mut Vec<u8>, ty: u16, id: u16, body: &[u8]) {
    dst.extend_from_slice(&(body.len() as u32).to_le_bytes());
    dst.extend_from_slice(&32u32.to_le_bytes());
    for v in [
        65535,
        ty,
        65535,
        id,
        0,
        0,
        if ty == 0 { 0 } else { 0x1030 },
        0,
        0,
        0,
        0,
        0,
    ] {
        dst.extend_from_slice(&v.to_le_bytes())
    }
    dst.extend_from_slice(body);
    while dst.len() % 4 != 0 {
        dst.push(0);
    }
}
fn main() {
    let snapshot = "output/catalog/bootstrap.json";
    println!("cargo:rerun-if-changed={snapshot}");
    let file = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("bootstrap.json");
    let data = fs::read(snapshot).unwrap_or_default();
    assert!(data.len() < 65536);
    fs::write(file, data).unwrap();
    println!("cargo:rerun-if-changed=LICENSE");
    println!("cargo:rerun-if-changed=vendor/LICENSE");
    println!("cargo:rerun-if-changed=assets/abu-icon.png");
    println!("cargo:rerun-if-env-changed=ABU_RELEASE_VERSION");
    println!("cargo:rerun-if-env-changed=ABU_PUBLIC_REPO");
    if let Ok(repo) = env::var("ABU_PUBLIC_REPO") {
        assert!(
            repo.split('/').count() == 2
                && repo.split('/').all(|p| {
                    !p.is_empty()
                        && !p.starts_with('.')
                        && p.bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
                }),
            "ABU_PUBLIC_REPO must be a public owner/repo"
        );
        println!("cargo:rustc-env=ABU_BUILD_CHANNEL=public:{repo}");
    } else {
        println!("cargo:rustc-env=ABU_BUILD_CHANNEL=official");
    }
    let v =
        env::var("ABU_RELEASE_VERSION").unwrap_or_else(|_| env::var("CARGO_PKG_VERSION").unwrap());
    assert!(
        v.split('.').count() == 3
            && v.split('.')
                .all(|s| !s.is_empty() && s.len() <= 6 && s.bytes().all(|n| n.is_ascii_digit()))
    );
    println!("cargo:rustc-env=ABU_VERSION={v}");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let image = fs::read("assets/abu-icon.png").unwrap();
    assert_eq!(&image[16..24], &[0, 0, 0, 192, 0, 0, 0, 192]);
    let mut group = vec![0, 0, 1, 0, 1, 0, 192, 192, 0, 0, 1, 0, 32, 0];
    group.extend_from_slice(&(image.len() as u32).to_le_bytes());
    group.extend([1, 0]);
    let mut res = Vec::new();
    record(&mut res, 0, 0, &[]);
    record(&mut res, 3, 1, &image);
    record(&mut res, 14, 1, &group);
    let manifest = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
<assemblyIdentity type="win32" name="Abu.Assistant" version="1.0.0.0" processorArchitecture="*"/>
<dependency><dependentAssembly><assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/></dependentAssembly></dependency>
<trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges><requestedExecutionLevel level="asInvoker" uiAccess="false"/></requestedPrivileges></security></trustInfo>
<compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1"><application><supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/></application></compatibility>
</assembly>"#;
    record(&mut res, 24, 1, manifest);
    record(&mut res, 10, 101, include_bytes!("LICENSE"));
    record(&mut res, 10, 102, include_bytes!("vendor/LICENSE"));
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg=/MANIFEST:NO");
    }
    let path = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("Abu.res");
    fs::write(&path, res).unwrap();
    println!("cargo:rustc-link-arg={}", path.display());
}
