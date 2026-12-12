use super::{FindTextApp, PendingDialog, status::Status};
use crate::fluent::*;
use crate::search::SearchError;
use crate::search::encoding::TextEncoding;
use eframe::egui::{self, Layout};
use std::sync::atomic::Ordering;

// --- Grade de alinhamento (constantes desta tela, em múltiplos de 4) ---
// Toda linha de campo tem: [rótulo][campo de texto][coluna de acessórios].
// A coluna de acessórios tem sempre a mesma largura total, então os campos
// de texto começam e terminam exatamente no mesmo ponto em todas as linhas.
/// Largura da coluna de rótulos (cabe "Extensões ignoradas").
pub(super) const LABEL_WIDTH: f32 = 140.0;
/// Altura dos campos (a dos controles do WinUI).
pub(super) const FIELD_HEIGHT: f32 = CONTROL_H;
/// Largura total da coluna de acessórios (cabe o botão "Padrão").
const ACCESSORY_COLUMN: f32 = 72.0;
/// Na linha "Pasta" a coluna tem o botão de pasta (`icon_button`, quadrado de
/// `CONTROL_H`) e, no resto, o botão do histórico.
const FOLDER_TOGGLE_W: f32 = ACCESSORY_COLUMN - CONTROL_H - SP_XS;
/// Todos os botões de ação têm a mesma largura; o ComboBox também.
const ACTION_W: f32 = 140.0;
/// Abaixo desta largura do formulário o rótulo vai para cima do campo.
const STACK_BELOW_W: f32 = 480.0;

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

/// Uma linha do formulário: rótulo de largura fixa e, no resto da linha, os
/// controles no `layout` pedido. Em janela estreita o rótulo vai para cima.
fn field_row<R>(
    ui: &mut egui::Ui,
    label: &str,
    layout: Layout,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let controls = |ui: &mut egui::Ui| {
        let size = egui::vec2(ui.available_width(), FIELD_HEIGHT);
        ui.allocate_ui_with_layout(size, layout, |ui| {
            ui.spacing_mut().item_spacing.x = SP_XS;
            add(ui)
        })
        .inner
    };
    if ui.available_width() < STACK_BELOW_W {
        ui.label(body(label));
        return controls(ui);
    }
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            egui::vec2(LABEL_WIDTH, FIELD_HEIGHT),
            Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_min_width(LABEL_WIDTH);
                ui.label(body(label));
            },
        );
        controls(ui)
    })
    .inner
}

/// Erro de validação logo abaixo do campo, alinhado com ele (texto pequeno
/// na cor de erro).
fn field_error(ui: &mut egui::Ui, message: &str) {
    let stacked = ui.available_width() < STACK_BELOW_W;
    ui.horizontal(|ui| {
        if !stacked {
            ui.allocate_space(egui::vec2(LABEL_WIDTH, 0.0));
        }
        ui.label(caption(message).color(pal().critical));
    });
}

impl FindTextApp {
    /// Erros de validação de cada campo da última tentativa de busca:
    /// (pasta, texto procurado). Um campo vazio deixa de acusar erro assim que
    /// é preenchido.
    fn field_errors(&self) -> (Option<&'static str>, Option<&'static str>) {
        let Status::SearchFailed(err) = &self.status else {
            return (None, None);
        };
        match err {
            SearchError::FolderNotFound(_) => (
                Some(t(
                    "A pasta não existe ou não é uma pasta.",
                    "The folder does not exist or is not a folder.",
                )),
                None,
            ),
            SearchError::InvalidInput => (
                self.current_folder
                    .trim()
                    .is_empty()
                    .then(|| t("Informe a pasta.", "Enter the folder.")),
                self.current_search
                    .trim()
                    .is_empty()
                    .then(|| t("Informe o texto a buscar.", "Enter the text to find.")),
            ),
            SearchError::Prepare(_) => (None, None),
        }
    }

    /// Página "Buscar": formulário, barra de comandos, aviso (InfoBar) e a
    /// lista de resultados, que tem rolagem própria (por isso `page_fixed`).
    pub(super) fn render_search_page(&mut self, ui: &mut egui::Ui) -> TopPanelRects {
        page_fixed(ui, t("Buscar em arquivos", "Find in files"), |ui| {
            let rects = self.render_search_form(ui);
            if self.notice_open
                && let Some((severity, title)) = self.status.notice()
            {
                ui.add_space(SP_S);
                if info_bar(ui, severity, title, &self.status.text(), true) {
                    self.notice_open = false;
                }
            }
            ui.add_space(SP_S);
            self.render_results(ui);
            rects
        })
    }

    /// Formulário de busca e barra de comandos.
    pub(super) fn render_search_form(&mut self, ui: &mut egui::Ui) -> TopPanelRects {
        let ctx = ui.ctx().clone();
        let enter_pressed = ui.input(|i| i.key_pressed(egui::Key::Enter));
        let mut trigger_search = false;
        let top = ui.cursor().top();
        let rtl = Layout::right_to_left(egui::Align::Center);
        let no_dialog = self.dialog.is_none();
        let (folder_error, search_error) = self.field_errors();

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

        // Linhas compactas: sobra mais altura para a lista de resultados
        ui.spacing_mut().item_spacing.y = SP_XS;

        // --- Pasta ---
        field_row(ui, t("Pasta", "Folder"), rtl, |ui| {
            // `icon_button` já dá o tooltip e o nome acessível
            let browse_label = t("Escolher pasta…", "Choose folder…");
            let browse = enabled_if(ui, no_dialog, |ui| {
                icon_button(ui, icon::FOLDER_OPEN, browse_label)
            });
            if browse.clicked() {
                self.open_dialog(PendingDialog::Folder, ctx.clone());
            }
            browse_button = browse.rect;

            let out = editable_combo(
                ui,
                "folder_hist",
                &mut self.current_folder,
                &self.history.folder_paths,
                "",
                FOLDER_TOGGLE_W,
            );
            trigger_search |= enter_pressed && out.text.lost_focus();
            folder_text = out.text.rect;
            folder_combo = out.toggle.rect;
            folder_popup = out.popup_rect;
        });
        if let Some(message) = folder_error {
            field_error(ui, message);
        }

        // --- Tipos ---
        field_row(ui, t("Tipos de arquivo", "File types"), rtl, |ui| {
            let out = editable_combo(
                ui,
                "types_hist",
                &mut self.current_types,
                &self.history.file_types,
                t("Ex.: *.*, *.m, *.m*, *.i*", "E.g. *.*, *.m, *.m*, *.i*"),
                ACCESSORY_COLUMN,
            );
            trigger_search |= enter_pressed && out.text.lost_focus();
            types_text = out.text.rect;
            types_combo = out.toggle.rect;
        });

        // --- Extensões ignoradas ---
        field_row(
            ui,
            t("Extensões ignoradas", "Ignored extensions"),
            rtl,
            |ui| {
                let reset = tooltip(
                    button_sized(
                        ui,
                        BtnKind::Standard,
                        None,
                        t("Padrão", "Default"),
                        ACCESSORY_COLUMN,
                    ),
                    t(
                        "Restaurar a lista padrão de extensões",
                        "Restore the default extension list",
                    ),
                );
                if reset.clicked() {
                    self.current_ignored = crate::search::binary::default_ignored_extensions();
                }
                ignored_reset = reset.rect;

                let resp = text_box(
                    ui,
                    &mut self.current_ignored,
                    t(
                        "Ex.: exe, dll, zip, pdf (vazio = não ignora nenhuma)",
                        "E.g. exe, dll, zip, pdf (empty = ignore none)",
                    ),
                    ui.available_width(),
                );
                trigger_search |= enter_pressed && resp.lost_focus();
                ignored_text = resp.rect;
            },
        );

        // --- Texto procurado ---
        field_row(ui, t("Buscar por", "Find what"), rtl, |ui| {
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
        if let Some(message) = search_error {
            field_error(ui, message);
        }

        if trigger_search && !self.is_searching {
            self.start_search(ctx.clone());
        }

        // --- Codificação ---
        let ltr = Layout::left_to_right(egui::Align::Center);
        field_row(ui, t("Codificação", "Encoding"), ltr, |ui| {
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
            let idle = !self.is_searching && !self.is_exporting() && no_dialog;
            let search = enabled_if(ui, idle, |ui| {
                button_sized(
                    ui,
                    BtnKind::Accent,
                    Some(icon::MAGNIFYING_GLASS),
                    t("Buscar", "Search"),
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
                    t("Interromper", "Stop"),
                    ACTION_W,
                )
            });
            if stop.clicked() {
                self.cancel_flag.store(true, Ordering::Relaxed);
                self.set_status(Status::Stopping);
            }

            let has_results = !self.export_results.is_empty() && idle;
            let export_all = enabled_if(ui, has_results, |ui| {
                button_sized(
                    ui,
                    BtnKind::Standard,
                    Some(icon::EXPORT),
                    t("Exportar tudo…", "Export all…"),
                    ACTION_W,
                )
            });
            if export_all.clicked() {
                let kind = PendingDialog::Export {
                    include_lines: true,
                };
                self.open_dialog(kind, ctx.clone());
            }
            let export_list = enabled_if(ui, has_results, |ui| {
                button_sized(
                    ui,
                    BtnKind::Standard,
                    Some(icon::LIST),
                    t("Exportar lista…", "Export list…"),
                    ACTION_W,
                )
            });
            if export_list.clicked() {
                let kind = PendingDialog::Export {
                    include_lines: false,
                };
                self.open_dialog(kind, ctx.clone());
            }
        });

        let mut panel = ui.max_rect();
        panel.set_top(top);
        panel.set_bottom(ui.min_rect().bottom());
        TopPanelRects {
            panel,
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
