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
use ignore::{WalkBuilder, WalkState};
use matcher::Matcher;
use regex::{Regex, RegexBuilder};
use std::io::BufRead;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};
use std::time::Instant;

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

/// Por que a busca não pôde começar. A interface monta a frase no idioma em uso.
#[derive(Debug, Clone, PartialEq)]
pub enum SearchError {
    /// Pasta ou texto de busca vazios.
    InvalidInput,
    /// A pasta (já sem espaços nas pontas) não existe ou não é uma pasta.
    FolderNotFound(String),
    /// Falha ao compilar o termo de busca (mensagem do motor de regex).
    Prepare(String),
}

/// Espera antes de contar o total de arquivos para a barra de progresso.
const TOTAL_COUNT_DELAY_MS: u64 = 300;

pub fn spawn_search(
    req: SearchRequest,
    cancel_flag: Arc<AtomicBool>,
    on_update: impl Fn() + Send + Sync + 'static,
) -> Result<mpsc::Receiver<SearchMessage>, SearchError> {
    let folder = req.folder.trim().to_string();
    if folder.is_empty() || req.search_term.trim().is_empty() {
        return Err(SearchError::InvalidInput);
    }

    let folder_path = Path::new(&folder);
    if !folder_path.exists() || !folder_path.is_dir() {
        return Err(SearchError::FolderNotFound(folder));
    }

    let encoding = TextEncoding::parse(&req.encoding_name);
    let matcher = Arc::new(
        Matcher::for_encoding(&req.search_term, encoding)
        .map_err(|err| SearchError::Prepare(err.to_string()))?,
    );

    let file_filter = Arc::new(FileFilter::parse(&req.file_types));
    let ignored_extensions = Arc::new(IgnoredExtensions::parse(&req.ignored_extensions));
    let on_update = Arc::new(on_update);

    let (sender, receiver) = mpsc::channel();

    // Motor de busca paralelo em background (WalkParallel + SIMD + mmap)
    std::thread::spawn(move || {
        let start_time = Instant::now();
        let visited_count = Arc::new(AtomicUsize::new(0));
        let processed_count = Arc::new(AtomicUsize::new(0));
        let found_count = Arc::new(AtomicUsize::new(0));
        let skipped_binary_count = Arc::new(AtomicUsize::new(0));
        let total_count = Arc::new(AtomicUsize::new(0));

        let num_threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(8);

        // O `ignore` lê o caminho "-" como "entrada padrão": uma pasta com esse nome vira "./-".
        let walk_root = if folder == "-" { "./-".to_string() } else { folder };

        // Total para a barra de progresso: só em buscas demoradas uma segunda
        // travessia (só nomes, sem abrir arquivos) conta o total; buscas rápidas não pagam nada.
        let known_total = Arc::new(AtomicUsize::new(0));
        let total_known = Arc::new(AtomicBool::new(false));
        let walk_done = Arc::new(AtomicBool::new(false));
        {
            let (root, filter) = (walk_root.clone(), Arc::clone(&file_filter));
            let (known_total, total_known) = (Arc::clone(&known_total), Arc::clone(&total_known));
            let (done, cancel) = (Arc::clone(&walk_done), Arc::clone(&cancel_flag));
            std::thread::spawn(move || {
                let stop = || done.load(Ordering::Relaxed) || cancel.load(Ordering::Relaxed);
                for _ in 0..TOTAL_COUNT_DELAY_MS / 10 {
                    if stop() {
                        return;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
                let count = AtomicUsize::new(0);
                WalkBuilder::new(&root)
                    .standard_filters(false)
                    .threads(2)
                    .build_parallel()
                    .run(|| {
                        Box::new(|entry| {
                            if stop() {
                                return WalkState::Quit;
                            }
                            if let Ok(e) = entry
                                && e.file_type().is_some_and(|ft| ft.is_file())
                                && filter.matches(e.path())
                            {
                                count.fetch_add(1, Ordering::Relaxed);
                            }
                            WalkState::Continue
                        })
                    });
                if !stop() {
                    known_total.store(count.load(Ordering::Relaxed), Ordering::Relaxed);
                    total_known.store(true, Ordering::Relaxed);
                }
            });
        }

        let walker = WalkBuilder::new(&walk_root)
        .standard_filters(false) // Não ignora arquivos ocultos nem .gitignore (mantém fidelidade)
    .threads(num_threads)
    .build_parallel();

    walker.run(|| {
        // Uma cópia por thread: o cache interno da regex não é disputado.
        let matcher = Matcher::clone(&matcher);
        let file_filter = Arc::clone(&file_filter);
        let ignored_extensions = Arc::clone(&ignored_extensions);
        let cancel_flag = Arc::clone(&cancel_flag);
        let sender = sender.clone();
        let on_update = Arc::clone(&on_update);
        let visited_count = Arc::clone(&visited_count);
        let processed_count = Arc::clone(&processed_count);
        let found_count = Arc::clone(&found_count);
        let skipped_binary_count = Arc::clone(&skipped_binary_count);
        let total_count = Arc::clone(&total_count);
        let known_total = Arc::clone(&known_total);
        let total_known = Arc::clone(&total_known);

        Box::new(move |entry| {
            if cancel_flag.load(Ordering::Relaxed) {
                return WalkState::Quit;
            }

            let Ok(entry) = entry else {
                return WalkState::Continue;
            };

            if !entry.file_type().is_some_and(|ft| ft.is_file()) {
                return WalkState::Continue;
            }

            let file_path = entry.path();
            if !file_filter.matches(file_path) {
                return WalkState::Continue;
            }

            total_count.fetch_add(1, Ordering::Relaxed);

            let report_progress = || {
                let visited = visited_count.fetch_add(1, Ordering::Relaxed) + 1;
                if visited.is_multiple_of(50) {
                    // Arquivos criados durante a busca podem passar da contagem: nunca mostra menos que o já visto.
                    let total_final = total_known.load(Ordering::Relaxed);
                    let total = if total_final {
                        known_total.load(Ordering::Relaxed).max(visited)
                    } else {
                        total_count.load(Ordering::Relaxed)
                    };
                    let _ = sender.send(SearchMessage::Progress {
                        visited,
                        total,
                                        total_final,
                                        processed: processed_count.load(Ordering::Relaxed),
                                        found: found_count.load(Ordering::Relaxed),
                                        skipped_binary: skipped_binary_count.load(Ordering::Relaxed),
                    });
                    on_update();
                }
            };

            // Camada 1: ignora extensões conhecidamente não-texto antes de abrir o arquivo
            if ignored_extensions.matches(file_path) {
                skipped_binary_count.fetch_add(1, Ordering::Relaxed);
                report_progress();
                return WalkState::Continue;
            }

            // Camadas 2 e 3: mmap / buffer reutilizável + detecção de binário + pré-filtro SIMD
            let (outcome, modified) =
            search_file(file_path, &matcher, encoding, &cancel_flag);

            let found_lines = match outcome {
                FileOutcome::Unreadable => {
                    report_progress();
                    return WalkState::Continue;
                }
                FileOutcome::Cancelled => return WalkState::Quit,
                FileOutcome::Binary => {
                    skipped_binary_count.fetch_add(1, Ordering::Relaxed);
                    report_progress();
                    return WalkState::Continue;
                }
                FileOutcome::Empty => {
                    processed_count.fetch_add(1, Ordering::Relaxed);
                    report_progress();
                    return WalkState::Continue;
                }
                FileOutcome::Text(lines) => lines,
            };

            if cancel_flag.load(Ordering::Relaxed) {
                return WalkState::Quit;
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
                if found_now <= 25 || found_now.is_multiple_of(10) {
                    on_update();
                }
            }

            WalkState::Continue
        })
    });

    // Sem `join`: a contagem para sozinha e não atrasa o aviso de fim.
    walk_done.store(true, Ordering::Relaxed);

    let cancelled = cancel_flag.load(Ordering::Relaxed);
    let _ = sender.send(SearchMessage::Finished {
        elapsed: start_time.elapsed(),
                        visited: visited_count.load(Ordering::Relaxed),
                        total: total_count.load(Ordering::Relaxed),
                        processed: processed_count.load(Ordering::Relaxed),
                        found: found_count.load(Ordering::Relaxed),
                        skipped_binary: skipped_binary_count.load(Ordering::Relaxed),
                        cancelled,
    });
    on_update();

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
    fn folder_named_dash_is_searched_as_a_folder() {
        let base = std::env::temp_dir().join(format!("ftif_dash_{}", std::process::id()));
        std::fs::create_dir_all(base.join("-")).unwrap();
        std::fs::write(base.join("-").join("a.txt"), "tem alvo aqui\n").unwrap();
        // O caminho relativo "-" depende da pasta corrente; o teste usa o absoluto e o
        // caso relativo fica coberto pela troca por "./-" em `spawn_search`.
        let req = SearchRequest {
            folder: base.join("-").to_string_lossy().into_owned(),
            file_types: String::new(),
            search_term: "alvo".to_string(),
            encoding_name: String::new(),
            ignored_extensions: String::new(),
        };
        let rx = spawn_search(req, Arc::new(AtomicBool::new(false)), || {}).unwrap();
        let found = rx.iter().filter(|m| matches!(m, SearchMessage::Result(_))).count();
        let _ = std::fs::remove_dir_all(&base);
        assert_eq!(found, 1);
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



#[cfg(test)]
mod bench_e2e {
    use super::*;

    /// Mede o fluxo completo (WalkParallel + filtros + busca + envio de resultados).
    /// Rodar com:
    /// FTIF_EQ_DIR=/caminho/da/sua/pasta/grande cargo test --release bench_ponta_a_ponta -- --ignored --nocapture
    #[test]
    #[ignore]
    fn bench_ponta_a_ponta() {
        let Ok(dir) = std::env::var("FTIF_EQ_DIR") else {
            eprintln!("Defina FTIF_EQ_DIR=/caminho/da/pasta");
            return;
        };

        let req = SearchRequest {
            folder: dir,
            file_types: String::new(),
            search_term: "termo_raro_xyz".to_string(),
            encoding_name: "ISO-8859-1".to_string(),
            ignored_extensions: binary::default_ignored_extensions(),
        };

        // 1ª execução: aquece o cache do sistema operacional
        let rx_warm = spawn_search(
            SearchRequest {
                folder: req.folder.clone(),
                                   file_types: req.file_types.clone(),
                                   search_term: req.search_term.clone(),
                                   encoding_name: req.encoding_name.clone(),
                                   ignored_extensions: req.ignored_extensions.clone(),
            },
            Arc::new(AtomicBool::new(false)),
                                   || {},
        )
        .unwrap();
        for _ in rx_warm {}

        // 2ª execução: mede o tempo completo da busca real
        let rx = spawn_search(req, Arc::new(AtomicBool::new(false)), || {}).unwrap();
        for msg in rx {
            if let SearchMessage::Finished {
                elapsed,
                visited,
                processed,
                found,
                skipped_binary,
                ..
            } = msg
            {
                println!("\n=== BENCHMARK PONTA A PONTA (WalkParallel + SIMD + mmap) ===");
                println!("Tempo total real : {:.4} s", elapsed.as_secs_f64());
                println!("Arquivos vistos  : {visited}");
                println!("Texto analisado  : {processed}");
                println!("Binários pulados : {skipped_binary}");
                println!("Com ocorrência   : {found}");
            }
        }
    }
}
