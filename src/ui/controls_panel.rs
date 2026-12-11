use super::FindTextApp;
use crate::fluent::*;
use crate::search::encoding::TextEncoding;
use eframe::egui::{self, Layout};
use std::sync::atomic::Ordering;

// --- Grade de alinhamento (constantes desta tela, em múltiplos de 4) ---
// Toda linha de campo tem: [rótulo][campo de texto][coluna de acessórios].
// A coluna de acessórios tem sempre a mesma largura total, então os campos
// de texto começam e terminam exatamente no mesmo ponto em todas as linhas.
/// Largura da coluna de rótulos.
pub(super) const LABEL_WIDTH: f32 = 100.0;
/// Altura dos campos (a dos controles do WinUI).
pub(super) const FIELD_HEIGHT: f32 = CONTROL_H;
/// Largura total da coluna de acessórios (cabe o botão "Padrão").
const ACCESSORY_COLUMN: f32 = 72.0;
/// Largura de cada um dos dois botões da linha "Pasta" (histórico e pasta).
const ACCESSORY_WIDTH: f32 = (ACCESSORY_COLUMN - SP_XS) / 2.0;
/// Todos os botões de ação têm a mesma largura; o ComboBox também.
const ACTION_W: f32 = 140.0;

#[cfg_attr(not(test), allow(dead_code))]
pub(super) struct TopPanelRects {
    pub panel: egui::Rect,
    pub folder_text: egui::Rect,
    pub folder_combo: egui::Rect,
    pub folder_popup: Option<egui::Rect>,
    pub browse_button: egui::Rect,
    pub types_text: egui::Rect,
    pub types_combo: egui::Rect,
    pub search_text: egui::Rect,
    pub search_combo: egui::Rect,
    pub ignored_text: egui::Rect,
    pub ignored_reset: egui::Rect,
}

/// Uma linha do formulário: rótulo de largura fixa (texto à esquerda) e, no
/// resto da linha, os controles montados da direita para a esquerda.
fn field_row<R>(ui: &mut egui::Ui, label: &str, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            egui::vec2(LABEL_WIDTH, FIELD_HEIGHT),
            Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_min_width(LABEL_WIDTH);
                ui.label(body(label));
            },
        );
        ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = SP_XS;
            add(ui)
        })
        .inner
    })
    .inner
}

impl FindTextApp {
    /// Formulário de busca e barra de comandos. Fica na camada base da
    /// janela, acima da camada de conteúdo (a lista de resultados).
    pub(super) fn render_top_panel(&mut self, ui: &mut egui::Ui) -> TopPanelRects {
        let ctx = ui.ctx().clone();
        let enter_pressed = ui.input(|i| i.key_pressed(egui::Key::Enter));
        let mut trigger_search = false;

        let mut folder_text = egui::Rect::NOTHING;
        let mut folder_combo = egui::Rect::NOTHING;
        let mut folder_popup = None;
        let mut browse_button = egui::Rect::NOTHING;
        let mut types_text = egui::Rect::NOTHING;
        let mut types_combo = egui::Rect::NOTHING;
        let mut search_text = egui::Rect::NOTHING;
        let mut search_combo = egui::Rect::NOTHING;
        let mut ignored_text = egui::Rect::NOTHING;
        let mut ignored_reset = egui::Rect::NOTHING;

        let frame = egui::Frame::NONE.inner_margin(egui::Margin::symmetric(SP_M as i8, SP_S as i8));
        let panel_resp = egui::Panel::top("top_panel")
            .frame(frame)
            .show_separator_line(false)
            .show(ui, |ui| {
                // Linhas compactas: sobra mais altura para a lista de resultados
                ui.spacing_mut().item_spacing.y = SP_XS;

                // --- Pasta ---
                field_row(ui, "Pasta", |ui| {
                    let browse = tooltip(
                        button_sized(
                            ui,
                            BtnKind::Standard,
                            Some(icon::FOLDER_OPEN),
                            "",
                            ACCESSORY_WIDTH,
                        ),
                        "Escolher pasta",
                    );
                    if browse.clicked()
                        && let Some(folder) = rfd::FileDialog::new().pick_folder()
                    {
                        self.current_folder = folder.to_string_lossy().into_owned();
                    }
                    browse_button = browse.rect;

                    let out = editable_combo(
                        ui,
                        "folder_hist",
                        &mut self.current_folder,
                        &self.history.folder_paths,
                        "",
                        ACCESSORY_WIDTH,
                    );
                    trigger_search |= enter_pressed && out.text.lost_focus();
                    folder_text = out.text.rect;
                    folder_combo = out.toggle.rect;
                    folder_popup = out.popup_rect;
                });

                // --- Tipos ---
                field_row(ui, "Tipos (*.cs)", |ui| {
                    let out = editable_combo(
                        ui,
                        "types_hist",
                        &mut self.current_types,
                        &self.history.file_types,
                        "Ex: *.*, *.m, *.m*, *.i*",
                        ACCESSORY_COLUMN,
                    );
                    trigger_search |= enter_pressed && out.text.lost_focus();
                    types_text = out.text.rect;
                    types_combo = out.toggle.rect;
                });

                // --- Extensões ignoradas ---
                field_row(ui, "Ignorar ext.", |ui| {
                    let reset = tooltip(
                        button_sized(ui, BtnKind::Standard, None, "Padrão", ACCESSORY_COLUMN),
                        "Restaurar a lista padrão de extensões",
                    );
                    if reset.clicked() {
                        self.current_ignored = crate::search::binary::default_ignored_extensions();
                    }
                    ignored_reset = reset.rect;

                    let resp = text_box(
                        ui,
                        &mut self.current_ignored,
                        "Ex: exe, dll, zip, pdf (vazio = não ignora nenhuma)",
                        ui.available_width(),
                    );
                    trigger_search |= enter_pressed && resp.lost_focus();
                    ignored_text = resp.rect;
                });

                // --- Texto procurado ---
                field_row(ui, "Buscar por", |ui| {
                    let out = editable_combo(
                        ui,
                        "search_hist",
                        &mut self.current_search,
                        &self.history.search_texts,
                        "",
                        ACCESSORY_COLUMN,
                    );
                    if self.focus_search_once {
                        out.text.request_focus();
                        self.focus_search_once = false;
                    }
                    trigger_search |= enter_pressed && out.text.lost_focus();
                    search_text = out.text.rect;
                    search_combo = out.toggle.rect;
                });

                if trigger_search && !self.is_searching {
                    self.start_search(ctx.clone());
                }

                // --- Codificação ---
                ui.horizontal(|ui| {
                    ui.allocate_ui_with_layout(
                        egui::vec2(LABEL_WIDTH, FIELD_HEIGHT),
                        Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.set_min_width(LABEL_WIDTH);
                            ui.label(body("Codificação"));
                        },
                    );
                    let names = TextEncoding::NAMES;
                    let mut selected = names
                        .iter()
                        .position(|name| *name == self.current_encoding)
                        .unwrap_or(0);
                    if combo_box(ui, "encoding_combo", &mut selected, &names, ACTION_W) {
                        self.current_encoding = names[selected].to_owned();
                    }
                });
                ui.add_space(SP_XS);

                // --- Barra de comandos ---
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::Vec2::splat(SP_S);
                    let idle = !self.is_searching && !self.is_exporting();
                    let search = enabled_if(ui, idle, |ui| {
                        button_sized(
                            ui,
                            BtnKind::Accent,
                            Some(icon::MAGNIFYING_GLASS),
                            "Buscar",
                            ACTION_W,
                        )
                    });
                    if search.clicked() {
                        self.start_search(ctx.clone());
                    }

                    let stop = enabled_if(ui, self.is_searching, |ui| {
                        button_sized(
                            ui,
                            BtnKind::Standard,
                            Some(icon::STOP),
                            "Interromper",
                            ACTION_W,
                        )
                    });
                    if stop.clicked() {
                        self.cancel_flag.store(true, Ordering::Relaxed);
                        self.status_text = "Interrompendo busca...".to_string();
                    }

                    let has_results = !self.export_results.is_empty() && idle;
                    let export_all = enabled_if(ui, has_results, |ui| {
                        button_sized(
                            ui,
                            BtnKind::Standard,
                            Some(icon::EXPORT),
                            "Exportar tudo…",
                            ACTION_W,
                        )
                    });
                    if export_all.clicked() {
                        self.export_to_file(true, ctx.clone());
                    }
                    let export_list = enabled_if(ui, has_results, |ui| {
                        button_sized(
                            ui,
                            BtnKind::Standard,
                            Some(icon::LIST),
                            "Exportar lista…",
                            ACTION_W,
                        )
                    });
                    if export_list.clicked() {
                        self.export_to_file(false, ctx.clone());
                    }
                });
            });

        TopPanelRects {
            panel: panel_resp.response.rect,
            folder_text,
            folder_combo,
            folder_popup,
            browse_button,
            types_text,
            types_combo,
            ignored_text,
            ignored_reset,
            search_text,
            search_combo,
        }
    }
}
