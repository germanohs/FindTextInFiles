mod appearance;
mod controls_panel;
mod results_panel;
mod status_bar;

use crate::export;
use crate::history::{self, AppHistory, update_list};
use crate::models::{FileSearchResult, RowType, SearchMessage};
use crate::search::{self, SearchRequest};
use eframe::egui;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, mpsc};

pub struct FindTextApp {
    pub(super) history: AppHistory,
    history_path: PathBuf,
    history_fallback_path: Option<PathBuf>,

    // Inputs atuais
    pub(super) current_folder: String,
    pub(super) current_types: String,
    pub(super) current_search: String,
    pub(super) current_encoding: String,
    pub(super) current_ignored: String,
    pub(super) focus_search_once: bool,

    // Estado da Busca
    pub(super) is_searching: bool,
    pub(super) status_text: String,
    pub(super) files_visited: usize,
    pub(super) files_total: usize,
    pub(super) files_total_final: bool,
    pub(super) cancel_flag: Arc<AtomicBool>,
    receiver: Option<mpsc::Receiver<SearchMessage>>,

    // Resultados
    /// Compartilhado (Arc) para a exportação rodar em segundo plano sem copiar.
    pub(super) export_results: Arc<Vec<FileSearchResult>>,
    /// Exportação em andamento (thread separada; a tela continua respondendo).
    exporting: Option<mpsc::Receiver<String>>,
    pub(super) display_rows: Vec<RowType>,
}

impl FindTextApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        history: AppHistory,
        history_path: PathBuf,
        history_fallback_path: Option<PathBuf>,
    ) -> Self {
        // Configura o tema visual uma única vez na inicialização
        // Kit Fluent (WinUI 3): fontes, ícones, tema e cor de destaque, uma vez só.
        appearance::install(&cc.egui_ctx, &history);

        Self::from_history(history, history_path, history_fallback_path)
    }

    pub(crate) fn from_history(
        history: AppHistory,
        history_path: PathBuf,
        history_fallback_path: Option<PathBuf>,
    ) -> Self {
        let current_encoding = search::encoding::TextEncoding::parse(&history.file_encoding)
            .as_str()
            .to_string();

        let current_ignored = history.ignored_extensions.clone();

        Self {
            current_ignored,
            current_folder: history.folder_paths.first().cloned().unwrap_or_default(),
            current_types: history.file_types.first().cloned().unwrap_or_default(),
            current_search: history.search_texts.first().cloned().unwrap_or_default(),
            current_encoding,
            focus_search_once: true,
            history,
            history_path,
            history_fallback_path,
            is_searching: false,
            status_text: "Pronto.".to_string(),
            files_visited: 0,
            files_total: 0,
            files_total_final: false,
            cancel_flag: Arc::new(AtomicBool::new(false)),
            receiver: None,
            export_results: Arc::new(Vec::new()),
            exporting: None,
            display_rows: Vec::new(),
        }
    }

    fn save_history(&mut self, width: f32, height: f32) {
        self.history.window_width = width;
        self.history.window_height = height;
        self.history.file_encoding = self.current_encoding.clone();
        self.history.ignored_extensions = self.current_ignored.trim().to_string();

        update_list(&mut self.history.folder_paths, &self.current_folder);
        update_list(&mut self.history.file_types, &self.current_types);
        update_list(&mut self.history.search_texts, &self.current_search);

        history::save_history(
            &self.history,
            &self.history_path,
            self.history_fallback_path.as_deref(),
        );
    }

    fn append_result_rows(&mut self, file_idx: usize) {
        let line_count = self.export_results[file_idx].lines.len();
        self.display_rows.push(RowType::FileHeader(file_idx));
        for line_idx in 0..line_count {
            self.display_rows
                .push(RowType::MatchLine(file_idx, line_idx));
        }
        self.display_rows.push(RowType::Blank);
    }

    fn rebuild_display_rows(&mut self) {
        self.display_rows.clear();
        for f_idx in 0..self.export_results.len() {
            self.append_result_rows(f_idx);
        }
    }

    pub(super) fn start_search(&mut self, ctx: egui::Context) {
        if self.is_searching || self.is_exporting() {
            return;
        }

        let folder = self.current_folder.trim().to_string();
        let cancel_flag = Arc::new(AtomicBool::new(false));
        let req = SearchRequest {
            folder: folder.clone(),
            file_types: self.current_types.clone(),
            search_term: self.current_search.clone(),
            encoding_name: self.current_encoding.clone(),
            ignored_extensions: self.current_ignored.clone(),
        };

        let receiver = match search::spawn_search(req, cancel_flag.clone(), move || {
            ctx.request_repaint();
        }) {
            Ok(rx) => rx,
            Err(err) => {
                self.status_text = err;
                return;
            }
        };

        // Salva os termos no histórico imediatamente ao iniciar busca válida
        update_list(&mut self.history.folder_paths, &folder);
        update_list(&mut self.history.file_types, &self.current_types);
        update_list(&mut self.history.search_texts, &self.current_search);

        self.is_searching = true;
        self.status_text = "Buscando arquivos...".to_string();
        self.files_visited = 0;
        self.files_total = 0;
        self.files_total_final = false;
        // Libera a memória da busca anterior (resultados + linhas da tela) em
        // segundo plano e devolve as páginas ao sistema operacional.
        let old_results = std::mem::replace(&mut self.export_results, Arc::new(Vec::new()));
        let old_rows = std::mem::take(&mut self.display_rows);
        crate::memory::drop_in_background((old_results, old_rows));
        self.cancel_flag = cancel_flag;
        self.receiver = Some(receiver);
    }

    pub(super) fn is_exporting(&self) -> bool {
        self.exporting.is_some()
    }

    pub(super) fn export_to_file(&mut self, include_lines: bool, ctx: egui::Context) {
        if self.export_results.is_empty() || self.is_exporting() {
            return;
        }

        let default_name = if include_lines {
            "Resultado_Completo.txt"
        } else {
            "Lista_de_Arquivos.txt"
        };

        if let Some(path) = rfd::FileDialog::new()
            .add_filter("Arquivo de Texto", &["txt"])
            .set_file_name(default_name)
            .save_file()
        {
            // Grava em segundo plano: com milhões de linhas a tela não congela
            let results = Arc::clone(&self.export_results);
            let (tx, rx) = mpsc::channel();
            self.status_text = format!("Exportando para {}...", path.display());
            self.exporting = Some(rx);
            std::thread::spawn(move || {
                let started = std::time::Instant::now();
                let msg = match export::write_results_to_path(&path, &results, include_lines) {
                    Ok(()) => format!(
                        "Exportado com sucesso em {:.2} s: {}",
                        started.elapsed().as_secs_f32(),
                        path.display()
                    ),
                    Err(err) => format!("Erro ao exportar arquivo: {err}"),
                };
                let _ = tx.send(msg);
                ctx.request_repaint();
            });
        }
    }

    fn poll_export(&mut self) {
        if let Some(rx) = &self.exporting
            && let Ok(msg) = rx.try_recv()
        {
            self.status_text = msg;
            self.exporting = None;
        }
    }

    fn process_search_messages(&mut self) {
        let mut finished = false;
        let mut pending_messages = Vec::new();
        if let Some(receiver) = &self.receiver {
            while let Ok(msg) = receiver.try_recv() {
                pending_messages.push(msg);
            }
        }

        for msg in pending_messages {
            match msg {
                SearchMessage::Progress {
                    visited,
                    total,
                    total_final,
                    processed,
                    found,
                    skipped_binary,
                } => {
                    self.files_visited = visited;
                    self.files_total = total;
                    self.files_total_final = total_final;
                    if skipped_binary > 0 {
                        self.status_text = format!(
                            "Buscando... Lidos: {processed} texto | Ignorados: {skipped_binary} | Com ocorrências: {found}"
                        );
                    } else {
                        self.status_text = format!(
                            "Buscando... Lidos: {processed} texto | Com ocorrências: {found}"
                        );
                    }
                }
                SearchMessage::Result(res) => {
                    let f_idx = self.export_results.len();
                    Arc::make_mut(&mut self.export_results).push(res);
                    self.append_result_rows(f_idx);
                }
                SearchMessage::Finished {
                    total_time,
                    visited,
                    total,
                    processed,
                    found,
                    skipped_binary,
                    cancelled,
                } => {
                    self.is_searching = false;
                    finished = true;
                    self.files_visited = visited;
                    self.files_total = total;
                    self.files_total_final = true;

                    // Ordena os resultados por caminho de arquivo ao concluir
                    Arc::make_mut(&mut self.export_results)
                        .sort_by(|a, b| a.file_path.cmp(&b.file_path));
                    self.rebuild_display_rows();

                    let bin_info = if skipped_binary > 0 {
                        format!(" ({skipped_binary} binários/outros ignorados)")
                    } else {
                        String::new()
                    };

                    if cancelled {
                        self.status_text = format!(
                            "Busca interrompida. Lidos: {processed} texto{bin_info} | Encontrados: {found}."
                        );
                    } else {
                        self.status_text = format!(
                            "Pronto! {found} arquivos encontrados em {processed} lidos{bin_info}. Tempo total: {total_time}"
                        );
                    }
                }
            }
        }

        if finished {
            self.receiver = None;
        }
    }
}

impl eframe::App for FindTextApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        crate::fluent::begin(ui); // sincroniza o tema e pinta o fundo da janela
        self.process_search_messages();
        self.poll_export();

        let _ = self.render_top_panel(ui);
        self.render_status_bar(ui);
        self.render_results_panel(ui);

        let ctx = ui.ctx();
        if ctx.input(|i| i.viewport().close_requested()) {
            let rect = ctx.content_rect();
            self.save_history(rect.width(), rect.height());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{DEFAULT_HEIGHT, DEFAULT_WIDTH, MIN_HEIGHT, MIN_WIDTH};
    use controls_panel::FIELD_HEIGHT;

    /// Contexto de teste com o kit instalado (fontes e ícones), como no app.
    fn test_ctx() -> egui::Context {
        let ctx = egui::Context::default();
        appearance::install(&ctx, &AppHistory::default());
        ctx
    }

    #[test]
    fn top_panel_buttons_are_fully_visible_without_clipping() {
        for (w, h) in [(MIN_WIDTH, MIN_HEIGHT), (DEFAULT_WIDTH, DEFAULT_HEIGHT)] {
            let ctx = test_ctx();
            let mut app = FindTextApp::from_history(
                AppHistory::default(),
                PathBuf::from("history.json"),
                None,
            );

            let mut rects = None;
            for _ in 0..2 {
                let raw_input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(w, h),
                    )),
                    ..Default::default()
                };
                let mut output = ctx.run_ui(raw_input, |ui| {
                    rects = Some(app.render_top_panel(ui));
                });
                output.textures_delta.clear();
            }

            let rects = rects.expect("top panel rects");
            let panel = rects.panel;

            for (name, rect) in [
                ("folder_text", rects.folder_text),
                ("folder_combo", rects.folder_combo),
                ("browse_button", rects.browse_button),
                ("types_text", rects.types_text),
                ("types_combo", rects.types_combo),
                ("search_text", rects.search_text),
                ("search_combo", rects.search_combo),
                ("ignored_text", rects.ignored_text),
                ("ignored_reset", rects.ignored_reset),
            ] {
                assert!(
                    rect.right() <= panel.right() + 0.5,
                    "{name} cortado à direita em {w}x{h}: {rect:?} vs panel {panel:?}"
                );
                assert!(
                    rect.left() >= panel.left() - 0.5,
                    "{name} fora à esquerda em {w}x{h}: {rect:?} vs panel {panel:?}"
                );
                assert!(
                    rect.top() >= panel.top() - 0.5 && rect.bottom() <= panel.bottom() + 0.5,
                    "{name} cortado verticalmente em {w}x{h}: {rect:?} vs panel {panel:?}"
                );
            }

            for (name, rect) in [
                ("folder_combo", rects.folder_combo),
                ("types_combo", rects.types_combo),
                ("search_combo", rects.search_combo),
            ] {
                assert!(
                    (rect.height() - FIELD_HEIGHT).abs() <= 1.0,
                    "{name} com altura diferente de {FIELD_HEIGHT} em {w}x{h}: {}",
                    rect.height()
                );
            }

            assert!(
                rects.folder_text.right() <= rects.folder_combo.left() + 0.5,
                "folder_text sobrepõe folder_combo em {w}x{h}: {:?} vs {:?}",
                rects.folder_text,
                rects.folder_combo
            );
            assert!(
                rects.folder_combo.right() <= rects.browse_button.left() + 0.5,
                "folder_combo sobrepõe browse_button em {w}x{h}: {:?} vs {:?}",
                rects.folder_combo,
                rects.browse_button
            );
            assert!(
                rects.types_text.right() <= rects.types_combo.left() + 0.5,
                "types_text sobrepõe types_combo em {w}x{h}: {:?} vs {:?}",
                rects.types_text,
                rects.types_combo
            );
            assert!(
                rects.ignored_text.right() <= rects.ignored_reset.left() + 0.5
                    && rects.ignored_text.width() > 500.0,
                "ignored_text sobrepõe o botão ou ficou estreito em {w}x{h}: {:?} vs {:?}",
                rects.ignored_text,
                rects.ignored_reset
            );
            assert!(
                rects.search_text.right() <= rects.search_combo.left() + 0.5,
                "search_text sobrepõe search_combo em {w}x{h}: {:?} vs {:?}",
                rects.search_text,
                rects.search_combo
            );

            // Grade: todos os campos de texto começam e terminam no mesmo ponto
            for (name, rect) in [
                ("types_text", rects.types_text),
                ("ignored_text", rects.ignored_text),
                ("search_text", rects.search_text),
            ] {
                assert!(
                    (rect.left() - rects.folder_text.left()).abs() <= 0.5
                        && (rect.right() - rects.folder_text.right()).abs() <= 0.5,
                    "{name} desalinhado do campo Pasta em {w}x{h}: {rect:?} vs {:?}",
                    rects.folder_text
                );
            }
            // ... e a coluna de acessórios termina na mesma borda direita
            for (name, rect) in [
                ("types_combo", rects.types_combo),
                ("ignored_reset", rects.ignored_reset),
                ("search_combo", rects.search_combo),
            ] {
                assert!(
                    (rect.right() - rects.browse_button.right()).abs() <= 0.5,
                    "{name} com borda direita diferente em {w}x{h}: {rect:?} vs {:?}",
                    rects.browse_button
                );
            }

            assert!(
                rects.folder_text.width() > 500.0
                    && rects.types_text.width() > 500.0
                    && rects.search_text.width() > 500.0,
                "TextEdit não expandiu adequadamente em {w}x{h}: folder={}, types={}, search={}",
                rects.folder_text.width(),
                rects.types_text.width(),
                rects.search_text.width()
            );
        }
    }

    #[test]
    fn editable_combobox_popup_opens_with_full_field_width() {
        let ctx = test_ctx();
        let history = AppHistory {
            folder_paths: vec![
                "/home/germano/projetos/rust".to_string(),
                "/tmp/teste".to_string(),
            ],
            ..Default::default()
        };
        let mut app = FindTextApp::from_history(history, PathBuf::from("history.json"), None);
        let screen =
            egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(DEFAULT_WIDTH, DEFAULT_HEIGHT));

        let mut rects = None;
        for _ in 0..2 {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ui| {
                    rects = Some(app.render_top_panel(ui));
                },
            );
            out.textures_delta.clear();
        }

        let click_pos = rects.as_ref().expect("rects").folder_combo.center();

        for pressed in [true, false] {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events: vec![
                        egui::Event::PointerMoved(click_pos),
                        egui::Event::PointerButton {
                            pos: click_pos,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ],
                    ..Default::default()
                },
                |ui| {
                    rects = Some(app.render_top_panel(ui));
                },
            );
            out.textures_delta.clear();
        }

        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| {
                rects = Some(app.render_top_panel(ui));
            },
        );
        out.textures_delta.clear();

        let rects = rects.expect("rects após clique");
        let popup_rect = rects
            .folder_popup
            .expect("Popup do EditableComboBox deveria estar aberto após clicar na seta");

        assert!(
            popup_rect.top() >= rects.folder_text.bottom() - 1.0,
            "Popup deveria abrir abaixo do campo: popup={popup_rect:?}, field={:?}",
            rects.folder_text
        );
        assert!(
            popup_rect.width() >= rects.folder_text.width(),
            "Popup deveria abrir com largura total do campo: popup_w={}, field_w={}",
            popup_rect.width(),
            rects.folder_text.width()
        );
    }
}
