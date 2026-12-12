use crate::models::{DEFAULT_HEIGHT, DEFAULT_WIDTH, MIN_HEIGHT, MIN_WIDTH};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Clone)]
pub struct AppHistory {
    pub folder_paths: Vec<String>,
    pub file_types: Vec<String>,
    pub search_texts: Vec<String>,
    pub window_width: f32,
    pub window_height: f32,
    pub file_encoding: String,
    /// Extensões de arquivos ignorados (binários). `serde(default)` mantém
    /// compatível o arquivo de configuração antigo, que não tem este campo.
    #[serde(default)]
    pub ignored_extensions: String,
    /// Tema da interface: "claro", "escuro" ou "sistema".
    #[serde(default = "default_theme")]
    pub theme: String,
    /// Cor de destaque (ver `fluent::extra::ACCENT_CHOICES`), ex.: "azul".
    #[serde(default = "default_accent")]
    pub accent: String,
    /// Mostrar a data e a hora da última modificação depois do caminho de
    /// cada arquivo nos resultados.
    #[serde(default = "default_show_modified")]
    pub show_modified: bool,
    /// Idioma da interface: "system", "pt-BR" ou "en" (`fluent::Language::code`).
    #[serde(default = "default_language")]
    pub language: String,
    /// Painel de navegação recolhido (só os ícones) em janela larga. Começa
    /// recolhido; a escolha do usuário é gravada ao fechar a janela.
    #[serde(default = "default_nav_collapsed")]
    pub nav_collapsed: bool,
}

fn default_nav_collapsed() -> bool {
    true
}

fn default_language() -> String {
    "system".to_string()
}

fn default_show_modified() -> bool {
    true
}

fn default_accent() -> String {
    "azul".to_string()
}

fn default_theme() -> String {
    "claro".to_string()
}

impl Default for AppHistory {
    fn default() -> Self {
        Self {
            folder_paths: vec![],
            file_types: vec![],
            search_texts: vec![],
            window_width: DEFAULT_WIDTH,
            window_height: DEFAULT_HEIGHT,
            file_encoding: "ISO-8859-1".to_string(),
            ignored_extensions: crate::search::binary::default_ignored_extensions(),
            theme: default_theme(),
            accent: default_accent(),
            show_modified: default_show_modified(),
            language: default_language(),
            nav_collapsed: default_nav_collapsed(),
        }
    }
}

impl AppHistory {
    pub fn sanitized_window_size(&self) -> [f32; 2] {
        let w = if self.window_width.is_finite() {
            self.window_width.clamp(MIN_WIDTH, 10_000.0)
        } else {
            DEFAULT_WIDTH
        };
        let h = if self.window_height.is_finite() {
            self.window_height.clamp(MIN_HEIGHT, 10_000.0)
        } else {
            DEFAULT_HEIGHT
        };
        [w, h]
    }
}

/// Nome do aplicativo = nome do executável sem extensão
/// (ex.: `FindTextInFilesRust`). Se o executável for renomeado, o arquivo de
/// configuração acompanha o novo nome.
pub fn app_name() -> String {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned()))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| env!("CARGO_PKG_NAME").to_string())
}

const LEGACY_FILE_NAME: &str = "history.json";
const LEGACY_CONFIG_DIR: &str = "FindTextInFilesRust2";

/// Caminhos do arquivo de configuração `<nome do aplicativo>.json`:
/// ao lado do executável e, como reserva, na pasta de configuração do usuário.
pub fn history_paths() -> (PathBuf, Option<PathBuf>) {
    let name = app_name();
    let file_name = format!("{name}.json");
    let exe_dir = std::env::current_exe()
        .unwrap_or_default()
        .parent()
        .unwrap_or(Path::new(""))
        .to_path_buf();

    let primary = exe_dir.join(&file_name);
    let fallback = user_config_dir().map(|dir| dir.join(&name).join(&file_name));

    // Migra o antigo history.json (uma única vez, sem perder nada)
    migrate_legacy_file(&exe_dir.join(LEGACY_FILE_NAME), &primary);
    if let (Some(config_dir), Some(fallback)) = (user_config_dir(), fallback.as_deref()) {
        migrate_legacy_file(
            &config_dir.join(LEGACY_CONFIG_DIR).join(LEGACY_FILE_NAME),
            fallback,
        );
    }

    (primary, fallback)
}

/// Renomeia `old` para `new` se o novo ainda não existir. Se não der para
/// renomear (ex.: discos diferentes), copia; o arquivo antigo nunca é
/// apagado sem que o novo exista.
pub fn migrate_legacy_file(old: &Path, new: &Path) {
    if new.exists() || !old.is_file() {
        return;
    }
    if let Some(parent) = new.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if std::fs::rename(old, new).is_err() {
        let _ = std::fs::copy(old, new);
    }
}

fn user_config_dir() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        std::env::var_os("APPDATA").map(PathBuf::from)
    }
    #[cfg(not(target_os = "windows"))]
    {
        std::env::var_os("XDG_CONFIG_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
    }
}

pub fn load_history(primary: &Path, fallback: Option<&Path>) -> AppHistory {
    for candidate in std::iter::once(primary).chain(fallback) {
        if let Ok(json) = std::fs::read_to_string(candidate)
            && let Ok(mut history) = serde_json::from_str::<AppHistory>(&json)
        {
            if history.ignored_extensions.trim().is_empty() {
                history.ignored_extensions = crate::search::binary::default_ignored_extensions();
            }
            return history;
        }
    }
    AppHistory::default()
}

pub fn save_history(history: &AppHistory, primary: &Path, fallback: Option<&Path>) {
    if let Ok(json) = serde_json::to_string(history)
        && std::fs::write(primary, &json).is_err()
        && let Some(fallback_path) = fallback
    {
        if let Some(parent) = fallback_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(fallback_path, json);
    }
}

pub fn update_list(list: &mut Vec<String>, item: &str) {
    let item = item.trim().to_string();
    if item.is_empty() {
        return;
    }
    list.retain(|x| x != &item);
    list.insert(0, item);
    if list.len() > 20 {
        list.truncate(20);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_history_without_ignored_extensions_gets_default() {
        let dir = std::env::temp_dir().join(format!("ftif_hist_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("history.json");
        std::fs::write(
            &path,
            r#"{"folder_paths":["/x"],"file_types":[],"search_texts":[],"window_width":900.0,"window_height":700.0,"file_encoding":"UTF-8"}"#,
        )
        .unwrap();
        let h = load_history(&path, None);
        assert_eq!(h.folder_paths, vec!["/x".to_string()]);
        assert_eq!(
            h.ignored_extensions,
            crate::search::binary::default_ignored_extensions()
        );
        // Configuração antiga, sem a opção: a data aparece
        assert!(h.show_modified);
        // ... e o painel de navegação começa recolhido
        assert!(h.nav_collapsed);

        std::fs::write(
            &path,
            r#"{"folder_paths":[],"file_types":[],"search_texts":[],"window_width":900.0,"window_height":700.0,"file_encoding":"UTF-8","ignored_extensions":"  "}"#,
        )
        .unwrap();
        assert_eq!(
            load_history(&path, None).ignored_extensions,
            crate::search::binary::default_ignored_extensions()
        );

        std::fs::write(
            &path,
            r#"{"folder_paths":[],"file_types":[],"search_texts":[],"window_width":900.0,"window_height":700.0,"file_encoding":"UTF-8","ignored_extensions":"exe, dll"}"#,
        )
        .unwrap();
        assert_eq!(load_history(&path, None).ignored_extensions, "exe, dll");

        let missing = dir.join("nao_existe.json");
        assert_eq!(
            load_history(&missing, None).ignored_extensions,
            crate::search::binary::default_ignored_extensions()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn legacy_history_json_is_renamed_once_and_never_overwrites() {
        let dir = std::env::temp_dir().join(format!("ftif_migr_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let old = dir.join("history.json");
        let new = dir.join("sub").join("MeuApp.json");

        // Sem arquivo antigo: nada acontece
        migrate_legacy_file(&old, &new);
        assert!(!new.exists());

        std::fs::write(&old, "antigo").unwrap();
        migrate_legacy_file(&old, &new);
        assert_eq!(std::fs::read_to_string(&new).unwrap(), "antigo");
        assert!(!old.exists(), "o antigo deve ter sido renomeado");

        // Novo já existe: um history.json que reapareça não sobrescreve
        std::fs::write(&old, "outro").unwrap();
        migrate_legacy_file(&old, &new);
        assert_eq!(std::fs::read_to_string(&new).unwrap(), "antigo");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn update_list_deduplicates_and_caps_at_20() {
        let mut list = Vec::new();
        for i in 0..25 {
            update_list(&mut list, &format!("item-{i}"));
        }
        assert_eq!(list.len(), 20);
        assert_eq!(list[0], "item-24");

        update_list(&mut list, "  item-10  ");
        assert_eq!(list.len(), 20);
        assert_eq!(list[0], "item-10");
    }
}
