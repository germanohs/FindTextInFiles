use super::{FindTextApp, appearance};
use crate::fluent::*;
use eframe::egui;

/// Largura da barra de progresso da busca.
const PROGRESS_W: f32 = 140.0;

impl FindTextApp {
    /// Barra de status fixa no rodapé da janela (fica na camada base, como a
    /// barra de comandos; a camada de conteúdo vem depois).
    pub(super) fn render_status_bar(&mut self, ui: &mut egui::Ui) {
        let p = pal();
        egui::Panel::bottom("status_bar")
            .frame(
                egui::Frame::NONE
                    .inner_margin(egui::Margin::symmetric(SP_M as i8, SP_XS as i8)),
            )
            .show_separator_line(false)
            .resizable(false)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    // Ponto de estado: destaque buscando, verde com resultados,
                    // neutro parado. Não anima, então não força redesenhos.
                    let color = if self.is_searching {
                        accent().fill
                    } else if !self.export_results.is_empty() {
                        p.success
                    } else {
                        p.text_tertiary
                    };
                    status_dot(ui, color);

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        // Aparência (canto direito): tema e cor de destaque
                        self.theme_menu(ui);

                        // Contador "Arquivos: X de Y" + barra de progresso
                        if self.is_searching || self.files_total > 0 {
                            let total_txt = if self.files_total_final {
                                fmt_thousands(self.files_total)
                            } else {
                                format!("{}+", fmt_thousands(self.files_total))
                            };
                            let frac = if self.files_total > 0 {
                                self.files_visited as f32 / self.files_total as f32
                            } else {
                                0.0
                            };
                            progress_bar(ui, Some(frac), PROGRESS_W);
                            let counter = ui.label(caption(format!(
                                "Arquivos: {} de {}",
                                fmt_thousands(self.files_visited),
                                total_txt
                            )));
                            tooltip(
                                counter,
                                "Arquivos já analisados / total de arquivos da busca \
                                 (\"+\" = ainda contando as pastas)",
                            );
                            ui.add_space(SP_XS);
                        }

                        // Texto de status: ocupa o resto da linha e corta com "…"
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.add(egui::Label::new(caption(&*self.status_text)).truncate());
                        });
                    });
                });
            });
    }

    /// Botão "Aparência" com flyout: tema (claro, escuro, sistema), cor de
    /// destaque e data de modificação nos resultados. O tema só é remontado
    /// quando o tema ou a cor são escolhidos.
    fn theme_menu(&mut self, ui: &mut egui::Ui) {
        let button = icon_button(ui, icon::PALETTE, "Aparência: tema, cor de destaque e data");
        let mut changed = false;
        menu(&button, |ui| {
            egui::Frame::NONE
                .inner_margin(egui::Margin::same(SP_S as i8))
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = SP_XS;
                    ui.label(body_strong("Tema"));
                    let mut theme_key = self.history.theme.as_str();
                    for (key, label) in appearance::THEME_OPTIONS {
                        changed |= radio(ui, &mut theme_key, key, label);
                    }
                    if theme_key != self.history.theme {
                        self.history.theme = theme_key.to_owned();
                    }

                    ui.add_space(SP_XS);
                    divider(ui);
                    ui.add_space(SP_XS);
                    ui.label(body_strong("Cor de destaque"));
                    let mut idx = accent_choice_index(&self.history.accent);
                    if accent_picker(ui, &mut idx) {
                        self.history.accent = ACCENT_CHOICES[idx].key.to_owned();
                        changed = true;
                    }

                    ui.add_space(SP_XS);
                    divider(ui);
                    ui.add_space(SP_XS);
                    let titulo = ui.label(body_strong("Data de modificação"));
                    ui.label(caption("Depois do caminho de cada arquivo"));
                    toggle_switch(ui, &mut self.history.show_modified).labelled_by(titulo.id);
                });
        });

        if changed {
            appearance::apply(ui.ctx(), &self.history);
        }
    }
}

/// 110574 -> "110.574"
fn fmt_thousands(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push('.');
        }
        out.push(ch);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::fmt_thousands;

    #[test]
    fn thousands_separator() {
        assert_eq!(fmt_thousands(0), "0");
        assert_eq!(fmt_thousands(999), "999");
        assert_eq!(fmt_thousands(1000), "1.000");
        assert_eq!(fmt_thousands(110574), "110.574");
        assert_eq!(fmt_thousands(1234567), "1.234.567");
    }
}
