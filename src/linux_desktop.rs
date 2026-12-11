use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn xdg_data_dir() -> Option<PathBuf> {
    std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local").join("share")))
}

fn escape_desktop_exec_arg(path: &Path) -> String {
    let raw = path.to_string_lossy();
    let mut escaped = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '\\' | '"' | '$' | '`' => {
                escaped.push('\\');
                escaped.push(ch);
            }
            '%' => escaped.push_str("%%"),
            _ => escaped.push(ch),
        }
    }
    escaped
}

pub fn render_desktop_entry(app_id: &str, exec_path: &Path, icon_path: &Path) -> String {
    let escaped_exec = escape_desktop_exec_arg(exec_path);
    let icon_str = icon_path.to_string_lossy();
    format!(
        "[Desktop Entry]\n\
Type=Application\n\
Version=1.0\n\
Name=Find Text In Files\n\
Comment=Find Text In Files - Rust Edition\n\
Exec=\"{escaped_exec}\"\n\
Icon={icon_str}\n\
Terminal=false\n\
Categories=Utility;Development;\n\
StartupNotify=true\n\
StartupWMClass={app_id}\n"
    )
}

fn write_if_changed(path: &Path, content: &[u8]) -> std::io::Result<bool> {
    if let Ok(existing) = std::fs::read(path)
        && existing == content
    {
        return Ok(false);
    }

    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, content)?;
    Ok(true)
}

fn install_into_dir(
    data_dir: &Path,
    app_id: &str,
    exec_path: &Path,
    icon_png: &[u8],
    icon_svg: &[u8],
) -> std::io::Result<bool> {
    let png_path = data_dir
        .join("icons")
        .join("hicolor")
        .join("256x256")
        .join("apps")
        .join(format!("{app_id}.png"));
    let svg_path = data_dir
        .join("icons")
        .join("hicolor")
        .join("scalable")
        .join("apps")
        .join(format!("{app_id}.svg"));
    let desktop_path = data_dir
        .join("applications")
        .join(format!("{app_id}.desktop"));

    let desktop_entry = render_desktop_entry(app_id, exec_path, &png_path);

    let mut changed = false;
    changed |= write_if_changed(&png_path, icon_png)?;
    changed |= write_if_changed(&svg_path, icon_svg)?;
    changed |= write_if_changed(&desktop_path, desktop_entry.as_bytes())?;
    Ok(changed)
}

/// Garante que o ícone e o arquivo `.desktop` correspondentes ao `app_id` estejam
/// registrados no ambiente XDG/Wayland do usuário atual.
pub fn ensure_desktop_integration(app_id: &str, icon_png: &[u8], icon_svg: &[u8]) {
    let Some(data_dir) = xdg_data_dir() else {
        return;
    };
    let Ok(exec_path) = std::env::current_exe() else {
        return;
    };

    if matches!(
        install_into_dir(&data_dir, app_id, &exec_path, icon_png, icon_svg),
        Ok(true)
    ) {
        let apps_dir = data_dir.join("applications");
        let _ = Command::new("update-desktop-database")
            .arg(&apps_dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        let _ = Command::new("kbuildsycoca6")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn install_into_temp_dir_creates_icons_and_desktop_entry() {
        let temp_root = std::env::temp_dir().join(format!(
            "find_text_desktop_test_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos())
        ));

        let exec_path = Path::new("/tmp/meu app/FindTextInFilesRust");
        let png = b"png-bytes";
        let svg = b"<svg/>";

        let first = install_into_dir(&temp_root, "find-text-in-files-rust", exec_path, png, svg)
            .expect("primeira instalação deve ter sucesso");
        assert!(first, "primeira instalação deve reportar criação");

        let second = install_into_dir(&temp_root, "find-text-in-files-rust", exec_path, png, svg)
            .expect("segunda instalação deve ter sucesso");
        assert!(!second, "segunda chamada idêntica deve ser idempotente");

        let png_path = temp_root.join("icons/hicolor/256x256/apps/find-text-in-files-rust.png");
        let svg_path = temp_root.join("icons/hicolor/scalable/apps/find-text-in-files-rust.svg");
        let desktop_path = temp_root.join("applications/find-text-in-files-rust.desktop");

        assert_eq!(std::fs::read(&png_path).unwrap(), png);
        assert_eq!(std::fs::read(&svg_path).unwrap(), svg);

        let desktop = std::fs::read_to_string(&desktop_path).unwrap();
        assert!(desktop.contains("StartupWMClass=find-text-in-files-rust"));
        assert!(desktop.contains(&format!("Icon={}", png_path.display())));
        assert!(desktop.contains("Exec=\"/tmp/meu app/FindTextInFilesRust\""));

        let _ = std::fs::remove_dir_all(&temp_root);
    }
}
