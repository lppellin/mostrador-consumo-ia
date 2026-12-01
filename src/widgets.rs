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

/// Controla quando a area da dica pode ser revelada. A dica e desenhada no primeiro quadro com o
/// mouse em cima, mas a area so e liberada no quadro seguinte: assim a janela ja tem a imagem
/// pronta quando aparece, e nao mostra por um instante o fundo antigo do Windows.
pub fn tip_ready(ctx: &egui::Context, key: &str, hovered: bool) -> bool {
    let id = egui::Id::NULL.with(key);
    let frames: u32 = ctx.data(|data| data.get_temp(id)).unwrap_or(0);
    let frames = if hovered { frames.saturating_add(1) } else { 0 };
    ctx.data_mut(|data| data.insert_temp(id, frames));
    if hovered && frames < 2 {
        ctx.request_repaint();
    }
    frames >= 2
}
