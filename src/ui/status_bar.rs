use super::FindTextApp;
use super::status::thousands;
use crate::fluent::*;
use eframe::egui;

/// Largura da barra de progresso da busca.
const PROGRESS_W: f32 = 140.0;

impl FindTextApp {
    /// Barra de status fixa no rodapé da janela (fica na camada base, ao lado
    /// da navegação; a camada de conteúdo vem depois).
    pub(super) fn render_status_bar(&mut self, ui: &mut egui::Ui) {
        let p = pal();
        egui::Panel::bottom("status_bar")
            .frame(egui::Frame::NONE.inner_margin(egui::Margin::symmetric(SP_M as i8, SP_XS as i8)))
            .show_separator_line(false)
            .resizable(false)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    // Ponto de estado: destaque buscando, vermelho com erro, verde
                    // com resultados, neutro parado. Não anima, então não força
                    // redesenhos.
                    let color = if self.is_searching {
                        accent().fill
                    } else if self.status.is_error() {
                        p.critical
                    } else if !self.export_results.is_empty() {
                        p.success
                    } else {
                        p.text_tertiary
                    };
                    status_dot(ui, color);

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        // Contador "Arquivos: X de Y" + barra de progresso. Em janela
                        // estreita, depois da busca, some: a frase de status já tem os
                        // números e precisa do espaço.
                        let room = ui.available_width() >= BP_EXPANDED;
                        if self.is_searching || (self.files_total > 0 && room) {
                            let total_txt = if self.files_total_final {
                                thousands(self.files_total)
                            } else {
                                format!("{}+", thousands(self.files_total))
                            };
                            let frac = if self.files_total > 0 {
                                self.files_visited as f32 / self.files_total as f32
                            } else {
                                0.0
                            };
                            progress_bar(ui, Some(frac), PROGRESS_W);
                            let visited = thousands(self.files_visited);
                            let counter = ui.label(caption(match language() {
                                Language::PtBr => format!("Arquivos: {visited} de {total_txt}"),
                                _ => format!("Files: {visited} of {total_txt}"),
                            }));
                            tooltip(
                                counter,
                                t(
                                    "Arquivos já analisados / total de arquivos da busca \
                                     (\"+\" = ainda contando as pastas)",
                                    "Files already checked / total files in the search \
                                     (\"+\" = still counting the folders)",
                                ),
                            );
                            ui.add_space(SP_XS);
                        }

                        // Texto de status: ocupa o resto da linha e corta com "…" (o
                        // texto inteiro aparece no tooltip)
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.add(egui::Label::new(caption(self.status.text())).truncate());
                        });
                    });
                });
            });
    }
}
