//! Páginas "Configurações" e "Sobre" (no rodapé da navegação).

use super::{FindTextApp, appearance};
use crate::fluent::*;
use eframe::egui::{self, Layout, Role, WidgetInfo};

/// Largura das listas do lado direito dos cards (a da receita do kit).
const COMBO_W: f32 = 260.0;

impl FindTextApp {
    /// Configurações com efeito imediato, sem botão "Salvar". Tudo vai para o
    /// arquivo de configuração quando a janela fecha.
    pub(super) fn render_settings_page(&mut self, ui: &mut egui::Ui) {
        page(ui, t("Configurações", "Settings"), |ui| {
            let mut changed = false;
            settings_group(ui, t("Aparência", "Appearance"), |ui| {
                settings_card(
                    ui,
                    Some(icon::MOON),
                    t("Tema do aplicativo", "App theme"),
                    t(
                        "Claro, escuro ou o mesmo do sistema.",
                        "Light, dark or the same as the system.",
                    ),
                    |ui| {
                        let keys = appearance::THEME_KEYS;
                        // Chave desconhecida = claro, como em `appearance::theme_mode`
                        let mut cur = keys
                            .iter()
                            .position(|k| *k == self.history.theme)
                            .unwrap_or(0);
                        let labels = keys.map(appearance::theme_label);
                        if combo_box(ui, "tema", &mut cur, &labels, COMBO_W) {
                            self.history.theme = keys[cur].to_owned();
                            changed = true;
                        }
                    },
                );
                settings_card(
                    ui,
                    Some(icon::GLOBE),
                    t("Idioma", "Language"),
                    t(
                        "Português do Brasil ou inglês.",
                        "Brazilian Portuguese or English.",
                    ),
                    |ui| {
                        let mut cur = Language::ALL
                            .iter()
                            .position(|l| *l == language_choice())
                            .unwrap_or(0);
                        let labels = Language::ALL.map(Language::label);
                        if combo_box(ui, "idioma", &mut cur, &labels, COMBO_W) {
                            set_language(Language::ALL[cur]);
                            self.history.language = Language::ALL[cur].code().to_owned();
                        }
                    },
                );
                settings_card(
                    ui,
                    Some(icon::PALETTE),
                    t("Cor de destaque", "Accent color"),
                    t(
                        "Botão principal, links e caminhos dos arquivos.",
                        "Main button, links and file paths.",
                    ),
                    |ui| {
                        let size = egui::vec2(ACCENT_PICKER_W, CONTROL_H);
                        let ltr = Layout::left_to_right(egui::Align::Center);
                        ui.allocate_ui_with_layout(size, ltr, |ui| {
                            let mut idx = accent_choice_index(&self.history.accent);
                            if accent_picker(ui, &mut idx) {
                                self.history.accent = ACCENT_CHOICES[idx].key.to_owned();
                                changed = true;
                            }
                        });
                    },
                );
            });
            if changed {
                appearance::apply(ui.ctx(), &self.history);
            }

            ui.add_space(SP_XL);
            settings_group(ui, t("Resultados", "Results"), |ui| {
                settings_card(
                    ui,
                    Some(icon::CALENDAR_BLANK),
                    t("Data de modificação", "Modified date"),
                    t(
                        "Depois do caminho de cada arquivo.",
                        "After the path of each file.",
                    ),
                    |ui| {
                        let resp = toggle_switch(ui, &mut self.history.show_modified);
                        // O nome do interruptor é o título do card (sem ele, o leitor de
                        // tela só diria "Ativado")
                        let on = self.history.show_modified;
                        let name = t("Data de modificação", "Modified date");
                        resp.widget_info(|| {
                            WidgetInfo::selected(Role::Switch, ui.is_enabled(), on, name)
                        });
                        resp
                    },
                );
            });
        });
    }

    /// Versão, build e autor (as mesmas informações do título da janela).
    pub(super) fn render_about_page(&self, ui: &mut egui::Ui) {
        page(ui, t("Sobre", "About"), |ui| {
            card(ui, |ui| {
                ui.label(subtitle("Find Text In Files"));
                ui.label(body(t(
                    "Busca um texto nos arquivos de uma pasta e das subpastas.",
                    "Finds text in the files of a folder and its subfolders.",
                )));
                ui.add_space(SP_M);
                let date = build_date();
                for (name, value) in [
                    (t("Versão", "Version"), env!("CARGO_PKG_VERSION")),
                    (t("Build", "Build"), env!("APP_BUILD_NUMBER")),
                    (t("Data do build", "Build date"), date.as_str()),
                    (t("Autor", "Author"), "Germano Helmute Schreiber"),
                ] {
                    ui.label(body(format!("{name}: {value}")));
                }
            });
        });
    }
}

/// Data do build no formato de data do idioma em uso (o `build.rs` grava
/// dd/mm/aaaa hh:mm). Se não der para ler, mostra o texto como veio.
fn build_date() -> String {
    let raw = env!("APP_BUILD_DATE");
    chrono::NaiveDateTime::parse_from_str(raw, "%d/%m/%Y %H:%M")
        .map(|d| d.format(super::results_panel::date_format()).to_string())
        .unwrap_or_else(|_| raw.to_owned())
}
