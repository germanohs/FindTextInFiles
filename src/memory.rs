//! Devolução de memória ao sistema operacional.
//!
//! Quando o Rust libera objetos (`drop`), o alocador do sistema nem sempre
//! devolve as páginas ao sistema na hora: no Linux (glibc) elas ficam
//! guardadas para reuso, e o processo continua aparecendo com o consumo
//! antigo. `malloc_trim` manda devolver o que estiver livre.

/// Devolve ao sistema operacional a memória já liberada pelo programa.
/// Custa alguns milissegundos: chame fora do caminho quente (nunca por quadro).
pub fn release_unused() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        unsafe extern "C" {
            fn malloc_trim(pad: usize) -> i32;
        }
        // SAFETY: `malloc_trim` é uma função da glibc sem pré-condições; só
        // pede ao alocador que devolva páginas livres ao sistema.
        unsafe {
            malloc_trim(0);
        }
    }
}

/// Libera `value` numa thread separada e depois devolve a memória ao sistema.
/// Usado para descartar os resultados da busca anterior (podem ser milhões de
/// linhas) sem travar a tela.
pub fn drop_in_background<T: Send + 'static>(value: T) {
    std::thread::spawn(move || {
        drop(value);
        release_unused();
    });
}
