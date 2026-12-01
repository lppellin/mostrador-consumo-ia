//! Leitura e desenho de um medidor: anel de bateria com a porcentagem no meio.

use crate::config::MeterVisibility;
use crate::model::{Meter, Usage};
use crate::theme;
use crate::widgets::paint_text;
use chrono::{DateTime, Local, Utc};
use eframe::egui::{Align2, Painter, Pos2, Rect, pos2, vec2};
use std::sync::atomic::{AtomicU32, Ordering};

/// Escala dos medidores do painel flutuante. 1.0 fora do painel (faixa, avisos).
static UI_SCALE: AtomicU32 = AtomicU32::new(0x3F80_0000);

/// Tamanho em pixels de logicos: `value` vezes a escala ativa.
pub fn px(value: f32) -> f32 {
    value * f32::from_bits(UI_SCALE.load(Ordering::Relaxed))
}

/// Ativa uma escala enquanto existir; ao sair, volta a 1.0.
pub struct ScaleGuard;

impl ScaleGuard {
    pub fn new(scale: f32) -> Self {
        UI_SCALE.store(scale.to_bits(), Ordering::Relaxed);
        Self
    }
}

impl Drop for ScaleGuard {
    fn drop(&mut self) {
        UI_SCALE.store(1.0f32.to_bits(), Ordering::Relaxed);
    }
}

/// Um medidor pronto para desenhar.
pub struct Reading {
    pub meter: Meter,
    pub pct: f32,
    pub resets_at: Option<DateTime<Utc>>,
}

impl Reading {
    /// Nome da janela, como "Sessão 5h".
    pub fn tag(&self) -> String {
        format!("{} {}", self.meter.title(), self.meter.short())
    }

    fn pct_label(&self) -> String {
        format!("{:.0}%", self.pct)
    }

    /// Uma linha com nome, porcentagem e renovacao, como "Sessão 5h: 27% · renova às 18:30".
    pub fn summary(&self) -> String {
        format!("{}: {} · {}", self.tag(), self.pct_label(), self.reset_detail())
    }

    /// Quando a janela renova, por extenso: "renova às 18:30" ou "renova em 6d 5h".
    pub fn reset_detail(&self) -> String {
        reset_text(self.meter, self.resets_at, ResetStyle::Long)
    }
}

/// Medidores marcados como visiveis: sessao e depois semana.
pub fn readings(usage: &Usage, visibility: &MeterVisibility) -> Vec<Reading> {
    [Meter::Session, Meter::Weekly]
        .into_iter()
        .filter(|&meter| visibility.get(meter))
        .map(|meter| {
            let window = usage.window(meter);
            Reading { meter, pct: window.used_pct, resets_at: window.resets_at }
        })
        .collect()
}

/// Divide `area` em `count` colunas iguais.
pub fn columns(area: Rect, count: usize) -> impl Iterator<Item = Rect> {
    let width = area.width() / count.max(1) as f32;
    (0..count).map(move |i| {
        Rect::from_min_size(
            pos2(area.left() + i as f32 * width, area.top()),
            vec2(width, area.height()),
        )
    })
}

fn draw_ring_with_pct(
    painter: &Painter,
    center: Pos2,
    radius: f32,
    thickness: f32,
    pct_size: f32,
    reading: &Reading,
) {
    theme::draw_gauge(painter, center, radius, thickness, reading.pct);
    paint_text(
        painter,
        center,
        Align2::CENTER_CENTER,
        reading.pct_label(),
        pct_size,
        theme::TEXT,
    );
}

// --- Medidor vertical, usado no painel flutuante (sem fundo) ---

pub fn stacked_width() -> f32 {
    px(52.0)
}
pub fn stacked_height() -> f32 {
    px(60.0)
}
fn stacked_radius() -> f32 {
    px(15.0)
}
fn stacked_thickness() -> f32 {
    px(4.0)
}

/// Altura do centro do anel dentro da celula vertical.
pub fn stacked_ring_y(cell_top: f32) -> f32 {
    cell_top + stacked_radius() + stacked_thickness() / 2.0 + px(2.0)
}

/// Anel com a porcentagem, e abaixo a inicial com a janela e a previsao de renovacao.
pub fn draw_stacked_cell(painter: &Painter, cell: Rect, reading: &Reading) {
    let center = pos2(cell.center().x, stacked_ring_y(cell.top()));
    draw_ring_with_pct(painter, center, stacked_radius(), stacked_thickness(), px(9.5), reading);

    let tag_y = center.y + stacked_radius() + px(11.0);
    paint_text(
        painter,
        pos2(center.x, tag_y),
        Align2::CENTER_CENTER,
        reading.tag(),
        px(8.5),
        theme::ACCENT,
    );
    paint_text(
        painter,
        pos2(center.x, tag_y + px(10.0)),
        Align2::CENTER_CENTER,
        reset_text(reading.meter, reading.resets_at, ResetStyle::Short),
        px(7.5),
        theme::MUTED,
    );
}

// --- Medidor lateral, usado na faixa da barra de tarefas ---

fn side_radius() -> f32 {
    px(12.0)
}
fn side_thickness() -> f32 {
    px(3.0)
}
fn side_text_gap() -> f32 {
    px(9.0)
}
fn side_line_gap() -> f32 {
    px(13.0)
}

/// Anel na esquerda da celula e, ao lado, a inicial com a janela e a renovacao.
pub fn draw_side_cell(painter: &Painter, cell: Rect, reading: &Reading) {
    let edge = side_radius() + side_thickness() / 2.0;
    let center = pos2(cell.left() + edge + 2.0, cell.center().y);
    draw_ring_with_pct(painter, center, side_radius(), side_thickness(), 8.5, reading);

    let text_x = center.x + edge + side_text_gap();
    paint_text(
        painter,
        pos2(text_x, cell.center().y - side_line_gap() / 2.0),
        Align2::LEFT_CENTER,
        reading.tag(),
        10.0,
        theme::ACCENT,
    );
    paint_text(
        painter,
        pos2(text_x, cell.center().y + side_line_gap() / 2.0),
        Align2::LEFT_CENTER,
        reset_text(reading.meter, reading.resets_at, ResetStyle::Long),
        9.0,
        theme::MUTED,
    );
}

pub const EXPANDED_CELL_WIDTH: f32 = 111.0;
pub fn compact_cell_width() -> f32 {
    px(34.0)
}

/// So o anel com a porcentagem, para a faixa compacta (os detalhes ficam na dica).
pub fn draw_compact_cell(painter: &Painter, cell: Rect, reading: &Reading) {
    draw_ring_with_pct(painter, cell.center(), side_radius(), side_thickness(), px(8.5), reading);
}

// --- Texto de renovacao ---

#[derive(Clone, Copy)]
enum ResetStyle {
    Short,
    Long,
}

/// Quando a janela renova: horario local para a sessao, tempo restante para a semana.
fn reset_text(meter: Meter, resets_at: Option<DateTime<Utc>>, style: ResetStyle) -> String {
    let Some(at) = resets_at else {
        return "sem previsão".to_owned();
    };
    let secs = (at - Utc::now()).num_seconds();
    if secs <= 0 {
        return "renovando".to_owned();
    }
    let (prefix_time, prefix_left) = match style {
        ResetStyle::Short => ("às", "em"),
        ResetStyle::Long => ("renova às", "renova em"),
    };
    match meter {
        Meter::Session => format!("{prefix_time} {}", at.with_timezone(&Local).format("%H:%M")),
        Meter::Weekly => format!("{prefix_left} {}", countdown(secs)),
    }
}

fn countdown(secs: i64) -> String {
    if secs < 3600 {
        format!("{}min", (secs + 59) / 60)
    } else if secs < 86_400 {
        format!("{}h {}min", secs / 3600, (secs % 3600) / 60)
    } else {
        format!("{}d {}h", secs / 86_400, (secs % 86_400) / 3600)
    }
}

// --- Dica (tooltip) dos modos compactos ---

/// Area transparente reservada acima do widget para a dica.
pub fn tip_area_height() -> f32 {
    px(44.0)
}
pub fn tip_width() -> f32 {
    px(96.0)
}
fn tip_height() -> f32 {
    px(34.0)
}
fn tip_gap() -> f32 {
    px(4.0)
}

/// Dica com o nome do medidor e a renovacao, no alto da janela, centrada em `anchor_x`.
/// Fica fora do widget, entao pode ser mais larga que ele.
pub fn draw_tooltip(painter: &Painter, window_rect: Rect, anchor_x: f32, reading: &Reading) {
    let left = (anchor_x - tip_width() / 2.0).clamp(
        window_rect.left(),
        (window_rect.right() - tip_width()).max(window_rect.left()),
    );
    let top = window_rect.top() + tip_area_height() - tip_height() - tip_gap();
    let tip = Rect::from_min_size(pos2(left, top), vec2(tip_width(), tip_height()));

    painter.rect_filled(tip, eframe::egui::CornerRadius::same(px(6.0).round() as u8), theme::BG);
    paint_text(
        painter,
        pos2(tip.center().x, tip.top() + px(11.0)),
        Align2::CENTER_CENTER,
        reading.tag(),
        px(10.0),
        theme::ACCENT,
    );
    paint_text(
        painter,
        pos2(tip.center().x, tip.top() + px(24.0)),
        Align2::CENTER_CENTER,
        reading.reset_detail(),
        px(9.0),
        theme::MUTED,
    );
}
