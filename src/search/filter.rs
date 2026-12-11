use regex::{Regex, RegexBuilder};
use std::path::Path;

// Filtro pré-compilado com suporte a máscaras curinga (* e ?)
pub struct FileFilter {
    match_all: bool,
    pattern: Option<Regex>,
}

impl FileFilter {
    pub fn parse(types: &str) -> Self {
        let mut fragments = Vec::new();

        for raw in types.split([',', ';']) {
            let token = raw.trim();
            if token.is_empty() {
                continue;
            }

            if token == "*" || token == "*.*" {
                return Self {
                    match_all: true,
                    pattern: None,
                };
            }

            let fragment = if token.contains(['*', '?']) {
                let mut frag = String::with_capacity(token.len() * 2);
                let mut utf8_buf = [0u8; 4];
                for ch in token.chars() {
                    match ch {
                        '*' => frag.push_str(".*"),
                        '?' => frag.push('.'),
                        _ => {
                            let s = ch.encode_utf8(&mut utf8_buf);
                            frag.push_str(&regex::escape(s));
                        }
                    }
                }
                frag
            } else if token.starts_with('.') {
                format!(r".*{}", regex::escape(token))
            } else if token.contains('.') {
                regex::escape(token)
            } else {
                // Ex.: "cs" casa *.cs; "Makefile" casa Makefile
                let esc = regex::escape(token);
                format!(r"(?:.*\.{esc}|{esc})")
            };

            fragments.push(fragment);
        }

        if fragments.is_empty() {
            return Self {
                match_all: true,
                pattern: None,
            };
        }

        let combined = format!("^(?:{})$", fragments.join("|"));
        let pattern = RegexBuilder::new(&combined)
            .case_insensitive(true)
            .dot_matches_new_line(true)
            .build()
            .ok();

        Self {
            match_all: false,
            pattern,
        }
    }

    pub fn matches(&self, path: &Path) -> bool {
        if self.match_all {
            return true;
        }

        let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
            return false;
        };

        self.pattern.as_ref().is_some_and(|re| re.is_match(name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_filter_matches_common_patterns_and_wildcards() {
        let all_empty = FileFilter::parse("");
        assert!(all_empty.matches(Path::new("a/b/file.rs")));
        assert!(all_empty.matches(Path::new("Makefile")));

        let all_star = FileFilter::parse(" * ");
        assert!(all_star.matches(Path::new("anything.bin")));

        let all_star_dot_star = FileFilter::parse("*.*");
        assert!(all_star_dot_star.matches(Path::new("anything.txt")));

        let exts = FileFilter::parse("*.cs; .rs, txt, Cargo.toml, Makefile");
        assert!(exts.matches(Path::new("Program.CS")));
        assert!(exts.matches(Path::new("src/main.rs")));
        assert!(exts.matches(Path::new("notes.txt")));
        assert!(exts.matches(Path::new("dir/Cargo.toml")));
        assert!(exts.matches(Path::new("dir/Makefile")));
        assert!(!exts.matches(Path::new("image.png")));
        assert!(!exts.matches(Path::new("other.toml")));

        let exact_m = FileFilter::parse("*.m");
        assert!(exact_m.matches(Path::new("a.m")));
        assert!(exact_m.matches(Path::new("A.M")));
        assert!(!exact_m.matches(Path::new("a.md")));
        assert!(!exact_m.matches(Path::new("a.m1")));
        assert!(!exact_m.matches(Path::new("m")));

        let m_star = FileFilter::parse("*.m*");
        assert!(m_star.matches(Path::new("a.m")));
        assert!(m_star.matches(Path::new("a.md")));
        assert!(m_star.matches(Path::new("a.m1")));
        assert!(m_star.matches(Path::new("a.mak")));
        assert!(!m_star.matches(Path::new("main.rs")));
        assert!(!m_star.matches(Path::new("my.txt")));

        let i_star = FileFilter::parse("*.i*");
        assert!(i_star.matches(Path::new("a.i")));
        assert!(i_star.matches(Path::new("a.inc")));
        assert!(i_star.matches(Path::new("a.ini")));
        assert!(i_star.matches(Path::new("a.i01")));
        assert!(!i_star.matches(Path::new("index.html")));

        let c_q = FileFilter::parse("*.c?");
        assert!(c_q.matches(Path::new("a.cs")));
        assert!(c_q.matches(Path::new("a.c1")));
        assert!(!c_q.matches(Path::new("a.c")));
        assert!(!c_q.matches(Path::new("a.cpp")));

        let prefix = FileFilter::parse("test_*.rs");
        assert!(prefix.matches(Path::new("src/test_foo.rs")));
        assert!(prefix.matches(Path::new("src/TEST_BAR.RS")));
        assert!(!prefix.matches(Path::new("src/foo_test.rs")));

        let combined = FileFilter::parse("*.m; *.m*, *.i*");
        assert!(combined.matches(Path::new("mod.m")));
        assert!(combined.matches(Path::new("mod.mak")));
        assert!(combined.matches(Path::new("cfg.ini")));
        assert!(!combined.matches(Path::new("main.rs")));
    }
}
