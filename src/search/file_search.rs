//! Busca dentro de UM arquivo, otimizada para SSD NVMe e muitos núcleos.
//!
//! Estratégia (a mesma ideia do ripgrep):
//! 1. O arquivo é lido inteiro com uma única chamada (`read`), o que deixa o
//!    SSD trabalhar com blocos grandes em vez de muitas leituras pequenas.
//! 2. Uma regex sobre os BYTES crus verifica se existe ao menos uma ocorrência.
//!    Na grande maioria dos arquivos não existe, e então nada é decodificado
//!    nem dividido em linhas.
//! 3. Só nos arquivos com ocorrência as linhas que contêm o termo são
//!    localizadas (pulando direto de ocorrência em ocorrência) e decodificadas.
//!
//! Arquivos muito grandes são lidos em blocos (`streaming.rs`), para não
//! alocar dezenas de MB por thread.

use super::MAX_LINE_BYTES;
use super::binary::is_probably_binary;
use super::encoding::TextEncoding;
use super::matcher::Matcher;
use super::streaming::search_streaming;
use crate::models::LineResult;
use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::SystemTime;

/// Arquivos até este tamanho são lidos inteiros na memória.
pub const WHOLE_FILE_LIMIT: u64 = 32 * 1024 * 1024;

const UTF8_BOM: &[u8] = b"\xEF\xBB\xBF";

/// Codificação efetiva do arquivo: um arquivo que começa com BOM UTF-8 é
/// tratado como UTF-8 do início ao fim, seja qual for a opção escolhida
/// (antes só a primeira linha era lida como UTF-8 e o resto ficava com
/// acentos trocados).
pub(super) fn effective_encoding(head: &[u8], chosen: TextEncoding) -> TextEncoding {
    if head.starts_with(UTF8_BOM) {
        TextEncoding::Utf8
    } else {
        chosen
    }
}

/// Como decodificar as linhas encontradas.
#[derive(Clone, Copy)]
pub(super) enum LineDecoder {
    /// Bytes crus do arquivo, na codificação indicada.
    Raw(TextEncoding),
    /// Fatia de um texto que já foi decodificado para UTF-8.
    AlreadyUtf8,
}

/// Resultado da análise de um arquivo.
#[derive(Debug)]
pub enum FileOutcome {
    /// Não foi possível abrir/ler.
    Unreadable,
    /// Arquivo vazio (conta como lido).
    Empty,
    /// Detectado como binário pelo conteúdo.
    Binary,
    /// Arquivo de texto lido; `Vec` vazio = sem ocorrências.
    Text(Vec<LineResult>),
    /// Busca interrompida no meio do arquivo.
    Cancelled,
}

pub fn search_file(
    path: &Path,
    matcher: &Matcher,
    encoding: TextEncoding,
    cancel: &AtomicBool,
) -> (FileOutcome, Option<SystemTime>) {
    let Ok(mut file) = File::open(path) else {
        return (FileOutcome::Unreadable, None);
    };
    // Um único `fstat` informa o tamanho e a data de modificação mostrada
    // nos resultados (nenhuma chamada extra ao sistema por arquivo).
    let meta = file.metadata().ok();
    let len = meta.as_ref().map_or(u64::MAX, |m| m.len());
    let modified = meta.and_then(|m| m.modified().ok());

    if len > WHOLE_FILE_LIMIT {
        return (search_streaming(file, matcher, encoding, cancel), modified);
    }

    let mut buf = Vec::with_capacity(len as usize + 1);
    if file.read_to_end(&mut buf).is_err() {
        return (FileOutcome::Unreadable, modified);
    }
    (search_buffer(&buf, matcher, encoding, cancel), modified)
}

/// Núcleo da busca sobre o conteúdo completo do arquivo (testável sem disco).
pub fn search_buffer(
    buf: &[u8],
    matcher: &Matcher,
    encoding: TextEncoding,
    cancel: &AtomicBool,
) -> FileOutcome {
    if buf.is_empty() {
        return FileOutcome::Empty;
    }
    // Magic bytes + heurística nos primeiros 8 KB, e NUL em qualquer ponto
    if is_probably_binary(buf) || memchr::memchr(0, buf).is_some() {
        return FileOutcome::Binary;
    }
    let encoding = effective_encoding(buf, encoding);

    match matcher.bytes_for(encoding) {
        Some(bytes_re) => {
            // Pré-filtro: a maioria dos arquivos sai daqui sem decodificar nada
            if !bytes_re.is_match(buf) {
                return FileOutcome::Text(Vec::new());
            }
            collect_lines(
                buf,
                |slice, from| bytes_re.find_at(slice, from).map(|m| m.start()),
                matcher,
                LineDecoder::Raw(encoding),
                cancel,
            )
        }
        None => {
            // Sem regex de bytes para esta codificação: decodifica o arquivo uma única vez
            let decoded = encoding.decode(buf);
            if !matcher.text.is_match(&decoded) {
                return FileOutcome::Text(Vec::new());
            }
            let bytes = decoded.as_bytes();
            collect_lines(
                bytes,
                |_, from| matcher.text.find_at(&decoded, from).map(|m| m.start()),
                matcher,
                LineDecoder::AlreadyUtf8,
                cancel,
            )
        }
    }
}

/// Percorre só as linhas que contêm ocorrências, pulando de ocorrência em
/// ocorrência e contando as quebras de linha intermediárias com SIMD.
fn collect_lines(
    buf: &[u8],
    find_from: impl Fn(&[u8], usize) -> Option<usize>,
    matcher: &Matcher,
    decoder: LineDecoder,
    cancel: &AtomicBool,
) -> FileOutcome {
    let mut found = Vec::new();
    let mut line_number = 1usize;
    if scan_block(
        buf,
        find_from,
        matcher,
        decoder,
        cancel,
        &mut line_number,
        &mut found,
    ) {
        return FileOutcome::Cancelled;
    }
    found.shrink_to_fit();
    FileOutcome::Text(found)
}

/// Varre um bloco de linhas completas. `line_number` entra como o número da
/// primeira linha do bloco e sai como o da primeira linha do bloco seguinte.
/// Devolve `true` se a busca foi cancelada.
pub(super) fn scan_block(
    buf: &[u8],
    find_from: impl Fn(&[u8], usize) -> Option<usize>,
    matcher: &Matcher,
    decoder: LineDecoder,
    cancel: &AtomicBool,
    line_number: &mut usize,
    found: &mut Vec<LineResult>,
) -> bool {
    let mut line_start = 0usize; // início da linha `line_number`
    let mut search_from = 0usize;

    while search_from < buf.len() {
        let Some(hit) = find_from(buf, search_from) else {
            break;
        };
        if cancel.load(Ordering::Relaxed) {
            return true;
        }

        // Início da linha que contém a ocorrência
        let ls = match memchr::memrchr(b'\n', &buf[line_start..hit]) {
            Some(i) => line_start + i + 1,
            None => line_start,
        };
        *line_number += memchr::memchr_iter(b'\n', &buf[line_start..ls]).count();

        // Fim da linha (inclui o '\n', como na leitura linha a linha)
        let le = match memchr::memchr(b'\n', &buf[hit..]) {
            Some(i) => hit + i + 1,
            None => buf.len(),
        };

        // Mesma proteção da leitura em fluxo: só os primeiros 16 MB da linha
        let capped_end = le.min(ls + MAX_LINE_BYTES);
        if let Some(line) = build_line_result(&buf[ls..capped_end], *line_number, matcher, decoder)
        {
            found.push(line);
        }

        *line_number += 1;
        line_start = le;
        search_from = le;
    }

    *line_number += memchr::memchr_iter(b'\n', &buf[line_start..]).count();
    false
}

/// Decodifica uma linha (com o '\n' final) e monta o resultado exibido,
/// exatamente como a versão linha a linha fazia.
pub(super) fn build_line_result(
    line_bytes: &[u8],
    line_number: usize,
    matcher: &Matcher,
    decoder: LineDecoder,
) -> Option<LineResult> {
    let re = &matcher.text;
    let decoded = match decoder {
        LineDecoder::Raw(encoding) => encoding.decode(line_bytes),
        // Fatia vinda de texto já decodificado: pode ter sido cortada no meio
        // de um caractere pelo limite de 16 MB, por isso a conversão tolerante.
        LineDecoder::AlreadyUtf8 => String::from_utf8_lossy(line_bytes),
    };
    let find_all = |text: &str| -> Vec<(usize, usize)> {
        // Quase toda linha tem 1 ocorrência: começa com capacidade 1 (o `collect`
        // reservaria 4 posições, 64 bytes, por linha).
        let mut v = Vec::with_capacity(1);
        v.extend(re.find_iter(text).map(|m| (m.start(), m.end())));
        v
    };
    // Quase sempre a ocorrência está no texto sem as bordas em branco: uma passada só.
    let mut display_text = decoded.trim();
    let mut matches = find_all(display_text);
    if matches.is_empty() {
        // Termo que começa ou termina com espaço: tenta com as bordas preservadas.
        display_text = decoded.trim_end_matches(['\r', '\n']);
        matches = find_all(display_text);
        if matches.is_empty() {
            return None;
        }
    }
    Some(LineResult {
        line_number,
        text: display_text.to_string(),
        matches,
    })
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::read_line_limited;
    use super::*;
    use std::io::Cursor;

    /// Implementação de referência: a lógica linha a linha original.
    pub(crate) fn reference(buf: &[u8], term: &str, encoding: TextEncoding) -> FileOutcome {
        let m = Matcher::new(term).unwrap();
        let mut reader = Cursor::new(buf);
        if buf.is_empty() {
            return FileOutcome::Empty;
        }
        if is_probably_binary(buf) {
            return FileOutcome::Binary;
        }
        let encoding = effective_encoding(buf, encoding);
        let mut line_bytes = Vec::new();
        let mut n = 1;
        let mut out = Vec::new();
        while let Ok(r) = read_line_limited(&mut reader, &mut line_bytes, MAX_LINE_BYTES) {
            if r == 0 {
                break;
            }
            if line_bytes.contains(&0) {
                return FileOutcome::Binary;
            }
            let decoded = encoding.decode(&line_bytes);
            if m.text.is_match(&decoded) {
                let trimmed = decoded.trim();
                let display = if m.text.is_match(trimmed) {
                    trimmed
                } else {
                    decoded.trim_end_matches(['\r', '\n'])
                };
                let matches: Vec<_> = m
                    .text
                    .find_iter(display)
                    .map(|x| (x.start(), x.end()))
                    .collect();
                if !matches.is_empty() {
                    out.push(LineResult {
                        line_number: n,
                        text: display.to_string(),
                        matches,
                    });
                }
            }
            n += 1;
        }
        FileOutcome::Text(out)
    }

    pub(crate) fn flat(o: FileOutcome) -> String {
        match o {
            FileOutcome::Text(v) => v
                .iter()
                .map(|l| format!("{}|{}|{:?}\n", l.line_number, l.text, l.matches))
                .collect(),
            other => format!("{other:?}"),
        }
    }

    fn check(buf: &[u8], term: &str, enc: TextEncoding) {
        let m = Matcher::new(term).unwrap();
        let cancel = AtomicBool::new(false);
        let fast = flat(search_buffer(buf, &m, enc, &cancel));
        let slow = flat(reference(buf, term, enc));
        assert_eq!(fast, slow, "termo={term:?} enc={enc:?}");

        // A leitura em fluxo (arquivos grandes) também deve concordar
        let dir =
            std::env::temp_dir().join(format!("ftif_fs_{}_{}", std::process::id(), term.len()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("f.txt");
        std::fs::write(&p, buf).unwrap();
        let streamed = flat(search_streaming(File::open(&p).unwrap(), &m, enc, &cancel));
        // O mesmo com o Matcher da busca real (regex de bytes também para acentos)
        let m_enc = Matcher::for_encoding(term, enc).unwrap();
        let fast_enc = flat(search_buffer(buf, &m_enc, enc, &cancel));
        let streamed_enc = flat(search_streaming(
            File::open(&p).unwrap(),
            &m_enc,
            enc,
            &cancel,
        ));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(fast_enc, slow, "for_encoding termo={term:?} enc={enc:?}");
        if !buf.is_empty() {
            assert_eq!(streamed, slow, "streaming termo={term:?} enc={enc:?}");
            assert_eq!(
                streamed_enc, slow,
                "streaming for_encoding termo={term:?} enc={enc:?}"
            );
        }
    }

    #[test]
    fn fast_search_matches_reference_line_by_line() {
        let samples: Vec<Vec<u8>> = vec![
            b"".to_vec(),
            b"def\n".to_vec(),
            b"abc\r\ndef x DEF\r\n\r\n  ultima def".to_vec(),
            b"  for each tt-x:\n  end.\n\tFOR EACH b where x\nfim\n".to_vec(),
            b"A\xe7\xe3o def\nNADA\nc\xf3digo DEFINE\n".to_vec(),
            b"sem nada aqui\nnem aqui\n".to_vec(),
            b"\n\n\ndef\n\n\ndef\n".to_vec(),
            b"x\x00def\n".to_vec(),
            "Ação AÇÃO ação\nCódigo\n".as_bytes().to_vec(),
            "\u{FEFF}def Programação\nlabel=\"Programação def\"\n"
                .as_bytes()
                .to_vec(),
        ];
        for buf in &samples {
            for term in ["def", "for each", "x", "ação", "código", "  ", "\u{FFFD}o"] {
                for enc in TextEncoding::ALL {
                    check(buf, term, *enc);
                }
            }
        }
    }

    /// Comparação em massa com arquivos reais (rodar com
    /// `FTIF_EQ_DIR=/pasta cargo test --release -- --ignored`).
    #[test]
    #[ignore]
    fn fast_search_matches_reference_on_real_folder() {
        let Ok(dir) = std::env::var("FTIF_EQ_DIR") else {
            return;
        };
        let terms = ["def", "for each", "ação", "não existe xyz", "find"];
        let mut files = 0usize;
        for entry in ignore::WalkBuilder::new(dir)
            .standard_filters(false)
            .build()
            .filter_map(|e| e.ok())
        {
            if !entry.file_type().is_some_and(|t| t.is_file()) {
                continue;
            }
            let Ok(buf) = std::fs::read(entry.path()) else {
                continue;
            };
            if buf.len() as u64 > WHOLE_FILE_LIMIT {
                continue;
            }
            files += 1;
            for term in terms {
                let m = Matcher::new(term).unwrap();
                let cancel = AtomicBool::new(false);
                let enc = TextEncoding::Iso8859_1;
                let fast = flat(search_buffer(&buf, &m, enc, &cancel));
                let slow = flat(reference(&buf, term, enc));
                assert_eq!(fast, slow, "{} termo={term}", entry.path().display());
            }
        }
        eprintln!("arquivos comparados: {files}");
    }
}
