use std::{env, fs, path::PathBuf, process::Command};
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=Cargo.toml");
    println!("cargo:rerun-if-changed=src/webm_codec.c");
    println!("cargo:rerun-if-changed=vcpkg.json");
    println!("cargo:rerun-if-env-changed=PULSO_VCPKG");
    let root = env::var_os("PULSO_VCPKG")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("target/vcpkg_installed/x64-windows-static-md"));
    let libs = root
        .join("lib")
        .canonicalize()
        .expect("Instale as dependências do vcpkg conforme docs/GUIA.md");
    cc::Build::new()
        .file("src/webm_codec.c")
        .include(root.join("include"))
        .flag_if_supported("/std:c11")
        .compile("pulso_webm");
    println!("cargo:rustc-link-search=native={}", libs.display());
    for name in ["vpx", "vorbis", "ogg"] {
        println!(
            "cargo:rerun-if-changed={}",
            libs.join(format!("{name}.lib")).display()
        );
        println!("cargo:rustc-link-lib=static={name}");
    }
    let version = env!("CARGO_PKG_VERSION");
    let numbers = concat!(
        env!("CARGO_PKG_VERSION_MAJOR"),
        ",",
        env!("CARGO_PKG_VERSION_MINOR"),
        ",",
        env!("CARGO_PKG_VERSION_PATCH"),
        ",0"
    );
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    println!("cargo:rerun-if-changed=NOTICE");
    fs::copy("NOTICE", out.join("NOTICE")).unwrap();
    let mut bytes = vec![0, 0, 1, 0, 1, 0, 64, 64, 0, 0, 1, 0, 32, 0];
    for n in [
        40u32 + 64 * 64 * 4 + 512,
        22,
        40,
        64,
        128,
        0x00200001,
        0,
        64 * 64 * 4,
        0,
        0,
        0,
        0,
    ] {
        bytes.extend(n.to_le_bytes())
    }
    for y in 0..64_i32 {
        for x in 0..64_i32 {
            let dx = ((x - 32).abs() - 17).max(0);
            let dy = ((y - 32).abs() - 17).max(0);
            let pulse = [6, 14, 21, 11, 5].iter().enumerate().any(|(i, h)| {
                let a = x - 12 - (i as i32) * 10;
                let b = ((y - 32).abs() - h).max(0);
                a * a + b * b <= 11
            });
            let color = if dx * dx + dy * dy > 221 {
                0u32
            } else if pulse {
                0xff112725
            } else {
                0xff69e5c1
            };
            bytes.extend(color.to_le_bytes());
        }
    }
    bytes.extend([0; 512]);
    fs::write(out.join("pulso.ico"), bytes).unwrap();
    fs::write(
        out.join("pulso.rc"),
        r#"1 ICON "pulso.ico"
2 RCDATA "NOTICE"
1 VERSIONINFO
FILEVERSION VERSION_NUMBERS
PRODUCTVERSION VERSION_NUMBERS
FILEOS 0x40004
FILETYPE 1
BEGIN
 BLOCK "StringFileInfo"
 BEGIN
  BLOCK "041604b0"
  BEGIN
   VALUE "ProductName", "Pulso"
   VALUE "FileDescription", "Pulso - Player de musica, video e Blu-ray"
   VALUE "FileVersion", "VERSION_STRING"
   VALUE "ProductVersion", "VERSION_STRING"
  END
 END
 BLOCK "VarFileInfo"
 BEGIN
  VALUE "Translation", 0x416, 1200
 END
END"#
            .replace("VERSION_NUMBERS", numbers)
            .replace("VERSION_STRING", version),
    )
    .unwrap();
    let kit = PathBuf::from(env::var_os("ProgramFiles(x86)").unwrap_or_default())
        .join("Windows Kits/10/bin");
    let rc = fs::read_dir(kit)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path().join("x64/rc.exe"))
        .filter(|p| p.is_file())
        .max()
        .unwrap_or_else(|| "rc.exe".into());
    if Command::new(rc)
        .current_dir(&out)
        .args(["/nologo", "pulso.rc"])
        .status()
        .is_ok_and(|s| s.success())
    {
        println!("cargo:rustc-link-arg={}", out.join("pulso.res").display());
    } else {
        println!("cargo:warning=Windows SDK rc.exe indisponivel, compilando sem icone")
    }
}
