//! Testes de layout da página "Buscar" (rodam a tela inteira: navegação,
//! barra de status e página).

use super::*;
use crate::fluent::{Language, set_language};
use crate::models::{DEFAULT_HEIGHT, DEFAULT_WIDTH, MIN_HEIGHT, MIN_WIDTH};
use controls_panel::FIELD_HEIGHT;

/// Contexto de teste com o kit instalado (fontes e ícones), como no app.
/// Sempre em português: o idioma é global e os testes rodam em paralelo.
fn test_ctx() -> egui::Context {
    let ctx = egui::Context::default();
    let history = AppHistory {
        language: "pt-BR".to_string(),
        ..Default::default()
    };
    appearance::install(&ctx, &history);
    set_language(Language::PtBr);
    ctx
}

#[test]
fn top_panel_buttons_are_fully_visible_without_clipping() {
    for (w, h) in [
        (MIN_WIDTH, MIN_HEIGHT),
        (800.0, 600.0),
        (DEFAULT_WIDTH, DEFAULT_HEIGHT),
    ] {
        let ctx = test_ctx();
        // Painel de navegação aberto: é o caso com menos espaço para a página
        let history = AppHistory {
            nav_collapsed: false,
            ..Default::default()
        };
        let mut app = FindTextApp::from_history(history, PathBuf::from("history.json"), None);

        let mut rects = None;
        for _ in 0..2 {
            let raw_input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(w, h),
                )),
                ..Default::default()
            };
            let mut output = ctx.run_ui(raw_input, |ui| {
                rects = app.draw(ui);
            });
            output.textures_delta.clear();
        }

        let rects = rects.expect("top panel rects");
        // Janela estreita: a navegação ocupa um trilho ou vira o botão de menu
        let min_field = if w < 1000.0 { 200.0 } else { 500.0 };
        let panel = rects.panel;

        for (name, rect) in [
            ("folder_text", rects.folder_text),
            ("folder_combo", rects.folder_combo),
            ("browse_button", rects.browse_button),
            ("types_text", rects.types_text),
            ("types_combo", rects.types_combo),
            ("search_text", rects.search_text),
            ("search_combo", rects.search_combo),
            ("ignored_text", rects.ignored_text),
            ("ignored_reset", rects.ignored_reset),
        ] {
            assert!(
                rect.right() <= panel.right() + 0.5,
                "{name} cortado à direita em {w}x{h}: {rect:?} vs panel {panel:?}"
            );
            assert!(
                rect.left() >= panel.left() - 0.5,
                "{name} fora à esquerda em {w}x{h}: {rect:?} vs panel {panel:?}"
            );
            assert!(
                rect.top() >= panel.top() - 0.5 && rect.bottom() <= panel.bottom() + 0.5,
                "{name} cortado verticalmente em {w}x{h}: {rect:?} vs panel {panel:?}"
            );
        }

        for (name, rect) in [
            ("folder_combo", rects.folder_combo),
            ("types_combo", rects.types_combo),
            ("search_combo", rects.search_combo),
        ] {
            assert!(
                (rect.height() - FIELD_HEIGHT).abs() <= 1.0,
                "{name} com altura diferente de {FIELD_HEIGHT} em {w}x{h}: {}",
                rect.height()
            );
        }

        assert!(
            rects.folder_text.right() <= rects.folder_combo.left() + 0.5,
            "folder_text sobrepõe folder_combo em {w}x{h}: {:?} vs {:?}",
            rects.folder_text,
            rects.folder_combo
        );
        assert!(
            rects.folder_combo.right() <= rects.browse_button.left() + 0.5,
            "folder_combo sobrepõe browse_button em {w}x{h}: {:?} vs {:?}",
            rects.folder_combo,
            rects.browse_button
        );
        assert!(
            rects.types_text.right() <= rects.types_combo.left() + 0.5,
            "types_text sobrepõe types_combo em {w}x{h}: {:?} vs {:?}",
            rects.types_text,
            rects.types_combo
        );
        assert!(
            rects.ignored_text.right() <= rects.ignored_reset.left() + 0.5
                && rects.ignored_text.width() > min_field,
            "ignored_text sobrepõe o botão ou ficou estreito em {w}x{h}: {:?} vs {:?}",
            rects.ignored_text,
            rects.ignored_reset
        );
        assert!(
            rects.search_text.right() <= rects.search_combo.left() + 0.5,
            "search_text sobrepõe search_combo em {w}x{h}: {:?} vs {:?}",
            rects.search_text,
            rects.search_combo
        );

        // Grade: todos os campos de texto começam e terminam no mesmo ponto
        for (name, rect) in [
            ("types_text", rects.types_text),
            ("ignored_text", rects.ignored_text),
            ("search_text", rects.search_text),
        ] {
            assert!(
                (rect.left() - rects.folder_text.left()).abs() <= 0.5
                    && (rect.right() - rects.folder_text.right()).abs() <= 0.5,
                "{name} desalinhado do campo Pasta em {w}x{h}: {rect:?} vs {:?}",
                rects.folder_text
            );
        }
        // ... e a coluna de acessórios termina na mesma borda direita
        for (name, rect) in [
            ("types_combo", rects.types_combo),
            ("ignored_reset", rects.ignored_reset),
            ("search_combo", rects.search_combo),
        ] {
            assert!(
                (rect.right() - rects.browse_button.right()).abs() <= 0.5,
                "{name} com borda direita diferente em {w}x{h}: {rect:?} vs {:?}",
                rects.browse_button
            );
        }

        assert!(
            rects.folder_text.width() > min_field
                && rects.types_text.width() > min_field
                && rects.search_text.width() > min_field,
            "TextEdit não expandiu adequadamente em {w}x{h}: folder={}, types={}, search={}",
            rects.folder_text.width(),
            rects.types_text.width(),
            rects.search_text.width()
        );
    }
}

#[test]
fn editable_combobox_popup_opens_with_full_field_width() {
    let ctx = test_ctx();
    let history = AppHistory {
        folder_paths: vec![
            "/home/germano/projetos/rust".to_string(),
            "/tmp/teste".to_string(),
        ],
        ..Default::default()
    };
    let mut app = FindTextApp::from_history(history, PathBuf::from("history.json"), None);
    let screen =
        egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(DEFAULT_WIDTH, DEFAULT_HEIGHT));

    let mut rects = None;
    for _ in 0..2 {
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| {
                rects = app.draw(ui);
            },
        );
        out.textures_delta.clear();
    }

    let click_pos = rects.as_ref().expect("rects").folder_combo.center();

    for pressed in [true, false] {
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                events: vec![
                    egui::Event::PointerMoved(click_pos),
                    egui::Event::PointerButton {
                        pos: click_pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                ..Default::default()
            },
            |ui| {
                rects = app.draw(ui);
            },
        );
        out.textures_delta.clear();
    }

    let mut out = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        },
        |ui| {
            rects = app.draw(ui);
        },
    );
    out.textures_delta.clear();

    let rects = rects.expect("rects após clique");
    let popup_rect = rects
        .folder_popup
        .expect("Popup do EditableComboBox deveria estar aberto após clicar na seta");

    assert!(
        popup_rect.top() >= rects.folder_text.bottom() - 1.0,
        "Popup deveria abrir abaixo do campo: popup={popup_rect:?}, field={:?}",
        rects.folder_text
    );
    assert!(
        popup_rect.width() >= rects.folder_text.width(),
        "Popup deveria abrir com largura total do campo: popup_w={}, field_w={}",
        popup_rect.width(),
        rects.folder_text.width()
    );
}

#[test]
fn nav_pane_starts_closed_and_its_state_survives_restart() {
    let ctx = test_ctx();
    let path = std::env::temp_dir().join(format!("ftif_nav_{}.json", std::process::id()));
    let _ = std::fs::remove_file(&path);

    // Sem arquivo de configuração: o painel começa recolhido
    let history = history::load_history(&path, None);
    let mut app = FindTextApp::from_history(history, path.clone(), None);
    assert!(app.nav.collapsed, "o painel deveria começar recolhido");

    // Janela larga: o botão de menu abre o painel
    let screen =
        egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(DEFAULT_WIDTH, DEFAULT_HEIGHT));
    // Centro do botão de menu: margem de 4 do painel + metade dos 40x36 do botão
    let menu = egui::pos2(24.0, 22.0);
    let mut frame = |events: Vec<egui::Event>| {
        let input = egui::RawInput {
            screen_rect: Some(screen),
            events,
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| {
            let _ = app.draw(ui);
        });
        out.textures_delta.clear();
    };
    frame(Vec::new());
    frame(Vec::new());
    for pressed in [true, false] {
        frame(vec![
            egui::Event::PointerMoved(menu),
            egui::Event::PointerButton {
                pos: menu,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            },
        ]);
    }
    assert!(!app.nav.collapsed, "o botão de menu deveria abrir o painel");

    // Fechar a janela grava o estado; a próxima abertura o restaura
    app.save_history(DEFAULT_WIDTH, DEFAULT_HEIGHT);
    let history = history::load_history(&path, None);
    let _ = std::fs::remove_file(&path);
    let reopened = FindTextApp::from_history(history, path, None);
    assert!(
        !reopened.nav.collapsed,
        "o painel aberto deveria voltar aberto"
    );
}

#[test]
fn results_are_sorted_off_thread_and_rows_follow_the_new_order() {
    use crate::models::LineResult;
    let file = |path: &str, lines: usize| FileSearchResult {
        file_path: path.to_string(),
        modified: None,
        lines: (0..lines)
            .map(|n| LineResult {
                line_number: n + 1,
                text: String::new(),
                matches: Vec::new(),
            })
            .collect(),
    };
    let results = vec![file("/c", 1), file("/a", 2), file("/b", 0)];
    let (order, rows) = sorted_rows(&results);
    let sorted = apply_order(results, &order);
    let paths: Vec<&str> = sorted.iter().map(|r| r.file_path.as_str()).collect();
    assert_eq!(paths, ["/a", "/b", "/c"]);

    // Cada arquivo: cabeçalho, uma linha por ocorrência e a linha em branco
    let shape: Vec<String> = rows
        .iter()
        .map(|row| match row {
            RowType::FileHeader(f) => format!("H{f}"),
            RowType::MatchLine(f, l) => format!("L{f}.{l}"),
            RowType::Blank => "-".to_string(),
        })
        .collect();
    assert_eq!(shape, ["H0", "L0.0", "L0.1", "-", "H1", "-", "H2", "L2.0", "-"]);
    for row in &rows {
        if let RowType::MatchLine(f, l) = row {
            assert!(*l < sorted[*f].lines.len());
        }
    }
}
