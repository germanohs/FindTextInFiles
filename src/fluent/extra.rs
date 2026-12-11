//! Componentes deste projeto que seguem o padrão do kit mas não fazem parte dele.
//!
//! Regras (as mesmas de `widgets.rs`): função livre `fn(ui, ...) -> Response` (com
//! `mark_changed()` quando edita um valor; `bool` só em controle de várias partes), cores só de
//! `pal()`/`accent()`, medidas só de `tokens.rs`, pintar com `control_painter(ui)` para respeitar
//! o estado desabilitado, `focus_ring` em tudo que é clicável e `widget_info` para
//! acessibilidade. Atualizar o kit nunca apaga este arquivo.

#[allow(unused_imports)]
use eframe::egui::{
    self, Color32, FontId, Rect, Response, Role, Sense, Stroke, StrokeKind, Ui, WidgetInfo, pos2,
    vec2,
};

#[allow(unused_imports)]
use super::{theme::*, tokens::*, widgets::*};

// ── Cores de destaque oferecidas ao usuário ──
/// Uma opção de cor de destaque: chave salva nas configurações, nome exibido e a cor base
/// (os tons para cada tema são derivados pelo kit em `set_theme`).
#[derive(Debug, Clone, Copy)]
pub struct AccentChoice {
    pub key: &'static str,
    pub name: &'static str,
    pub base: Color32,
}

/// Cores da paleta de personalização do Windows 11 (Configurações > Cores).
pub const ACCENT_CHOICES: [AccentChoice; 7] = [
    AccentChoice {
        key: "azul",
        name: "Azul",
        base: ACCENT_BLUE,
    },
    AccentChoice {
        key: "verde",
        name: "Verde",
        base: Color32::from_rgb(0x10, 0x7C, 0x10),
    },
    AccentChoice {
        key: "turquesa",
        name: "Turquesa",
        base: Color32::from_rgb(0x03, 0x83, 0x87),
    },
    AccentChoice {
        key: "roxo",
        name: "Roxo",
        base: Color32::from_rgb(0x74, 0x4D, 0xA9),
    },
    AccentChoice {
        key: "rosa",
        name: "Rosa",
        base: Color32::from_rgb(0xC3, 0x00, 0x52),
    },
    AccentChoice {
        key: "laranja",
        name: "Laranja",
        base: Color32::from_rgb(0xCA, 0x50, 0x10),
    },
    AccentChoice {
        key: "grafite",
        name: "Grafite",
        base: Color32::from_rgb(0x51, 0x5C, 0x6B),
    },
];

/// Índice da cor com a chave `key` (a primeira, azul, se a chave não existir).
pub fn accent_choice_index(key: &str) -> usize {
    ACCENT_CHOICES
        .iter()
        .position(|a| a.key == key)
        .unwrap_or(0)
}

/// Linha de amostras de cor clicáveis. Devolve `true` quando a escolha mudou.
pub fn accent_picker(ui: &mut Ui, selected: &mut usize) -> bool {
    let p = pal();
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = SP_XS;
        for (i, choice) in ACCENT_CHOICES.iter().enumerate() {
            let (rect, resp) = ui.allocate_exact_size(vec2(SP_XL, SP_XL), Sense::click());
            resp.widget_info(|| {
                WidgetInfo::selected(
                    Role::RadioButton,
                    ui.is_enabled(),
                    *selected == i,
                    choice.name,
                )
            });
            if ui.is_rect_visible(rect) {
                let painter = ui.painter();
                painter.rect_filled(rect.shrink(3.0), cr(RADIUS_CONTROL), choice.base);
                if *selected == i {
                    painter.rect_stroke(
                        rect.shrink(0.5),
                        cr(RADIUS_CONTROL + 2),
                        Stroke::new(1.5, p.text),
                        StrokeKind::Inside,
                    );
                } else if resp.hovered() {
                    painter.rect_stroke(
                        rect.shrink(0.5),
                        cr(RADIUS_CONTROL + 2),
                        Stroke::new(1.0, p.control_strong),
                        StrokeKind::Inside,
                    );
                }
            }
            focus_ring(ui, &resp, RADIUS_CONTROL);
            if tooltip(resp, choice.name).clicked() && *selected != i {
                *selected = i;
                changed = true;
            }
        }
    });
    changed
}

// ── Realce de ocorrência em texto ──
/// Cores do "marca-texto" de uma ocorrência encontrada: (fundo, texto). O WinUI não tem um token
/// para isso; os dois temas usam o amarelo de realce com texto escuro para manter o contraste.
pub fn match_highlight() -> (Color32, Color32) {
    if is_dark() {
        (argb(0xFFFFD54F), argb(0xFF000000))
    } else {
        (argb(0xFFFFE564), argb(0xE4000000))
    }
}

// ── Indicador de estado ──
/// Ponto colorido de 8px (estado de uma operação), centralizado numa caixa da altura da linha.
pub fn status_dot(ui: &mut Ui, color: Color32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(SP_S, ICON), Sense::hover());
    if ui.is_rect_visible(rect) {
        ui.painter().circle_filled(rect.center(), 4.0, color);
    }
    resp
}

// ── ComboBox editável ──
/// O que `editable_combo` devolve: a resposta do campo de texto, a do botão que abre a lista e o
/// retângulo do flyout quando ele está aberto.
pub struct EditableCombo {
    pub text: Response,
    pub toggle: Response,
    pub popup_rect: Option<Rect>,
}

/// ComboBox editável (`IsEditable="True"` no WinUI): caixa de texto livre com um botão que abre
/// a lista de valores anteriores; escolher um item substitui o texto.
/// Use dentro de um layout da direita para a esquerda: o botão (de largura `toggle_width`) fica
/// na ponta direita e o campo ocupa o resto da linha.
pub fn editable_combo(
    ui: &mut Ui,
    id_salt: &str,
    value: &mut String,
    items: &[String],
    hint: &str,
    toggle_width: f32,
) -> EditableCombo {
    let p = pal();
    let popup_id = ui.make_persistent_id(id_salt);
    let is_open = egui::Popup::is_id_open(ui.ctx(), popup_id);

    let toggle = tooltip(
        button_sized(ui, BtnKind::Standard, None, "", toggle_width),
        "Histórico",
    );
    if ui.is_rect_visible(toggle.rect) {
        let (painter, enabled) = control_painter(ui);
        let color = if enabled {
            p.text_secondary
        } else {
            p.text_disabled
        };
        let dir = if is_open {
            egui::Vec2::UP
        } else {
            egui::Vec2::DOWN
        };
        chevron(&painter, toggle.rect.center(), dir, color);
    }
    let text = text_box(ui, value, hint, ui.available_width());

    // O flyout abre embaixo do campo inteiro (texto + botão), com a mesma largura.
    let mut anchor = text.rect.union(toggle.rect);
    if let Some(to_global) = ui.ctx().layer_transform_to_global(toggle.layer_id) {
        anchor = to_global * anchor;
    }
    let popup = egui::Popup::menu(&toggle)
        .id(popup_id)
        .anchor(egui::PopupAnchor::ParentRect(anchor))
        .align(egui::RectAlign::BOTTOM_START)
        .width(anchor.width())
        .close_behavior(egui::PopupCloseBehavior::CloseOnClick)
        .show(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.set_min_width(ui.available_width());
            if items.is_empty() {
                ui.label(
                    egui::RichText::new("Sem histórico ainda")
                        .size(BODY)
                        .color(p.text_secondary),
                );
                return;
            }
            egui::ScrollArea::vertical()
                .max_height(ITEM_H * 7.0)
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    for item in items {
                        if combo_item(ui, value == item, item).clicked() {
                            value.clone_from(item);
                        }
                    }
                });
        });

    EditableCombo {
        text,
        toggle,
        popup_rect: popup.map(|r| r.response.rect),
    }
}
