//! Pecas de desenho reaproveitadas pelo painel, pela faixa e pelas configuracoes.

use crate::theme;
use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Painter, Pos2, Rect, Sense, Ui, vec2};

const CARD_RADIUS: u8 = 10;
const BUTTON_RADIUS: u8 = 5;
const LINK_HIT_PADDING: f32 = 3.0;
const SHADOW: Color32 = Color32::from_black_alpha(150);

/// Funcao que desenha um icone dentro de um retangulo, com a cor dada.
pub type IconPainter = fn(&Painter, Rect, Color32);

pub fn paint_text(
    painter: &Painter,
    pos: Pos2,
    align: Align2,
    text: impl AsRef<str>,
    size: f32,
    color: Color32,
) {
    let font = FontId::proportional(size);
    // Sombra de 1 px: mantem o texto legivel quando o painel fica sem fundo.
    painter.text(pos + vec2(0.0, 1.0), align, text.as_ref(), font.clone(), SHADOW);
    painter.text(pos, align, text.as_ref(), font, color);
}

/// Texto que quebra linha dentro de `area` e fica centralizado nela.
pub fn paint_wrapped(painter: &Painter, area: Rect, text: &str, size: f32, color: Color32) {
    let galley = painter.layout(
        text.to_owned(),
        FontId::proportional(size),
        color,
        area.width(),
    );
    let top_left = area.center() - galley.size() / 2.0;
    painter.galley(top_left, galley, color);
}

/// Botao so com icone. Devolve `true` no clique.
pub fn icon_button(ui: &Ui, rect: Rect, id: &str, icon: IconPainter, idle: Color32) -> bool {
    let response = ui
        .interact(rect, ui.make_persistent_id(id), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let painter = ui.painter();
    if response.hovered() {
        painter.rect_filled(rect, CornerRadius::same(BUTTON_RADIUS), theme::HOVER);
    }
    icon(painter, rect, if response.hovered() { theme::TEXT } else { idle });
    response.clicked()
}

/// Texto clicavel em destaque. Devolve `true` no clique.
pub fn link(ui: &Ui, anchor: Pos2, align: Align2, text: &str) -> bool {
    let font = FontId::proportional(10.0);
    let size = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font.clone(), theme::ACCENT)
        .size();
    let rect = align.anchor_size(anchor, size).expand(LINK_HIT_PADDING);
    let response = ui
        .interact(rect, ui.make_persistent_id(text), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let color = if response.hovered() { theme::TEXT } else { theme::ACCENT };
    ui.painter().text(anchor, align, text, font, color);
    response.clicked()
}


/// Fundo arredondado do painel flutuante, sem borda nem sombra.
pub fn paint_card(painter: &Painter, rect: Rect) {
    painter.rect_filled(rect, CornerRadius::same(CARD_RADIUS), theme::BG);
}
