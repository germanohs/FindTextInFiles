//! Termo de busca pré-compilado: a regex de texto (linhas exibidas) e, quando
//! possível, uma regex sobre os bytes crus do arquivo, que deixa a maioria dos
//! arquivos ser descartada sem decodificar nada.

use super::encoding::TextEncoding;
use regex::Regex;

/// Termo de busca pré-compilado (feito uma vez por busca; cada thread usa um
/// clone, que só copia um `Arc` e dá a ela o seu próprio cache de regex).
#[derive(Clone)]
pub struct Matcher {
    /// Regex sobre texto decodificado (sempre usada para as linhas exibidas).
    pub text: Regex,
    /// Regex sobre bytes crus. Termo ASCII: vale em todas as codificações
    /// suportadas (ISO-8859-1/Windows-1252, UTF-8, IBM850 mantêm os bytes ASCII
    /// idênticos). Termo com acento: vale só para `bytes_enc`.
    bytes: Option<regex::bytes::Regex>,
    /// Codificação para a qual `bytes` vale; `None` = todas (termo ASCII).
    bytes_enc: Option<TextEncoding>,
}

impl Matcher {
    pub fn new(search_term: &str) -> Result<Self, regex::Error> {
        let text = super::build_search_regex(search_term)?;
        let bytes = if search_term.is_ascii() {
            Some(
                regex::bytes::RegexBuilder::new(&regex::escape(search_term))
                    .case_insensitive(true)
                    .unicode(false)
                    .build()?,
            )
        } else {
            None
        };
        Ok(Self {
            text,
            bytes,
            bytes_enc: None,
        })
    }

    /// Como `new`, mas para termos com acento monta também a regex de bytes
    /// na codificação escolhida, para o arquivo não precisar ser decodificado.
    pub fn for_encoding(search_term: &str, encoding: TextEncoding) -> Result<Self, regex::Error> {
        let mut m = Self::new(search_term)?;
        // "�" no termo casa com bytes inválidos, que só viram "�" ao decodificar:
        // esse termo fica no caminho que decodifica o arquivo.
        if m.bytes.is_none() && !search_term.contains('\u{FFFD}') {
            m.bytes = match encoding {
                // Bytes UTF-8 com regras Unicode: casa o mesmo que no texto decodificado
                TextEncoding::Utf8 => Some(
                    regex::bytes::RegexBuilder::new(&regex::escape(search_term))
                        .case_insensitive(true)
                        .unicode(true)
                        .build()?,
                ),
                _ => single_byte_regex(search_term, encoding),
            };
            m.bytes_enc = Some(encoding);
        }
        Ok(m)
    }

    /// Regex de bytes válida para um arquivo na codificação `encoding`.
    pub(super) fn bytes_for(&self, encoding: TextEncoding) -> Option<&regex::bytes::Regex> {
        self.bytes
            .as_ref()
            .filter(|_| self.bytes_enc.is_none_or(|e| e == encoding))
    }
}

/// Codificações de 1 byte por caractere: para cada caractere do termo, a classe
/// dos bytes que, decodificados, casam com ele sem diferenciar maiúsculas
/// (pela mesma regra da regex de texto). `None` se algum caractere não existe
/// na codificação (cai no caminho que decodifica o arquivo).
fn single_byte_regex(term: &str, encoding: TextEncoding) -> Option<regex::bytes::Regex> {
    let table: Vec<String> = (0u8..=255)
        .map(|b| encoding.decode(&[b]).into_owned())
        .collect();
    let mut pattern = String::from("(?-u)");
    for ch in term.chars() {
        let one = regex::RegexBuilder::new(&format!("^{}$", regex::escape(&ch.to_string())))
            .case_insensitive(true)
            .build()
            .ok()?;
        let class: String = (0u8..=255)
            .filter(|&b| one.is_match(&table[b as usize]))
            .map(|b| format!("\\x{b:02X}"))
            .collect();
        if class.is_empty() {
            return None;
        }
        pattern.push('[');
        pattern.push_str(&class);
        pattern.push(']');
    }
    regex::bytes::Regex::new(&pattern).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn byte_regex_only_for_its_encoding() {
        let m = Matcher::for_encoding("ação", TextEncoding::Iso8859_1).unwrap();
        assert!(m.bytes_for(TextEncoding::Iso8859_1).is_some());
        assert!(m.bytes_for(TextEncoding::Utf8).is_none());
        // Termo ASCII: a mesma regex de bytes vale para todas
        let m = Matcher::for_encoding("def", TextEncoding::Ibm850).unwrap();
        assert!(TextEncoding::ALL.iter().all(|e| m.bytes_for(*e).is_some()));
        // "�" fica no caminho que decodifica
        let m = Matcher::for_encoding("a\u{FFFD}", TextEncoding::Utf8).unwrap();
        assert!(m.bytes_for(TextEncoding::Utf8).is_none());
    }

    #[test]
    fn single_byte_classes_follow_case_folding() {
        // "ç" em Latin-1 é 0xE7 e "Ç" é 0xC7; em IBM850 são 0x87 e 0x80
        let re = single_byte_regex("ç", TextEncoding::Iso8859_1).unwrap();
        assert!(re.is_match(b"\xE7") && re.is_match(b"\xC7") && !re.is_match(b"c"));
        let re = single_byte_regex("ç", TextEncoding::Ibm850).unwrap();
        assert!(re.is_match(b"\x87") && re.is_match(b"\x80"));
        // Caractere que não existe na codificação
        assert!(single_byte_regex("€", TextEncoding::Ibm850).is_none());
    }
}
