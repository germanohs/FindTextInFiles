pub mod binary;
pub mod encoding;
pub mod file_search;
pub mod filter;
mod matcher;
mod streaming;

use crate::models::{FileSearchResult, SearchMessage};
use binary::IgnoredExtensions;
use encoding::TextEncoding;
use file_search::{FileOutcome, search_file};
use filter::FileFilter;
use matcher::Matcher;
use rayon::prelude::*;
use regex::{Regex, RegexBuilder};
use std::io::BufRead;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};
use std::time::Instant;
use walkdir::WalkDir;

pub(crate) const MAX_LINE_BYTES: usize = 16 * 1024 * 1024; // 16 MB por linha (proteção contra OOM)

pub struct SearchRequest {
    pub folder: String,
    pub file_types: String,
    pub search_term: String,
    pub encoding_name: String,
    pub ignored_extensions: String,
}

pub fn build_search_regex(search_term: &str) -> Result<Regex, regex::Error> {
    RegexBuilder::new(&regex::escape(search_term))
        .case_insensitive(true)
        .unicode(!search_term.is_ascii())
        .build()
}

pub fn read_line_limited<R: BufRead>(
    reader: &mut R,
    out: &mut Vec<u8>,
    max_bytes: usize,
) -> std::io::Result<usize> {
    out.clear();
    let mut total_read = 0usize;

    loop {
        let available = reader.fill_buf()?;
        if available.is_empty() {
            return Ok(total_read);
        }

        let (consume_len, found_newline) = match memchr::memchr(b'\n', available) {
            Some(pos) => (pos + 1, true),
            None => (available.len(), false),
        };

        if out.len() < max_bytes {
            let remaining_cap = max_bytes - out.len();
            let copy_len = consume_len.min(remaining_cap);
            out.extend_from_slice(&available[..copy_len]);
        }

        reader.consume(consume_len);
        total_read += consume_len;

        if found_newline {
            return Ok(total_read);
        }
    }
}

pub fn spawn_search(
    req: SearchRequest,
    cancel_flag: Arc<AtomicBool>,
    on_update: impl Fn() + Send + Sync + 'static,
) -> Result<mpsc::Receiver<SearchMessage>, String> {
    let folder = req.folder.trim().to_string();
    if folder.is_empty() || req.search_term.trim().is_empty() {
        return Err("Pasta ou texto de busca inválidos.".to_string());
    }

    let folder_path = Path::new(&folder);
    if !folder_path.exists() || !folder_path.is_dir() {
        return Err(format!("Pasta não encontrada ou inválida: {folder}"));
    }

    let encoding = TextEncoding::parse(&req.encoding_name);
    let matcher = Matcher::for_encoding(&req.search_term, encoding)
        .map_err(|err| format!("Erro ao preparar busca: {err}"))?;

    let file_filter = FileFilter::parse(&req.file_types);
    let ignored_extensions = IgnoredExtensions::parse(&req.ignored_extensions);

    let (sender, receiver) = mpsc::channel();

    // Motor de busca paralelo em background (Walkdir + Rayon streaming)
    std::thread::spawn(move || {
        let start_time = Instant::now();
        let visited_count = AtomicUsize::new(0);
        let processed_count = AtomicUsize::new(0);
        let found_count = AtomicUsize::new(0);
        let skipped_binary_count = AtomicUsize::new(0);
        // Total de arquivos da busca: contado durante a própria varredura de pastas
        // (sem passada extra). `walk_done` indica que o total já é definitivo.
        let total_count = AtomicUsize::new(0);
        let walk_done = AtomicBool::new(false);
        // Um clone do termo compilado por thread: clonar só copia um Arc e dá a
        // cada thread o seu cache de regex (sem disputa entre as threads).
        let matchers: Vec<Matcher> = (0..rayon::current_num_threads().max(1))
            .map(|_| matcher.clone())
            .collect();

        let report_progress = || {
            let visited = visited_count.fetch_add(1, Ordering::Relaxed) + 1;
            if visited.is_multiple_of(50) {
                let _ = sender.send(SearchMessage::Progress {
                    visited,
                    total: total_count.load(Ordering::Relaxed),
                    total_final: walk_done.load(Ordering::Relaxed),
                    processed: processed_count.load(Ordering::Relaxed),
                    found: found_count.load(Ordering::Relaxed),
                    skipped_binary: skipped_binary_count.load(Ordering::Relaxed),
                });
                on_update();
            }
        };

        // A varredura de pastas roda numa thread própria e termina em poucos
        // milissegundos, então o total de arquivos da busca fica conhecido logo
        // no início. Os caminhos vão por um canal para os workers do Rayon, em
        // lotes de 64 (menos envios no canal); cada worker livre pega o próximo
        // arquivo do lote, como antes.
        const BATCH: usize = 64;
        let (path_tx, path_rx) = mpsc::channel::<Vec<std::path::PathBuf>>();
        std::thread::scope(|scope| {
            scope.spawn(|| {
                let mut batch = Vec::with_capacity(BATCH);
                let mut last_send = Instant::now();
                for entry in WalkDir::new(&folder).into_iter() {
                    if cancel_flag.load(Ordering::Relaxed) {
                        break;
                    }
                    // Antes de descer numa pasta (opendir pode demorar em rede ou
                    // disco frio), não segura lote parcial.
                    let entering_dir = entry.as_ref().is_ok_and(|e| e.file_type().is_dir());
                    if let Ok(e) = entry
                        && e.file_type().is_file()
                        && file_filter.matches(e.path())
                    {
                        total_count.fetch_add(1, Ordering::Relaxed);
                        batch.push(e.into_path());
                    }
                    // Lote cheio, ou parcial esperando há 20 ms (varredura lenta
                    // ou filtro raro): os primeiros resultados não esperam a varredura.
                    if batch.len() == BATCH
                        || (!batch.is_empty()
                            && (entering_dir || last_send.elapsed().as_millis() >= 20))
                    {
                        if path_tx
                            .send(std::mem::replace(&mut batch, Vec::with_capacity(BATCH)))
                            .is_err()
                        {
                            break;
                        }
                        last_send = Instant::now();
                    }
                }
                if !batch.is_empty() {
                    let _ = path_tx.send(batch);
                }
                walk_done.store(true, Ordering::Relaxed);
                drop(path_tx);
            });

            path_rx
                .into_iter()
                .flatten()
                .par_bridge()
                .for_each(|file_path| {
                    let matcher =
                        &matchers[rayon::current_thread_index().unwrap_or(0) % matchers.len()];
                    if cancel_flag.load(Ordering::Relaxed) {
                        return;
                    }

                    // Camada 1: ignora extensões conhecidamente não-texto antes de abrir o arquivo
                    if ignored_extensions.matches(&file_path) {
                        skipped_binary_count.fetch_add(1, Ordering::Relaxed);
                        report_progress();
                        return;
                    }

                    // Camadas 2 e 3: leitura em bloco + detecção de binário + pré-filtro
                    let (outcome, modified) =
                        search_file(&file_path, matcher, encoding, &cancel_flag);
                    let found_lines = match outcome {
                        FileOutcome::Unreadable => {
                            report_progress();
                            return;
                        }
                        FileOutcome::Cancelled => return,
                        FileOutcome::Binary => {
                            skipped_binary_count.fetch_add(1, Ordering::Relaxed);
                            report_progress();
                            return;
                        }
                        FileOutcome::Empty => {
                            processed_count.fetch_add(1, Ordering::Relaxed);
                            report_progress();
                            return;
                        }
                        FileOutcome::Text(lines) => lines,
                    };

                    if cancel_flag.load(Ordering::Relaxed) {
                        return;
                    }

                    processed_count.fetch_add(1, Ordering::Relaxed);
                    report_progress();

                    if !found_lines.is_empty() {
                        let found_now = found_count.fetch_add(1, Ordering::Relaxed) + 1;
                        let _ = sender.send(SearchMessage::Result(FileSearchResult {
                            file_path: file_path.to_string_lossy().into_owned(),
                            modified,
                            lines: found_lines,
                        }));
                        // Atualiza imediatamente os primeiros resultados e em lotes depois
                        if found_now <= 25 || found_now.is_multiple_of(10) {
                            on_update();
                        }
                    }
                });
        });

        let cancelled = cancel_flag.load(Ordering::Relaxed);
        let duration = start_time.elapsed();
        let total_time = format!(
            "{:02}:{:02}:{:02}.{:03}",
            duration.as_secs() / 3600,
            (duration.as_secs() / 60) % 60,
            duration.as_secs() % 60,
            duration.subsec_millis()
        );

        let _ = sender.send(SearchMessage::Finished {
            total_time,
            visited: visited_count.load(Ordering::Relaxed),
            total: total_count.load(Ordering::Relaxed),
            processed: processed_count.load(Ordering::Relaxed),
            found: found_count.load(Ordering::Relaxed),
            skipped_binary: skipped_binary_count.load(Ordering::Relaxed),
            cancelled,
        });
        on_update();

        // Os buffers de leitura dos arquivos já foram liberados: devolve
        // essas páginas ao sistema operacional.
        crate::memory::release_unused();
    });

    Ok(receiver)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn limited_line_reader_caps_oversized_lines() {
        let data = b"linha muito longa sem quebra\nsegunda\n";
        let mut cursor = Cursor::new(&data[..]);
        let mut buf = Vec::new();

        let n1 = read_line_limited(&mut cursor, &mut buf, 10).unwrap();
        assert_eq!(n1, 29);
        assert_eq!(buf.len(), 10);
        assert_eq!(&buf, b"linha muit");

        let n2 = read_line_limited(&mut cursor, &mut buf, 10).unwrap();
        assert_eq!(n2, 8);
        assert_eq!(&buf, b"segunda\n");
    }

    #[test]
    fn search_result_carries_file_modification_time() {
        let dir = std::env::temp_dir().join(format!("ftif_mtime_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("nota.txt");
        std::fs::write(&path, "primeira\nlinha com alvo aqui\n").unwrap();
        let when = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000);
        std::fs::File::options()
            .write(true)
            .open(&path)
            .and_then(|f| f.set_modified(when))
            .unwrap();

        let req = SearchRequest {
            folder: dir.to_string_lossy().into_owned(),
            file_types: String::new(),
            search_term: "alvo".to_string(),
            encoding_name: String::new(),
            ignored_extensions: String::new(),
        };
        let rx = spawn_search(req, Arc::new(AtomicBool::new(false)), || {}).unwrap();
        let found: Vec<FileSearchResult> = rx
            .iter()
            .filter_map(|msg| match msg {
                SearchMessage::Result(res) => Some(res),
                _ => None,
            })
            .collect();
        let _ = std::fs::remove_dir_all(&dir);

        assert_eq!(found.len(), 1);
        assert_eq!(found[0].modified, Some(when));
        assert_eq!(found[0].lines[0].line_number, 2);
    }
}
