//! Aparência do aplicativo: liga as preferências salvas (tema e cor de
//! destaque) ao kit Fluent. O tema só é remontado quando a escolha muda.

use crate::fluent::{self, ACCENT_CHOICES, ThemeMode, accent_choice_index};
use crate::history::AppHistory;
use eframe::egui;

/// Fonte de ícones Phosphor (MIT), embutida no executável.
const ICON_FONT: &[u8] = include_bytes!("../../assets/fonts/Phosphor.ttf");

/// Opções de tema na ordem do WinUI: claro, escuro, usar configuração do sistema.
pub(super) const THEME_OPTIONS: [(&str, &str); 3] = [
    ("claro", "Claro"),
    ("escuro", "Escuro"),
    ("sistema", "Usar configuração do sistema"),
];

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

/// Chamado uma vez, na criação do app.
pub(super) fn install(ctx: &egui::Context, history: &AppHistory) {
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
