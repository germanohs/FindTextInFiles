pub const DEFAULT_WIDTH: f32 = 1366.0;
pub const DEFAULT_HEIGHT: f32 = 768.0;
pub const MIN_WIDTH: f32 = 480.0; // a navegação vira o modo Minimal (skill: conferir em 500 px)
pub const MIN_HEIGHT: f32 = 600.0;

#[derive(Clone, Debug)]
pub struct LineResult {
    pub line_number: usize,
    pub text: String,
    // Intervalos de bytes (start, end) garantidamente válidos em UTF-8 dentro de `text`
    pub matches: Vec<(usize, usize)>,
}

#[derive(Clone)]
pub struct FileSearchResult {
    pub file_path: String,
    /// Última modificação do arquivo, lida do mesmo `fstat` que a busca já
    /// faz para saber o tamanho. `None` se o sistema não informar.
    pub modified: Option<std::time::SystemTime>,
    pub lines: Vec<LineResult>,
}

// Mapeamento leve para a tela (Virtualização de Memória)
#[derive(Clone)]
pub enum RowType {
    FileHeader(usize),       // Índice do arquivo no vetor de resultados
    MatchLine(usize, usize), // Índice do arquivo, Índice da linha
    Blank,                   // Linha em branco separadora
}

// Mensagens enviadas da thread de busca para a UI
pub enum SearchMessage {
    Progress {
        visited: usize,    // arquivos já lidos/analisados (texto + ignorados)
        total: usize,      // arquivos da busca encontrados até agora na varredura
        total_final: bool, // true quando a varredura de pastas terminou
        processed: usize,
        found: usize,
        skipped_binary: usize,
    },
    Result(FileSearchResult),
    Finished {
        elapsed: std::time::Duration,
        visited: usize,
        total: usize,
        processed: usize,
        found: usize,
        skipped_binary: usize,
        cancelled: bool,
    },
}
