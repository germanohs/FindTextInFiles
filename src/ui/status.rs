//! Estado da busca e da exportação mostrado na barra de status. Guarda só os
//! dados; a frase é montada a cada quadro no idioma em uso (o texto traduzido
//! nunca fica no estado, senão não muda quando o idioma troca).

use crate::fluent::*;
use crate::search::SearchError;
use std::path::PathBuf;
use std::time::Duration;

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Status {
    Ready,
    Starting,
    Searching {
        processed: usize,
        found: usize,
        skipped: usize,
    },
    Stopping,
    Finished {
        processed: usize,
        found: usize,
        skipped: usize,
        elapsed: Duration,
        cancelled: bool,
    },
    SearchFailed(SearchError),
    Exporting(PathBuf),
    Exported {
        path: PathBuf,
        secs: f64,
    },
    ExportFailed(String),
}

impl Status {
    /// A frase da barra de status, no idioma em uso.
    pub(super) fn text(&self) -> String {
        let pt = language() == Language::PtBr;
        let n = thousands;
        match self {
            Status::Ready => t("Pronto.", "Ready.").to_owned(),
            Status::Starting => t("Buscando arquivos…", "Searching files…").to_owned(),
            Status::Searching {
                processed,
                found,
                skipped,
            } => match (pt, *skipped > 0) {
                (true, true) => format!(
                    "Buscando… Lidos: {} texto | Ignorados: {} | Com ocorrências: {}",
                    n(*processed),
                    n(*skipped),
                    n(*found)
                ),
                (true, false) => format!(
                    "Buscando… Lidos: {} texto | Com ocorrências: {}",
                    n(*processed),
                    n(*found)
                ),
                (false, true) => format!(
                    "Searching… Read: {} text | Skipped: {} | With matches: {}",
                    n(*processed),
                    n(*skipped),
                    n(*found)
                ),
                (false, false) => format!(
                    "Searching… Read: {} text | With matches: {}",
                    n(*processed),
                    n(*found)
                ),
            },
            Status::Stopping => t("Interrompendo busca…", "Stopping search…").to_owned(),
            Status::Finished {
                processed,
                found,
                skipped,
                elapsed,
                cancelled,
            } => {
                let bin = match (pt, *skipped > 0) {
                    (_, false) => String::new(),
                    (true, true) => format!(" ({} binários/outros ignorados)", n(*skipped)),
                    (false, true) => format!(" ({} binary/other skipped)", n(*skipped)),
                };
                let (p, f) = (n(*processed), n(*found));
                match (pt, cancelled) {
                    (true, true) => {
                        format!("Busca interrompida. Lidos: {p} texto{bin} | Encontrados: {f}.")
                    }
                    (false, true) => format!("Search stopped. Read: {p} text{bin} | Found: {f}."),
                    (true, false) => format!(
                        "Pronto! {f} arquivos encontrados em {p} lidos{bin}. Tempo total: {}",
                        clock(*elapsed)
                    ),
                    (false, false) => format!(
                        "Done! {f} files found in {p} read{bin}. Total time: {}",
                        clock(*elapsed)
                    ),
                }
            }
            Status::SearchFailed(err) => match (err, pt) {
                (SearchError::InvalidInput, _) => t(
                    "Pasta ou texto de busca inválidos.",
                    "Invalid folder or search text.",
                )
                .to_owned(),
                (SearchError::FolderNotFound(f), true) => {
                    format!("Pasta não encontrada ou inválida: {f}")
                }
                (SearchError::FolderNotFound(f), false) => {
                    format!("Folder not found or invalid: {f}")
                }
                (SearchError::Prepare(e), true) => format!("Erro ao preparar busca: {e}"),
                (SearchError::Prepare(e), false) => format!("Error preparing the search: {e}"),
            },
            Status::Exporting(path) => match pt {
                true => format!("Exportando para {}…", path.display()),
                false => format!("Exporting to {}…", path.display()),
            },
            Status::Exported { path, secs } => match pt {
                true => format!(
                    "Exportado com sucesso em {} s: {}",
                    number_fixed(*secs, 2),
                    path.display()
                ),
                false => format!(
                    "Exported successfully in {} s: {}",
                    number_fixed(*secs, 2),
                    path.display()
                ),
            },
            Status::ExportFailed(err) => match pt {
                true => format!("Erro ao exportar arquivo: {err}"),
                false => format!("Error exporting file: {err}"),
            },
        }
    }

    /// Falhou (busca ou exportação): o ponto da barra de status fica vermelho.
    pub(super) fn is_error(&self) -> bool {
        matches!(self, Status::SearchFailed(_) | Status::ExportFailed(_))
    }

    /// Estados que também viram uma InfoBar abaixo da barra de comandos:
    /// gravidade e título. Erros de pasta ou texto vazios aparecem junto do
    /// campo (`controls_panel`), não aqui.
    pub(super) fn notice(&self) -> Option<(Severity, &'static str)> {
        match self {
            Status::SearchFailed(SearchError::Prepare(_)) => Some((
                Severity::Error,
                t("A busca não começou", "The search did not start"),
            )),
            Status::ExportFailed(_) => {
                Some((Severity::Error, t("Falha na exportação", "Export failed")))
            }
            Status::Exported { .. } => Some((
                Severity::Success,
                t("Exportação concluída", "Export finished"),
            )),
            _ => None,
        }
    }
}

/// 110574 -> "110.574" em português, "110,574" em inglês.
pub(super) fn thousands(n: usize) -> String {
    group_digits(n, if decimal_comma() { '.' } else { ',' })
}

fn group_digits(n: usize, sep: char) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(sep);
        }
        out.push(ch);
    }
    out
}

/// Duração como relógio (hh:mm:ss,mmm em português; hh:mm:ss.mmm em inglês).
fn clock(d: Duration) -> String {
    clock_with(d, if decimal_comma() { ',' } else { '.' })
}

fn clock_with(d: Duration, sep: char) -> String {
    let s = d.as_secs();
    format!(
        "{:02}:{:02}:{:02}{sep}{:03}",
        s / 3600,
        (s / 60) % 60,
        s % 60,
        d.subsec_millis()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thousands_separator() {
        assert_eq!(group_digits(0, '.'), "0");
        assert_eq!(group_digits(999, '.'), "999");
        assert_eq!(group_digits(1000, '.'), "1.000");
        assert_eq!(group_digits(110574, '.'), "110.574");
        assert_eq!(group_digits(1234567, ','), "1,234,567");
    }

    #[test]
    fn elapsed_time_as_clock() {
        let d = Duration::from_millis(3_723_045);
        assert_eq!(clock_with(d, '.'), "01:02:03.045");
        assert_eq!(clock_with(d, ','), "01:02:03,045");
    }

    #[test]
    fn only_errors_and_export_success_become_notices() {
        assert!(Status::Ready.notice().is_none());
        assert!(Status::Stopping.notice().is_none());
        // Pasta ou texto inválidos: o erro fica junto do campo, sem InfoBar
        let invalid = Status::SearchFailed(SearchError::InvalidInput);
        assert!(invalid.notice().is_none() && invalid.is_error());
        let missing = Status::SearchFailed(SearchError::FolderNotFound("/x".into()));
        assert!(missing.notice().is_none() && missing.is_error());
        let failed = Status::SearchFailed(SearchError::Prepare("regex".into()));
        assert_eq!(failed.notice().map(|n| n.0), Some(Severity::Error));
        let done = Status::Exported {
            path: PathBuf::from("/tmp/x.txt"),
            secs: 1.5,
        };
        assert_eq!(done.notice().map(|n| n.0), Some(Severity::Success));
    }
}
