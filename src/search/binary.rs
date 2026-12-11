use std::path::Path;

const BINARY_CHECK_BYTES: usize = 8 * 1024;

// Lista PADRÃO de extensões binárias/não-texto. Só é usada quando o arquivo de
// configuração não existe ou o campo "Ignorar" está vazio; o usuário edita a lista na tela.
// (em ordem estritamente alfabética)
const DEFAULT_BINARY_EXTENSIONS: &[&str] = &[
    "3gp",
    "7z",
    "a",
    "aac",
    "accdb",
    "aiff",
    "apk",
    "appimage",
    "arj",
    "avi",
    "avif",
    "bin",
    "bmp",
    "bz2",
    "cab",
    "chm",
    "class",
    "crate",
    "cur",
    "db3",
    "dds",
    "deb",
    "dll",
    "dmg",
    "dng",
    "doc",
    "docx",
    "dot",
    "dotx",
    "drv",
    "dylib",
    "ear",
    "elf",
    "eot",
    "epub",
    "exe",
    "exr",
    "fdb",
    "flac",
    "flv",
    "gguf",
    "gif",
    "gz",
    "h5",
    "hdf5",
    "heic",
    "heif",
    "ico",
    "ilk",
    "img",
    "ipa",
    "ipch",
    "iso",
    "jar",
    "jpeg",
    "jpg",
    "lib",
    "lnk",
    "lz4",
    "lzma",
    "m4a",
    "m4v",
    "mdb",
    "mid",
    "midi",
    "mkv",
    "mobi",
    "mov",
    "mp3",
    "mp4",
    "mpeg",
    "mpg",
    "msi",
    "msp",
    "npy",
    "npz",
    "nupkg",
    "o",
    "obj",
    "ocx",
    "odp",
    "ods",
    "odt",
    "oga",
    "ogg",
    "onnx",
    "opus",
    "otf",
    "parquet",
    "pch",
    "pdb",
    "pdf",
    "pkg",
    "pkl",
    "png",
    "pps",
    "ppsx",
    "ppt",
    "pptx",
    "psd",
    "pyc",
    "pyd",
    "pyo",
    "qcow2",
    "rar",
    "raw",
    "rlib",
    "rmeta",
    "rpm",
    "safetensors",
    "scr",
    "so",
    "sqlite",
    "sqlite3",
    "sys",
    "tar",
    "tbz2",
    "tga",
    "tgz",
    "tif",
    "tiff",
    "ttf",
    "txz",
    "vhd",
    "vhdx",
    "vmdk",
    "war",
    "wasm",
    "wav",
    "webm",
    "webp",
    "whl",
    "wma",
    "wmv",
    "woff",
    "woff2",
    "xcf",
    "xls",
    "xlsb",
    "xlsm",
    "xlsx",
    "xz",
    "zip",
    "zst",
];

/// Texto padrão do campo "Ignorar" (ex.: "3gp, 7z, a, aac, ...").
pub fn default_ignored_extensions() -> String {
    DEFAULT_BINARY_EXTENSIONS.join(", ")
}

/// Conjunto de extensões ignoradas, pré-processado uma vez por busca.
/// Aceita separadores vírgula, ponto e vírgula ou espaço, e os formatos
/// "exe", ".exe" ou "*.exe" (sem diferenciar maiúsculas/minúsculas).
pub struct IgnoredExtensions {
    sorted: Vec<String>,
}

impl IgnoredExtensions {
    pub fn parse(list: &str) -> Self {
        let mut sorted: Vec<String> = list
            .split([',', ';', ' ', '\t', '\n', '\r'])
            .map(|t| t.trim().trim_start_matches('*').trim_start_matches('.'))
            .filter(|t| !t.is_empty())
            .map(|t| t.to_lowercase())
            .collect();
        sorted.sort_unstable();
        sorted.dedup();
        Self { sorted }
    }

    pub fn matches(&self, path: &Path) -> bool {
        if self.sorted.is_empty() {
            return false;
        }
        let Some(ext) = path.extension().and_then(|s| s.to_str()) else {
            return false;
        };
        if ext.len() > 32 {
            return false;
        }
        if ext.bytes().any(|b| b.is_ascii_uppercase()) || !ext.is_ascii() {
            let lower = ext.to_lowercase();
            return self.sorted.binary_search(&lower).is_ok();
        }
        self.sorted
            .binary_search_by(|probe| probe.as_str().cmp(ext))
            .is_ok()
    }
}

fn has_binary_magic(buf: &[u8]) -> bool {
    const MAGIC_PREFIXES: &[&[u8]] = &[
        b"\x7fELF",             // ELF
        b"%PDF-",               // PDF
        b"\x89PNG\r\n\x1a\n",   // PNG
        b"\xff\xd8\xff",        // JPEG
        b"GIF87a",              // GIF87a
        b"GIF89a",              // GIF89a
        b"PK\x03\x04",          // ZIP / OOXML / JAR
        b"PK\x05\x06",          // ZIP vazio
        b"PK\x07\x08",          // ZIP spanned
        b"\x1f\x8b\x08",        // GZIP
        b"7z\xbc\xaf\x27\x1c",  // 7z
        b"Rar!\x1a\x07",        // RAR
        b"\xfd7zXZ\x00",        // XZ
        b"\x28\xb5\x2f\xfd",    // Zstandard
        b"\xca\xfe\xba\xbe",    // Java class / Mach-O fat
        b"\xfe\xed\xfa\xce",    // Mach-O 32 BE
        b"\xfe\xed\xfa\xcf",    // Mach-O 64 BE
        b"\xce\xfa\xed\xfe",    // Mach-O 32 LE
        b"\xcf\xfa\xed\xfe",    // Mach-O 64 LE
        b"SQLite format 3\x00", // SQLite 3
        b"fLaC",                // FLAC
        b"wOFF",                // WOFF
        b"wOF2",                // WOFF2
        b"\xff\xfe",            // UTF-16 LE / UTF-32 LE BOM
        b"\xfe\xff",            // UTF-16 BE BOM
    ];

    if MAGIC_PREFIXES.iter().any(|prefix| buf.starts_with(prefix)) {
        return true;
    }

    // BZip2: "BZh" + nível ('1'..'9') + pi magic 0x314159265359
    if buf.len() >= 10
        && buf.starts_with(b"BZh")
        && (b'1'..=b'9').contains(&buf[3])
        && &buf[4..10] == b"\x31\x41\x59\x26\x53\x59"
    {
        return true;
    }

    // RIFF (WAVE / AVI / WEBP)
    if buf.len() >= 12
        && buf.starts_with(b"RIFF")
        && matches!(&buf[8..12], b"WAVE" | b"AVI " | b"WEBP")
    {
        return true;
    }

    false
}

pub fn is_probably_binary(buf: &[u8]) -> bool {
    if buf.is_empty() {
        return false;
    }

    let sample = &buf[..buf.len().min(BINARY_CHECK_BYTES)];
    if has_binary_magic(sample) {
        return true;
    }

    if memchr::memchr(0, sample).is_some() {
        return true;
    }
    // Contagem sem desvios, somando em u8 por blocos de 255 bytes: assim o
    // compilador vetoriza (16 a 32 bytes por instrução).
    let mut suspicious: usize = sample
        .chunks(255)
        .map(|c| c.iter().map(|&b| is_suspicious_byte(b) as u8).sum::<u8>() as usize)
        .sum();
    // Ctrl+Z (EOF legado DOS) é aceito apenas como último byte de um arquivo que coube no buffer
    if buf.len() <= BINARY_CHECK_BYTES && sample[sample.len() - 1] == 0x1A {
        suspicious -= 1;
    }

    suspicious * 100 > sample.len() || suspicious >= 8
}

/// 0x01..=0x08 | 0x0E..=0x1A | 0x1C..=0x1F | 0x7F
#[inline(always)]
fn is_suspicious_byte(b: u8) -> bool {
    (b.wrapping_sub(0x01) < 8)
        | (b.wrapping_sub(0x0E) < 13)
        | (b.wrapping_sub(0x1C) < 4)
        | (b == 0x7F)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_binary_extensions_is_strictly_sorted() {
        assert!(
            DEFAULT_BINARY_EXTENSIONS.windows(2).all(|w| w[0] < w[1]),
            "DEFAULT_BINARY_EXTENSIONS deve estar em ordem alfabética estrita"
        );
    }

    #[test]
    fn ignored_extensions_parse_formats_and_roundtrip_default() {
        let set = IgnoredExtensions::parse(" *.EXE; .dll , zip  pdf;;");
        for f in ["a.exe", "b.DLL", "c.zip", "d.Pdf"] {
            assert!(set.matches(Path::new(f)), "{f}");
        }
        assert!(!set.matches(Path::new("main.rs")));
        assert!(!IgnoredExtensions::parse("").matches(Path::new("a.exe")));

        let default = IgnoredExtensions::parse(&default_ignored_extensions());
        assert_eq!(default.sorted.len(), DEFAULT_BINARY_EXTENSIONS.len());
    }

    #[test]
    fn known_binary_extension_filtering() {
        let set = IgnoredExtensions::parse(&default_ignored_extensions());
        let is_known_binary_extension = |p: &Path| set.matches(p);
        for binary_file in [
            "app.exe",
            "manual.PDF",
            "foto.png",
            "video.mp4",
            "arquivo.zip",
            "planilha.xlsx",
            "doc.docx",
            "instalador.msi",
            "disco.iso",
            "libfoo.so",
        ] {
            assert!(
                is_known_binary_extension(Path::new(binary_file)),
                "Esperava que {binary_file} fosse reconhecido como extensão binária"
            );
        }

        for text_or_code_file in [
            "main.rs",
            "index.ts",
            "icone.svg",
            "modulo.m",
            "README.md",
            "dados.m1",
            "header.i",
            "config.inc",
            "setup.ini",
            "notas.txt",
            "registro.dat",
            "Makefile",
        ] {
            assert!(
                !is_known_binary_extension(Path::new(text_or_code_file)),
                "Não esperava que {text_or_code_file} fosse bloqueado pela extensão"
            );
        }
    }

    #[test]
    fn binary_content_detection() {
        // Textos válidos aceitos
        assert!(!is_probably_binary(b""));
        assert!(!is_probably_binary(
            "Texto normal com acentuação 🚀\n".as_bytes()
        ));
        assert!(!is_probably_binary(
            b"A\xe7\xe3o e c\xf3digo ISO-8859-1\r\n"
        ));
        assert!(!is_probably_binary(b"A\x87\xc6o IBM850\r\n"));
        assert!(!is_probably_binary(b"\xef\xbb\xbfUTF-8 com BOM\n"));
        assert!(!is_probably_binary(b"\x1b[31mTexto com ANSI\x1b[0m\n"));
        assert!(!is_probably_binary(b"Arquivo DOS legado\r\n\x1a"));

        // Binários e assinaturas mágicas rejeitados
        assert!(is_probably_binary(b"ELF\x00binarydata"));
        assert!(is_probably_binary(b"%PDF-1.7\n"));
        assert!(is_probably_binary(b"\x89PNG\r\n\x1a\n"));
        assert!(is_probably_binary(b"\xff\xd8\xff\xe0JFIF"));
        assert!(is_probably_binary(b"PK\x03\x04conteudo_zip"));
        assert!(is_probably_binary(b"\x7fELF\x02\x01\x01"));
        assert!(is_probably_binary(b"BZh9\x31\x41\x59\x26\x53\x59data"));
        assert!(is_probably_binary(b"RIFF\x24\x00\x00\x00WAVEfmt "));
        assert!(is_probably_binary(b"\xff\xfeT\x00e\x00x\x00t\x00"));
        assert!(is_probably_binary(&[
            0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08
        ]));
    }
}
