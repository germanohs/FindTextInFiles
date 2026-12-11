use super::FindTextApp;
use crate::fluent::*;
use crate::models::{LineResult, RowType};
use chrono::{DateTime, Local};
use eframe::egui::{self, Color32, FontId, RichText, ScrollArea, text::LayoutJob};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_DISPLAY_BYTES: usize = 2048; // Limite visual na UI para linhas gigantes/minificadas

/// Cores de uma linha de resultado, lidas do tema uma vez por quadro.
#[derive(Clone, Copy)]
struct LineColors {
    text: Color32,
    line_number: Color32,
    match_bg: Color32,
    match_text: Color32,
}

impl LineColors {
    fn current() -> Self {
        let p = pal();
        let (match_bg, match_text) = match_highlight();
        Self {
            text: p.text,
            line_number: p.text_secondary,
            match_bg,
            match_text,
        }
    }
}

fn build_line_layout_job(line: &LineResult, font_id: FontId, c: LineColors) -> LayoutJob {
    let mut job = LayoutJob::default();
    let format_normal = egui::TextFormat {
        color: c.text,
        font_id: font_id.clone(),
        ..Default::default()
    };
    let format_line_no = egui::TextFormat {
        color: c.line_number,
        font_id: font_id.clone(),
        ..Default::default()
    };
    let format_highlight = egui::TextFormat {
        color: c.match_text,
        background: c.match_bg,
        font_id,
        ..Default::default()
    };

    job.append(
        &format!("    Linha {}: ", line.line_number),
        0.0,
        format_line_no,
    );

    let text = &line.text;
    let (win_start, win_end) = if text.len() <= MAX_DISPLAY_BYTES {
        (0, text.len())
    } else {
        let anchor = line.matches.first().map_or(0, |&(s, _)| s);
        let half = MAX_DISPLAY_BYTES / 2;
        let raw_start = anchor.saturating_sub(half);
        let start = text.floor_char_boundary(raw_start);
        let raw_end = (start + MAX_DISPLAY_BYTES).min(text.len());
        let end = text.floor_char_boundary(raw_end).max(start);
        (start, end)
    };

    if win_start > 0 {
        job.append("…", 0.0, format_normal.clone());
    }

    let mut cursor = win_start;
    for &(m_start, m_end) in &line.matches {
        if m_end <= win_start {
            continue;
        }
        if m_start >= win_end {
            break;
        }

        let seg_start = m_start.max(cursor).min(win_end);
        let seg_end = m_end.min(win_end);

        if seg_start > cursor
            && let Some(slice) = text.get(cursor..seg_start)
        {
            job.append(slice, 0.0, format_normal.clone());
        }

        if seg_end > seg_start
            && let Some(slice) = text.get(seg_start..seg_end)
        {
            job.append(slice, 0.0, format_highlight.clone());
        }

        cursor = seg_end;
    }

    if cursor < win_end
        && let Some(slice) = text.get(cursor..win_end)
    {
        job.append(slice, 0.0, format_normal.clone());
    }

    if win_end < text.len() {
        job.append("…", 0.0, format_normal);
    }

    job
}

/// Data e hora locais no mesmo padrão da data do build (dd/mm/aaaa hh:mm).
/// `None` quando a data do arquivo não cabe no calendário (data corrompida).
fn format_modified(time: SystemTime) -> Option<String> {
    let secs = match time.duration_since(UNIX_EPOCH) {
        Ok(after) => i64::try_from(after.as_secs()).ok()?,
        // Antes de 1970: arredonda para baixo, como o relógio do sistema
        Err(before) => {
            let before = before.duration();
            -i64::try_from(before.as_secs()).ok()? - i64::from(before.subsec_nanos() > 0)
        }
    };
    // `from_timestamp` devolve `None` em vez de entrar em pânico fora da faixa
    let local = DateTime::from_timestamp(secs, 0)?.with_timezone(&Local);
    Some(local.format("%d/%m/%Y %H:%M").to_string())
}

/// Cabeçalho de um arquivo: o caminho e, logo depois, a data e a hora da
/// última modificação (formatadas só para as linhas visíveis).
fn build_header_layout_job(
    path: &str,
    modified: Option<SystemTime>,
    font_id: FontId,
    path_color: Color32,
    date_color: Color32,
) -> LayoutJob {
    let mut job = LayoutJob::default();
    let format_path = egui::TextFormat {
        color: path_color,
        font_id: font_id.clone(),
        ..Default::default()
    };
    job.append(path, 0.0, format_path);
    if let Some(date) = modified.and_then(format_modified) {
        let format_date = egui::TextFormat {
            color: date_color,
            font_id,
            ..Default::default()
        };
        job.append(&format!("  {date}"), 0.0, format_date);
    }
    job
}

impl FindTextApp {
    /// Lista de resultados: é a camada de conteúdo da janela (WinUI), com
    /// rolagem própria e virtualizada (só as linhas visíveis são montadas).
    pub(super) fn render_results_panel(&self, ui: &mut egui::Ui) {
        let colors = LineColors::current();
        let path_color = accent().text;
        content_layer(ui, |ui| {
            egui::Frame::NONE
                .inner_margin(egui::Margin::symmetric(SP_M as i8, SP_XS as i8))
                .show(ui, |ui| {
                    ui.set_min_size(ui.available_size());
                    if self.display_rows.is_empty() {
                        // Estado vazio: uma frase no lugar de uma área em branco
                        let message = if self.is_searching {
                            "Buscando…"
                        } else {
                            "Nenhum resultado para mostrar. Informe a pasta e o texto e use Buscar."
                        };
                        ui.add_space(SP_S);
                        ui.label(caption(message));
                        return;
                    }

                    // O texto dos resultados pode ser selecionado e copiado
                    ui.style_mut().interaction.selectable_labels = true;

                    // Fonte monoespaçada do tema (13 px): cabe mais linhas na tela
                    let mono_font = egui::TextStyle::Monospace.resolve(ui.style());
                    // Altura real de cada linha (a mesma da fonte usada nos rótulos).
                    // Se for diferente da altura desenhada, o ScrollArea calcula o
                    // tamanho total errado e sobra espaço vazio no fim da lista.
                    let row_height = ui.ctx().fonts_mut(|f| f.row_height(&mono_font));
                    // Linhas coladas (1 px entre elas) para caber o máximo na tela
                    ui.spacing_mut().item_spacing.y = 1.0;

                    ScrollArea::both().auto_shrink([false, false]).show_rows(
                        ui,
                        row_height,
                        self.display_rows.len(),
                        |ui, row_range| {
                            for row_idx in row_range {
                                match &self.display_rows[row_idx] {
                                    RowType::FileHeader(f_idx) => {
                                        let file = &self.export_results[*f_idx];
                                        let job = build_header_layout_job(
                                            &file.file_path,
                                            // Interruptor no flyout de aparência
                                            file.modified.filter(|_| self.history.show_modified),
                                            mono_font.clone(),
                                            path_color,
                                            colors.line_number,
                                        );

                                        let label = egui::Label::new(job)
                                            .extend()
                                            .sense(egui::Sense::click());

                                        let response = ui.add(label);

                                        if response.double_clicked() {
                                            let _ = open::that(&file.file_path);
                                        }

                                        response.on_hover_cursor(egui::CursorIcon::PointingHand);
                                    }
                                    RowType::MatchLine(f_idx, l_idx) => {
                                        let line = &self.export_results[*f_idx].lines[*l_idx];
                                        let job = build_line_layout_job(line, mono_font.clone(), colors);
                                        ui.add(egui::Label::new(job).extend());
                                    }
                                    RowType::Blank => {
                                        ui.add(egui::Label::new(
                                            RichText::new(" ").font(mono_font.clone()),
                                        ));
                                    }
                                }
                            }
                        },
                    );
                });
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::search::build_search_regex;

    #[test]
    fn unicode_case_insensitive_search_and_highlight_never_panics() {
        // Caso clássico que quebrava com to_lowercase().find(): 'İ' (2 bytes) -> "i\u{307}" (3 bytes)
        let text = "İstanbul İZMİR Ação 🚀 AÇÃO teste";
        let re = build_search_regex("ação").unwrap();
        let matches: Vec<(usize, usize)> =
            re.find_iter(text).map(|m| (m.start(), m.end())).collect();
        assert_eq!(matches.len(), 2);
        assert_eq!(&text[matches[0].0..matches[0].1], "Ação");
        assert_eq!(&text[matches[1].0..matches[1].1], "AÇÃO");

        let line = LineResult {
            line_number: 42,
            text: text.to_string(),
            matches,
        };
        let job = build_line_layout_job(&line, FontId::monospace(14.0), LineColors::current());
        assert!(job.text.contains("Linha 42:"));
        assert!(job.text.contains("Ação"));
        assert!(job.text.contains("AÇÃO"));
    }

    #[test]
    fn long_line_display_truncation_is_utf8_safe() {
        let prefix = "áéíóú".repeat(600); // > MAX_DISPLAY_BYTES com multibyte UTF-8
        let suffix = "çãõ".repeat(600);
        let text = format!("{prefix}ALVO{suffix}");
        let re = build_search_regex("alvo").unwrap();
        let matches: Vec<(usize, usize)> =
            re.find_iter(&text).map(|m| (m.start(), m.end())).collect();
        assert_eq!(matches.len(), 1);

        let line = LineResult {
            line_number: 1,
            text,
            matches,
        };
        let job = build_line_layout_job(&line, FontId::monospace(14.0), LineColors::current());
        assert!(job.text.contains("ALVO"));
        assert!(job.text.contains('…'));
    }

    #[test]
    fn file_header_shows_local_modified_date_after_path() {
        use chrono::TimeZone;
        // Montada no horário local: o teste vale em qualquer fuso
        let when: SystemTime = Local
            .with_ymd_and_hms(2026, 12, 10, 19, 57, 30)
            .unwrap()
            .into();
        let c = LineColors::current();
        let header = |modified| {
            build_header_layout_job(
                "/tmp/a.txt",
                modified,
                FontId::monospace(13.0),
                c.text,
                c.line_number,
            )
        };
        assert_eq!(header(Some(when)).text, "/tmp/a.txt  10/12/2026 19:57");
        assert_eq!(header(None).text, "/tmp/a.txt");
    }

    #[test]
    fn modified_date_never_panics_on_absurd_timestamps() {
        use std::time::Duration;
        // Antes de 1970 e com fração de segundo: continua sendo uma data válida
        let before_epoch = UNIX_EPOCH - Duration::from_millis(1500);
        assert_eq!(format_modified(before_epoch).map(|s| s.len()), Some(16));
        // Arredonda para baixo: meio segundo antes de 1970 cai no segundo -1
        assert_eq!(
            format_modified(UNIX_EPOCH - Duration::from_millis(500)),
            format_modified(UNIX_EPOCH - Duration::from_secs(1))
        );
        // Data fora do calendário (arquivo corrompido): sem data, sem pânico
        if let Some(absurd) = UNIX_EPOCH.checked_add(Duration::from_secs(u64::MAX / 4)) {
            assert_eq!(format_modified(absurd), None);
        }
    }
}
