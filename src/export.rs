use crate::models::FileSearchResult;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

pub fn write_results<W: Write>(
    writer: &mut W,
    results: &[FileSearchResult],
    include_lines: bool,
) -> std::io::Result<()> {
    for item in results {
        writeln!(writer, "{}", item.file_path)?;
        if include_lines {
            for line in &item.lines {
                writeln!(writer, "\tLinha {}: {}", line.line_number, line.text)?;
            }
            writeln!(writer)?;
        }
    }
    Ok(())
}

pub fn write_results_to_path(
    path: &Path,
    results: &[FileSearchResult],
    include_lines: bool,
) -> std::io::Result<()> {
    let file = File::create(path)?;
    let mut writer = BufWriter::new(file);
    write_results(&mut writer, results, include_lines)?;
    writer.flush()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::LineResult;

    #[test]
    fn write_results_formats_complete_and_list_modes() {
        let results = vec![
            FileSearchResult {
                file_path: "src/main.rs".to_string(),
                modified: None,
                lines: vec![LineResult {
                    line_number: 10,
                    text: "fn main() {}".to_string(),
                    matches: vec![(3, 7)],
                }],
            },
            FileSearchResult {
                file_path: "README.md".to_string(),
                modified: None,
                lines: vec![LineResult {
                    line_number: 2,
                    text: "Linha exemplo".to_string(),
                    matches: vec![(0, 5)],
                }],
            },
        ];

        let mut complete = Vec::new();
        write_results(&mut complete, &results, true).unwrap();
        assert_eq!(
            String::from_utf8(complete).unwrap(),
            "src/main.rs\n\tLinha 10: fn main() {}\n\nREADME.md\n\tLinha 2: Linha exemplo\n\n"
        );

        let mut list_only = Vec::new();
        write_results(&mut list_only, &results, false).unwrap();
        assert_eq!(
            String::from_utf8(list_only).unwrap(),
            "src/main.rs\nREADME.md\n"
        );
    }
}
