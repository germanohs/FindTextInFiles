# Find Text In Files

[English](README.md) | **Português**

**Busca de texto dentro de muitos arquivos, escrita em Rust, com a aparência do Windows 11.**

O Find Text In Files procura um texto em todos os arquivos de uma pasta, incluindo as subpastas, e usa todos os núcleos do processador para isso. A interface é feita com egui e segue o padrão WinUI 3 (Fluent). O programa roda no Linux (Wayland e X11) e no Windows.

![Resultados da busca no tema claro](docs/images/resultados-claro.png)

![Resultados da busca no tema escuro](docs/images/resultados-escuro.png)

> A interface existe em português e inglês: segue o idioma do sistema e pode ser trocada em Configurações → Aparência → Idioma. As capturas de tela mostram a interface em inglês.

## O que roda em paralelo

| Tarefa | Como é feita |
|---|---|
| **Varredura de pastas** | Todos os núcleos percorrem as pastas e buscam nos arquivos ao mesmo tempo. |
| **Leitura e busca** | Cada arquivo é lido inteiro, até 32 MB, ou em blocos de 1 MB. Na maioria dos casos a busca acontece nos bytes, antes de qualquer decodificação, e a maioria dos arquivos sai daí sem ser decodificada. |
| **Arquivos binários** | Imagens, executáveis e outros binários são detectados e pulados. |
| **Resultados** | Os primeiros resultados aparecem enquanto a busca continua. A barra de status mostra o progresso e a contagem de arquivos. |
| **Memória** | Ao iniciar outra busca, a memória da anterior é devolvida ao sistema. |

## Recursos

- Busca por texto sem diferenciar maiúsculas de minúsculas, inclusive com acentos.
- Filtro de tipos de arquivo com curingas, separados por vírgula: `*.*`, `*.m`, `*.i*`.
- Lista de extensões ignoradas, editável. O botão **Padrão** restaura a lista original.
- Codificações ISO-8859-1 (Windows-1252), UTF-8 e IBM850. Um arquivo que começa com BOM UTF-8 é lido como UTF-8.
- Cada resultado mostra o número da linha e o trecho com o texto destacado. Clicar duas vezes no nome do arquivo abre o arquivo.
- Data e hora da última modificação logo depois do caminho. Um interruptor na página **Configurações** mostra ou esconde essa informação.
- Página **Configurações** com tema (claro, escuro ou do sistema), idioma (português do Brasil ou inglês) e cor de destaque. O painel de navegação lembra se ficou aberto ou fechado.

![Página Configurações com tema, idioma, cor de destaque e data de modificação](docs/images/configuracoes.png)

- **Exportar tudo** grava os caminhos com as linhas encontradas. **Exportar lista** grava só os caminhos.
- Histórico das pastas, dos tipos de arquivo e dos textos buscados.
- Tema claro, escuro ou o do sistema, com a cor de destaque que você escolher.
- No Linux, o programa cria ou atualiza o atalho no menu de aplicativos ao abrir.

## Baixar

Os binários ficam na página de [releases](https://github.com/germanohs/FindTextInFiles/releases):

| Sistema | Arquivo |
|---|---|
| Linux (x86-64) | `FindTextInFiles-<versão>-linux-x86_64.tar.gz` |
| Windows (x86-64) | `FindTextInFiles-<versão>-windows-x86_64.zip` |

Cada arquivo tem um `.sha256` ao lado para conferir a cópia:

```bash
sha256sum -c FindTextInFiles-0.0.2-linux-x86_64.tar.gz.sha256
```

No Linux, extraia o arquivo e rode `./FindTextInFilesRust`. No Windows, extraia o zip numa pasta em que você pode gravar (o programa salva as configurações em um arquivo JSON ao lado do executável) e abra `FindTextInFilesRust.exe`.

## Compilar

É preciso ter o Rust instalado. Na raiz do projeto:

```bash
cargo build --release                                              # versão padrão (wgpu)
cargo build --release --no-default-features --features usar-glow   # versão com OpenGL
```

A cada build de release o número de build é incrementado em `build_info.txt`, e esse número aparece no título da janela. O `.cargo/config.toml` deste repositório compila com `target-cpu=native`, o que é ótimo para a sua máquina, mas o binário pode não rodar em processadores mais antigos. Para distribuir, use `RUSTFLAGS="-C target-cpu=x86-64-v2"` antes do comando de build.

## Desempenho

Numa pasta com 124 mil arquivos (3,7 GB, a maioria de código-fonte e texto), buscando um termo de ocorrência rara, no Linux em um Intel Core i9-14900HX:

| Programa | Tempo |
|---|---:|
| Find Text In Files | cerca de 0,09 s |
| ripgrep | 0,09 a 0,15 s |
| ugrep | 0,15 s |
| grep (GNU) | 1,7 s |

Os números dos outros programas são de 10/12/2026, na mesma pasta. O resultado do Find Text In Files foi conferido byte a byte contra a versão anterior do próprio programa, nos mesmos casos. Os tempos variam conforme a máquina e o disco.

## Estado

A versão para Linux abre e mostra a janela, e as buscas foram conferidas com o mesmo código. A versão para Windows é compilada a partir desse código, mas ainda não foi testada num Windows real.

## Licença

MIT. Veja o arquivo [LICENSE](LICENSE).
