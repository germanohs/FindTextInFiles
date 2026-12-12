//! Aparência do aplicativo: liga as preferências salvas (tema, cor de
//! destaque e idioma) ao kit Fluent. O tema só é remontado quando a escolha muda.

use crate::fluent::{self, ACCENT_CHOICES, Language, ThemeMode, accent_choice_index, t};
use crate::history::AppHistory;
use eframe::egui;

/// Fonte de ícones Phosphor (MIT), embutida no executável.
const ICON_FONT: &[u8] = include_bytes!("../../assets/fonts/Phosphor.ttf");

/// Chaves de tema gravadas na configuração, na ordem do WinUI: claro,
/// escuro, usar configuração do sistema.
pub(super) const THEME_KEYS: [&str; 3] = ["claro", "escuro", "sistema"];

/// Nome do tema no idioma em uso (as chaves gravadas não mudam).
pub(super) fn theme_label(key: &str) -> &'static str {
    match key {
        "escuro" => t("Escuro", "Dark"),
        "sistema" => t("Usar configuração do sistema", "Use system setting"),
        _ => t("Claro", "Light"),
    }
}

fn theme_mode(key: &str) -> ThemeMode {
    match key {
        "escuro" => ThemeMode::Dark,
        "sistema" => ThemeMode::System,
        _ => ThemeMode::Light,
    }
}

fn accent_base(key: &str) -> egui::Color32 {
    ACCENT_CHOICES[accent_choice_index(key)].base
}

/// Chamado uma vez, na criação do app (o idioma vem antes de montar a tela).
pub(super) fn install(ctx: &egui::Context, history: &AppHistory) {
    fluent::set_language(Language::from_code(&history.language));
    fluent::install(
        ctx,
        theme_mode(&history.theme),
        accent_base(&history.accent),
        Some(ICON_FONT),
    );
}

/// Chamado só quando o usuário troca o tema ou a cor.
pub(super) fn apply(ctx: &egui::Context, history: &AppHistory) {
    fluent::set_theme(
        ctx,
        theme_mode(&history.theme),
        accent_base(&history.accent),
    );
}
