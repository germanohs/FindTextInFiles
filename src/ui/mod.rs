mod appearance;
mod controls_panel;
mod pages;
mod results_panel;
mod status;
mod status_bar;
#[cfg(test)]
mod tests;

use crate::export;
use crate::fluent::{NavItem, NavState, content_layer, icon, nav_view, t};
use crate::history::{self, AppHistory, update_list};
use crate::models::{FileSearchResult, RowType, SearchMessage};
use crate::search::{self, SearchRequest};
use eframe::egui;
use status::Status;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, mpsc};

/// Largura do painel de navegação aberto (rótulos curtos).
const NAV_W: f32 = 240.0;

/// Páginas da navegação.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Page {
    Busca,
    Configuracoes,
    Sobre,
}

/// Diálogo nativo aberto numa thread (ele espera o usuário; a tela não).
#[derive(Clone, Copy, Debug)]
pub(super) enum PendingDialog {
    Folder,
    Export { include_lines: bool },
}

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

    // Navegação
    nav: NavState,
    pub(super) page: Page,
    pub(super) dialog: Option<(PendingDialog, mpsc::Receiver<Option<PathBuf>>)>,

    // Estado da Busca
    pub(super) is_searching: bool,
    status: Status,
    /// O estado atual também aparece como InfoBar (até o usuário fechar).
    pub(super) notice_open: bool,
    pub(super) files_visited: usize,
    pub(super) files_total: usize,
    pub(super) files_total_final: bool,
    pub(super) cancel_flag: Arc<AtomicBool>,
    receiver: Option<mpsc::Receiver<SearchMessage>>,

    // Resultados
    /// Compartilhado (Arc) para a exportação rodar em segundo plano sem copiar.
    pub(super) export_results: Arc<Vec<FileSearchResult>>,
    /// Exportação em andamento (thread separada; a tela continua respondendo).
    exporting: Option<mpsc::Receiver<Status>>,
    /// Ordenação dos resultados no fim da busca (thread separada) e o estado
    /// final a mostrar quando ela terminar.
    sorting: Option<(mpsc::Receiver<SortedRows>, Status)>,
    pub(super) display_rows: Vec<RowType>,
}

/// Ordem dos arquivos por caminho (posições no vetor atual) e as linhas da tela
/// já nessa ordem.
type SortedRows = (Vec<usize>, Vec<RowType>);

/// Calcula a ordem por caminho sem mexer nos resultados (roda fora da tela).
/// As linhas devolvidas apontam para as posições depois de `apply_order`.
fn sorted_rows(results: &[FileSearchResult]) -> SortedRows {
    let mut order: Vec<usize> = (0..results.len()).collect();
    order.sort_by(|&a, &b| results[a].file_path.cmp(&results[b].file_path));
    let lines: usize = results.iter().map(|r| r.lines.len() + 2).sum();
    let mut rows = Vec::with_capacity(lines);
    for (new_idx, &old_idx) in order.iter().enumerate() {
        rows.push(RowType::FileHeader(new_idx));
        rows.extend((0..results[old_idx].lines.len()).map(|l| RowType::MatchLine(new_idx, l)));
        rows.push(RowType::Blank);
    }
    (order, rows)
}

/// Reordena `items` conforme `order` (só move, não copia nem compara).
fn apply_order<T>(items: Vec<T>, order: &[usize]) -> Vec<T> {
    let mut slots: Vec<Option<T>> = items.into_iter().map(Some).collect();
    order.iter().filter_map(|&i| slots[i].take()).collect()
}

impl FindTextApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        history: AppHistory,
        history_path: PathBuf,
        history_fallback_path: Option<PathBuf>,
    ) -> Self {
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
            nav: NavState {
                collapsed: history.nav_collapsed,
                ..Default::default()
            },
            page: Page::Busca,
            dialog: None,
            history,
            history_path,
            history_fallback_path,
            is_searching: false,
            status: Status::Ready,
            notice_open: false,
            files_visited: 0,
            files_total: 0,
            files_total_final: false,
            cancel_flag: Arc::new(AtomicBool::new(false)),
            receiver: None,
            export_results: Arc::new(Vec::new()),
            exporting: None,
            sorting: None,
            display_rows: Vec::new(),
        }
    }

    fn save_history(&mut self, width: f32, height: f32) {
        self.history.window_width = width;
        self.history.window_height = height;
        self.history.file_encoding = self.current_encoding.clone();
        self.history.ignored_extensions = self.current_ignored.trim().to_string();
        self.history.nav_collapsed = self.nav.collapsed;

        update_list(&mut self.history.folder_paths, &self.current_folder);
        update_list(&mut self.history.file_types, &self.current_types);
        update_list(&mut self.history.search_texts, &self.current_search);

        history::save_history(
            &self.history,
            &self.history_path,
            self.history_fallback_path.as_deref(),
        );
    }

    fn set_status(&mut self, status: Status) {
        self.notice_open = status.notice().is_some();
        self.status = status;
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

    pub(super) fn start_search(&mut self, ctx: egui::Context) {
        if self.is_searching || self.is_exporting() || self.dialog.is_some() {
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
                self.set_status(Status::SearchFailed(err));
                return;
            }
        };

        // Salva os termos no histórico imediatamente ao iniciar busca válida
        update_list(&mut self.history.folder_paths, &folder);
        update_list(&mut self.history.file_types, &self.current_types);
        update_list(&mut self.history.search_texts, &self.current_search);

        self.is_searching = true;
        self.set_status(Status::Starting);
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

    /// Abre o seletor de pasta ou o "Salvar como" numa thread e guarda o
    /// canal da resposta (lido em `poll_dialog`).
    pub(super) fn open_dialog(&mut self, kind: PendingDialog, ctx: egui::Context) {
        if self.dialog.is_some() {
            return;
        }
        // Textos lidos agora, no idioma em uso (`t` devolve `&'static str`)
        let filter = t("Arquivo de texto", "Text file");
        let file_name = match kind {
            PendingDialog::Export {
                include_lines: true,
            } => t("Resultado_Completo.txt", "Full_Results.txt"),
            _ => t("Lista_de_Arquivos.txt", "File_List.txt"),
        };
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let picked = match kind {
                PendingDialog::Folder => rfd::FileDialog::new().pick_folder(),
                PendingDialog::Export { .. } => rfd::FileDialog::new()
                    .add_filter(filter, &["txt"])
                    .set_file_name(file_name)
                    .save_file(),
            };
            let _ = tx.send(picked);
            ctx.request_repaint();
        });
        self.dialog = Some((kind, rx));
    }

    fn poll_dialog(&mut self, ctx: &egui::Context) {
        let Some((kind, rx)) = &self.dialog else {
            return;
        };
        let picked = match rx.try_recv() {
            Ok(picked) => picked,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => None,
        };
        let kind = *kind;
        self.dialog = None;
        // Cancelar o diálogo não muda nada
        let Some(path) = picked else {
            return;
        };
        match kind {
            PendingDialog::Folder => self.current_folder = path.to_string_lossy().into_owned(),
            PendingDialog::Export { include_lines } => {
                self.export_to_file(path, include_lines, ctx.clone());
            }
        }
    }

    fn export_to_file(&mut self, path: PathBuf, include_lines: bool, ctx: egui::Context) {
        if self.export_results.is_empty() || self.is_exporting() {
            return;
        }
        // Grava em segundo plano: com milhões de linhas a tela não congela
        let results = Arc::clone(&self.export_results);
        let (tx, rx) = mpsc::channel();
        self.set_status(Status::Exporting(path.clone()));
        self.exporting = Some(rx);
        std::thread::spawn(move || {
            let started = std::time::Instant::now();
            let status = match export::write_results_to_path(&path, &results, include_lines) {
                Ok(()) => Status::Exported {
                    path,
                    secs: started.elapsed().as_secs_f64(),
                },
                Err(err) => Status::ExportFailed(err.to_string()),
            };
            let _ = tx.send(status);
            ctx.request_repaint();
        });
    }

    fn poll_export(&mut self) {
        let Some(rx) = &self.exporting else {
            return;
        };
        match rx.try_recv() {
            Ok(status) => {
                self.set_status(status);
                self.exporting = None;
            }
            Err(mpsc::TryRecvError::Empty) => {}
            // A thread morreu sem responder: libera os botões
            Err(mpsc::TryRecvError::Disconnected) => self.exporting = None,
        }
    }

    /// Recebe a ordenação do fim da busca: reordena os resultados, troca as
    /// linhas da tela e só então encerra a busca.
    fn poll_sort(&mut self) {
        let Some((rx, _)) = &self.sorting else {
            return;
        };
        let sorted = match rx.try_recv() {
            Ok(sorted) => Some(sorted),
            Err(mpsc::TryRecvError::Empty) => return,
            // A thread morreu: fica a ordem de chegada (as linhas continuam válidas)
            Err(mpsc::TryRecvError::Disconnected) => None,
        };
        let Some((_, status)) = self.sorting.take() else {
            return;
        };
        if let Some((order, rows)) = sorted {
            let results = Arc::make_mut(&mut self.export_results);
            *results = apply_order(std::mem::take(results), &order);
            self.display_rows = rows;
        }
        self.is_searching = false;
        self.set_status(status);
    }

    fn process_search_messages(&mut self, ctx: &egui::Context) {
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
                    self.set_status(Status::Searching {
                        processed,
                        found,
                        skipped: skipped_binary,
                    });
                }
                SearchMessage::Result(res) => {
                    let f_idx = self.export_results.len();
                    Arc::make_mut(&mut self.export_results).push(res);
                    self.append_result_rows(f_idx);
                }
                SearchMessage::Finished {
                    elapsed,
                    visited,
                    total,
                    processed,
                    found,
                    skipped_binary,
                    cancelled,
                } => {
                    finished = true;
                    self.files_visited = visited;
                    self.files_total = total;
                    self.files_total_final = true;

                    // Ordena por caminho numa thread: com muitos arquivos a tela
                    // não congela. A busca só termina (botões, estado) em `poll_sort`.
                    let status = Status::Finished {
                        processed,
                        found,
                        skipped: skipped_binary,
                        elapsed,
                        cancelled,
                    };
                    let results = Arc::clone(&self.export_results);
                    let (tx, rx) = mpsc::channel();
                    let ctx = ctx.clone();
                    std::thread::spawn(move || {
                        let sorted = sorted_rows(&results);
                        // Solta a cópia antes de responder: a tela reordena sem copiar
                        drop(results);
                        let _ = tx.send(sorted);
                        ctx.request_repaint();
                    });
                    self.sorting = Some((rx, status));
                }
            }
        }

        if finished {
            self.receiver = None;
        }
    }
}

impl FindTextApp {
    /// Navegação, barra de status e a página atual, na ordem do WinUI:
    /// painéis da camada base primeiro, camada de conteúdo por último.
    /// Devolve os retângulos do formulário quando a página é "Buscar".
    fn draw(&mut self, ui: &mut egui::Ui) -> Option<controls_panel::TopPanelRects> {
        let items = [NavItem {
            page: Page::Busca,
            icon: icon::MAGNIFYING_GLASS,
            label: t("Buscar", "Search"),
        }];
        let footer = [
            NavItem {
                page: Page::Configuracoes,
                icon: icon::GEAR,
                label: t("Configurações", "Settings"),
            },
            NavItem {
                page: Page::Sobre,
                icon: icon::INFO,
                label: t("Sobre", "About"),
            },
        ];
        nav_view(ui, &mut self.nav, NAV_W, &mut self.page, &items, &footer);
        self.render_status_bar(ui);
        content_layer(ui, |ui| match self.page {
            Page::Busca => Some(self.render_search_page(ui)),
            Page::Configuracoes => {
                self.render_settings_page(ui);
                None
            }
            Page::Sobre => {
                self.render_about_page(ui);
                None
            }
        })
    }
}

impl eframe::App for FindTextApp {
    /// Grava a configuração ao fechar. Fica em `logic` porque, com a janela
    /// minimizada ou oculta, o eframe não chama `ui` e nada seria gravado.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if ctx.input(|i| i.viewport().close_requested()) {
            let rect = ctx.content_rect();
            self.save_history(rect.width(), rect.height());
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        crate::fluent::begin(ui); // sincroniza o tema e pinta o fundo da janela
        self.process_search_messages(&ui.ctx().clone());
        self.poll_sort();
        self.poll_export();
        self.poll_dialog(&ui.ctx().clone());

        let _ = self.draw(ui);
    }
}
