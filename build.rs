//! Script de build.
//!
//! - A cada `cargo build --release` incrementa o número de build e grava a
//!   data/hora em `build_info.txt` (formato: `numero;dd/mm/aaaa hh:mm`).
//! - Builds de debug / `cargo check` só reaproveitam o valor atual (não
//!   incrementam), para não recompilar à toa no editor.
//! - Exporta `APP_BUILD_NUMBER` e `APP_BUILD_DATE` para o código (`env!`) e,
//!   no Windows, grava versão/data nas Propriedades do .exe.

use std::fs;

const BUILD_INFO_FILE: &str = "build_info.txt";

fn read_build_info() -> (u32, String) {
    let Ok(text) = fs::read_to_string(BUILD_INFO_FILE) else {
        return (0, String::new());
    };
    let mut parts = text.trim().splitn(2, ';');
    let number = parts
        .next()
        .and_then(|n| n.trim().parse().ok())
        .unwrap_or(0);
    let date = parts.next().unwrap_or("").trim().to_string();
    (number, date)
}

fn now_local() -> String {
    chrono::Local::now().format("%d/%m/%Y %H:%M").to_string()
}

fn main() {
    println!("cargo::rerun-if-changed=assets/icon.ico");
    println!("cargo::rerun-if-changed=assets/icon.png");
    // Arquivo que nunca existe: força o script a rodar em todo build,
    // para que cada `cargo build --release` gere um número novo.
    println!("cargo::rerun-if-changed=.force-build-script-rerun");

    let is_release = std::env::var("PROFILE").as_deref() == Ok("release");
    let (mut number, mut date) = read_build_info();

    if is_release || number == 0 {
        number += 1;
        date = now_local();
        let _ = fs::write(BUILD_INFO_FILE, format!("{number};{date}\n"));
    }
    if date.is_empty() {
        date = now_local();
    }

    println!("cargo::rustc-env=APP_BUILD_NUMBER={number}");
    println!("cargo::rustc-env=APP_BUILD_DATE={date}");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let version = std::env::var("CARGO_PKG_VERSION").unwrap_or_default();
        let mut nums = version.split('.').map(|p| p.parse::<u64>().unwrap_or(0));
        let (major, minor, patch) = (
            nums.next().unwrap_or(0),
            nums.next().unwrap_or(0),
            nums.next().unwrap_or(0),
        );
        let packed = (major << 48) | (minor << 32) | (patch << 16) | (u64::from(number) & 0xFFFF);
        let full_version = format!("{version}.{number}");

        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico")
            .set_version_info(winresource::VersionInfo::FILEVERSION, packed)
            .set_version_info(winresource::VersionInfo::PRODUCTVERSION, packed)
            .set("FileVersion", &full_version)
            .set("ProductVersion", &full_version)
            .set("ProductName", "Find Text In Files")
            .set("FileDescription", "Find Text In Files - Rust Edition")
            .set("CompanyName", "Germano Helmute Schreiber")
            .set("LegalCopyright", "Germano Helmute Schreiber")
            .set("Comments", &format!("Build {number} - {date}"));
        res.compile()
            .expect("Falha ao embutir ícone/versão no executável Windows");
    }
}
