//! Busca em arquivos maiores que `WHOLE_FILE_LIMIT`: leitura em blocos de 1 MB
//! (ou linha a linha, quando não há regex de bytes), para não alocar dezenas
//! de MB por thread.

use super::MAX_LINE_BYTES;
use super::binary::is_probably_binary;
use super::encoding::TextEncoding;
use super::file_search::{
    FileOutcome, LineDecoder, build_line_result, effective_encoding, scan_block,
};
use super::matcher::Matcher;
use super::read_line_limited;
use std::fs::File;
use std::io::{BufRead, BufReader, Read};
use std::sync::atomic::{AtomicBool, Ordering};

const STREAM_BUF_CAPACITY: usize = 256 * 1024;
const BLOCK: usize = 1024 * 1024;

/// Lê até `want` bytes a mais para o fim de `buf`. `true` = fim do arquivo
/// (um erro de leitura no meio também encerra, como na leitura linha a linha).
fn fill(file: &mut File, buf: &mut Vec<u8>, want: usize) -> bool {
    let before = buf.len();
    if file.take(want as u64).read_to_end(buf).is_err() {
        drop_partial_line(buf);
        return true;
    }
    buf.len() - before < want
}

/// Erro de leitura: descarta a linha incompleta do fim (como a leitura linha a linha).
fn drop_partial_line(buf: &mut Vec<u8>) {
    let keep = memchr::memrchr(b'\n', buf).map_or(0, |i| i + 1);
    buf.truncate(keep);
}

/// Arquivos grandes: lidos em blocos de 1 MB. Cada bloco (só linhas completas)
/// passa pela mesma busca rápida dos arquivos pequenos; a sobra vai para o
/// bloco seguinte. O buffer fica do tamanho do cache do processador.
pub(super) fn search_streaming(
    mut file: File,
    matcher: &Matcher,
    encoding: TextEncoding,
    cancel: &AtomicBool,
) -> FileOutcome {
    let mut buf: Vec<u8> = Vec::with_capacity(2 * BLOCK);
    // Erro já na primeira leitura = arquivo ilegível (erro depois de ler algo
    // encerra a leitura e vale o que foi lido, como na leitura linha a linha).
    let first = file.by_ref().take(BLOCK as u64).read_to_end(&mut buf);
    if buf.is_empty() {
        return if first.is_err() {
            FileOutcome::Unreadable
        } else {
            FileOutcome::Empty
        };
    }
    if first.is_err() {
        drop_partial_line(&mut buf);
    }
    let mut eof = first.is_err() || buf.len() < BLOCK;
    if is_probably_binary(&buf) {
        return FileOutcome::Binary;
    }
    let encoding = effective_encoding(&buf, encoding);
    let Some(bytes_re) = matcher.bytes_for(encoding) else {
        // Sem regex de bytes para esta codificação: leitura linha a linha
        let reader =
            BufReader::with_capacity(STREAM_BUF_CAPACITY, std::io::Cursor::new(buf).chain(file));
        return search_line_by_line(reader, matcher, encoding, cancel);
    };

    let mut found = Vec::new();
    let mut line_number = 1usize;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return FileOutcome::Cancelled;
        }
        // Só linhas completas: até a última quebra de linha do buffer
        let end = if eof {
            buf.len()
        } else if let Some(i) = memchr::memrchr(b'\n', &buf) {
            i + 1
        } else if buf.len() < MAX_LINE_BYTES {
            // Linha maior que o bloco: lê mais
            eof = fill(&mut file, &mut buf, BLOCK);
            continue;
        } else {
            // Linha gigante: valem os primeiros 16 MB (como antes); o resto é descartado
            let head = &buf[..MAX_LINE_BYTES];
            if memchr::memchr(0, head).is_some() {
                return FileOutcome::Binary;
            }
            if bytes_re.is_match(head)
                && let Some(line) =
                    build_line_result(head, line_number, matcher, LineDecoder::Raw(encoding))
            {
                found.push(line);
            }
            line_number += 1;
            loop {
                buf.clear();
                eof = fill(&mut file, &mut buf, BLOCK);
                if let Some(i) = memchr::memchr(b'\n', &buf) {
                    buf.drain(..=i);
                    break;
                }
                if eof {
                    buf.clear();
                    break;
                }
            }
            if buf.is_empty() && eof {
                break;
            }
            continue;
        };

        let block = &buf[..end];
        if memchr::memchr(0, block).is_some() {
            return FileOutcome::Binary;
        }
        let cancelled = scan_block(
            block,
            |slice, from| bytes_re.find_at(slice, from).map(|m| m.start()),
            matcher,
            LineDecoder::Raw(encoding),
            cancel,
            &mut line_number,
            &mut found,
        );
        if cancelled {
            return FileOutcome::Cancelled;
        }
        buf.drain(..end);
        if eof {
            break;
        }
        eof = fill(&mut file, &mut buf, BLOCK);
        if buf.is_empty() {
            break;
        }
    }

    found.shrink_to_fit();
    FileOutcome::Text(found)
}

/// Leitura linha a linha (só quando não há regex de bytes para a codificação).
fn search_line_by_line<R: BufRead>(
    mut reader: R,
    matcher: &Matcher,
    encoding: TextEncoding,
    cancel: &AtomicBool,
) -> FileOutcome {
    let mut line_bytes = Vec::with_capacity(512);
    let mut line_number = 1usize;
    let mut found = Vec::new();

    while let Ok(bytes_read) = read_line_limited(&mut reader, &mut line_bytes, MAX_LINE_BYTES) {
        if bytes_read == 0 {
            break;
        }
        if cancel.load(Ordering::Relaxed) {
            return FileOutcome::Cancelled;
        }
        if memchr::memchr(0, &line_bytes).is_some() {
            return FileOutcome::Binary;
        }
        if let Some(line) = build_line_result(
            &line_bytes,
            line_number,
            matcher,
            LineDecoder::Raw(encoding),
        ) {
            found.push(line);
        }
        line_number += 1;
    }

    found.shrink_to_fit();
    FileOutcome::Text(found)
}

#[cfg(test)]
mod tests {
    use super::super::file_search::tests::{flat, reference};
    use super::*;

    /// Grava `buf` num arquivo temporário e compara a leitura em blocos com a
    /// referência linha a linha, para termos ASCII e com acento.
    fn check_file(name: &str, buf: &[u8]) {
        let dir = std::env::temp_dir().join(format!("ftif_st_{}_{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("f.txt");
        std::fs::write(&p, buf).unwrap();
        let cancel = AtomicBool::new(false);
        for term in ["alvo", "ação"] {
            for enc in TextEncoding::ALL {
                let m = Matcher::for_encoding(term, *enc).unwrap();
                let got = flat(search_streaming(File::open(&p).unwrap(), &m, *enc, &cancel));
                assert_eq!(
                    got,
                    flat(reference(buf, term, *enc)),
                    "{name} termo={term} enc={enc:?}"
                );
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn blocks_keep_line_numbers_across_boundaries() {
        // ~3,4 MB: linhas que cruzam as divisas de 1 MB, uma linha de 1,5 MB
        // (maior que o bloco) e o arquivo sem '\n' no fim
        let mut buf = Vec::new();
        for i in 0..60_000 {
            // Acento em Latin-1 e em UTF-8, alternados
            buf.extend_from_slice(format!("linha {i} alvo ").as_bytes());
            buf.extend_from_slice(if i % 2 == 0 {
                &b"a\xe7\xe3o x\n"[..]
            } else {
                "ação x\n".as_bytes()
            });
        }
        buf.extend_from_slice(b"comeco ");
        buf.resize(buf.len() + 1_500_000, b'y');
        buf.extend_from_slice(b" alvo\nfinal alvo sem quebra");
        check_file("blocos", &buf);
    }

    #[test]
    fn giant_line_keeps_first_16mb() {
        // Linha maior que 16 MB + 2 MB: entra no ramo que descarta o excesso
        let mut giant = b"antes alvo\nalvo no comeco da linha gigante ".to_vec();
        giant.resize(giant.len() + MAX_LINE_BYTES + 2 * 1024 * 1024, b'z');
        giant.extend_from_slice(b" alvo fora do limite\ndepois alvo\n");
        check_file("gigante", &giant);
    }
}
