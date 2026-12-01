//! Faixa dentro da barra de tarefas: viewport proprio, sem decoracao.
//! Modo expandido: anel com nome e renovacao ao lado. Modo compacto: so o anel; nome e
//! renovacao aparecem numa dica acima da barra ao passar o mouse.

use crate::config::{AppConfig, TaskbarSide};
use crate::meter::{self, EXPANDED_CELL_WIDTH, Reading, compact_cell_width, tip_area_height, tip_width};
use crate::model::Meter;
use crate::model::Usage;
use crate::theme::{self, BAR_H};
use crate::widgets::{paint_text, tip_ready};
use crate::worker::Cmd;
use crate::window;
use eframe::egui::{self, Align2, Rect, Vec2, pos2, vec2};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

const MARGIN: f32 = 8.0;
const WINDOW_TITLE: &str = "Mostrador - barra de tarefas";
const BAND_REFRESH_INTERVAL: std::time::Duration = std::time::Duration::from_secs(1);

fn band_id() -> egui::ViewportId {
    egui::ViewportId::from_hash_of("taskbar-band")
}
const FALLBACK_TASKBAR_HEIGHT: f32 = 48.0;
/// Espaco a direita ocupado pela area de notificacao e pelo relogio.
const RIGHT_RESERVE: f32 = 300.0;
const PADDING_X: f32 = 6.0;
/// Largura minima da faixa: cabe o texto "indisponivel" quando ainda nao ha dados.
const MIN_CONTENT_WIDTH: f32 = 56.0;


/// Largura da faixa: acompanha quantos medidores estao visiveis.
fn content_width(cfg: &AppConfig) -> f32 {
    let count = [Meter::Session, Meter::Weekly]
        .into_iter()
        .filter(|&m| cfg.taskbar.get(m))
        .count()
        .max(1) as f32;
    let cell = if cfg.taskbar_compact { compact_cell_width() } else { EXPANDED_CELL_WIDTH };
    (count * cell + 2.0 * PADDING_X).max(MIN_CONTENT_WIDTH)
}

/// Tamanho da janela: a faixa e, no modo compacto, a area da dica por cima dela. A dica pode ser
/// mais larga que a faixa; o que sobra da janela e recortado enquanto nao ha dica.
fn window_size(cfg: &AppConfig) -> Vec2 {
    if cfg.taskbar_compact {
        vec2(content_width(cfg).max(tip_width()), BAR_H + tip_area_height())
    } else {
        vec2(content_width(cfg), BAR_H)
    }
}

fn band_tip_area(cfg: &AppConfig) -> f32 {
    if cfg.taskbar_compact { tip_area_height() } else { 0.0 }
}

/// Mostra (ou atualiza) a faixa. Chamado a cada quadro enquanto ela estiver ligada.
pub fn show(
    ctx: &egui::Context,
    snap: Arc<Mutex<Option<Usage>>>,
    cfg: AppConfig,
    tx: Sender<Cmd>,
) {
    let size = window_size(&cfg);
    let position = position(ctx, &cfg, size);
    let builder = egui::ViewportBuilder::default()
        .with_inner_size(size)
        .with_resizable(false)
        .with_decorations(false)
        .with_transparent(true)
        .with_has_shadow(false)
        .with_always_on_top()
        .with_taskbar(false)
        .with_position(position)
        .with_title(WINDOW_TITLE);

    follow_geometry(ctx, size, position);

    ctx.show_viewport_deferred(
        band_id(),
        builder,
        move |ui, _class| {
            let snap = snap.lock().ok().and_then(|guard| guard.clone());
            draw(ui, snap.as_ref(), &cfg, &tx);
        },
    );
    // A faixa e outro viewport: o egui so o redesenha com eventos nele (o mouse). Sem isto o
    // valor novo so apareceria ao passar o mouse; o 1 s mantem tambem os textos de renovacao.
    ctx.request_repaint_after_for(BAND_REFRESH_INTERVAL, band_id());
    // A janela so existe depois do primeiro quadro (e e recriada ao religar a faixa).
    window::remove_native_frame(WINDOW_TITLE);
    window::bring_to_top(WINDOW_TITLE);
}

/// Posicao da janela dentro da barra de tarefas, com a faixa centralizada na vertical.
/// No lado direito deixa livre o espaco da area de notificacao e do relogio.
fn position(ctx: &egui::Context, cfg: &AppConfig, size: Vec2) -> [f32; 2] {
    let (window_center, monitor, pixels_per_point) = ctx.input(|i| {
        let viewport = i.viewport();
        (
            viewport.outer_rect.map(|r| r.center()).unwrap_or_default(),
            viewport.monitor_size.unwrap_or_default(),
            viewport.native_pixels_per_point.unwrap_or(1.0).max(0.1),
        )
    });
    let strip = window::taskbar_strip(window_center, pixels_per_point).unwrap_or_else(|| {
        // Sem a faixa (barra oculta ou sem informacao): assume a borda inferior da tela.
        let screen = monitor / pixels_per_point;
        Rect::from_min_size(
            pos2(0.0, screen.y - FALLBACK_TASKBAR_HEIGHT),
            vec2(screen.x, FALLBACK_TASKBAR_HEIGHT),
        )
    });
    let x = match cfg.taskbar_side {
        TaskbarSide::Left => strip.left() + MARGIN,
        TaskbarSide::Right => strip.right() - size.x - RIGHT_RESERVE,
    };
    let band_top = strip.top() + (strip.height() - BAR_H) / 2.0;
    [x.max(strip.left()), (band_top - band_tip_area(cfg)).max(0.0)]
}

fn draw(ui: &mut egui::Ui, snap: Option<&Usage>, cfg: &AppConfig, tx: &Sender<Cmd>) {
    let window_rect = ui.max_rect();
    // A faixa fica no canto inferior esquerdo da janela e mede so a largura do conteudo; o que
    // sobra a direita (maior que a faixa por causa da dica) e recortado.
    let band = Rect::from_min_size(
        pos2(window_rect.left(), window_rect.bottom() - BAR_H),
        vec2(content_width(cfg), BAR_H),
    );

    let readings = snap
        .map(|snap| meter::readings(snap, &cfg.taskbar))
        .unwrap_or_default();
    let mut tip_shown = false;
    if readings.is_empty() {
        paint_text(
            ui.painter(),
            band.center(),
            Align2::CENTER_CENTER,
            "indisponível",
            8.5,
            theme::MUTED,
        );
    } else {
        let cells = Rect::from_min_max(
            band.min + vec2(PADDING_X, 0.0),
            pos2(band.right() - PADDING_X, band.bottom()),
        );
        tip_shown = draw_cells(ui, cells, window_rect, &readings, cfg.taskbar_compact, tx);
    }

    // Sem dica, a area acima da faixa e cortada para nao bloquear o mouse sobre a tela.
    let tip_ready = tip_ready(ui.ctx(), "band-tip", tip_shown);
    let hidden_rows = if cfg.taskbar_compact && !tip_ready {
        (tip_area_height() * ui.ctx().pixels_per_point()).round() as i32
    } else {
        1
    };
    let ppp = ui.ctx().pixels_per_point();
    let visible_width = if tip_ready { None } else { Some((content_width(cfg) * ppp).round() as i32) };
    window::clip_window(WINDOW_TITLE, hidden_rows, 0, visible_width);
}

/// Desenha os medidores. Devolve `true` se a dica de algum deles foi mostrada.
fn draw_cells(
    ui: &egui::Ui,
    cells: Rect,
    window_rect: Rect,
    readings: &[Reading],
    compact: bool,
    tx: &Sender<Cmd>,
) -> bool {
    let widths = if compact { compact_cell_width() } else { EXPANDED_CELL_WIDTH };
    let mut tip_shown = false;
    for (index, reading) in readings.iter().enumerate() {
        let cell = Rect::from_min_size(
            pos2(cells.left() + index as f32 * widths, cells.top()),
            vec2(widths, cells.height()),
        );
        // Clicar num medidor atualiza na hora.
        let response = ui
            .interact(cell, ui.make_persistent_id(("band-cell", index)), egui::Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if response.clicked() {
            let _ = tx.send(Cmd::Refresh);
        }
        if !compact {
            meter::draw_side_cell(ui.painter(), cell, reading);
            continue;
        }
        meter::draw_compact_cell(ui.painter(), cell, reading);
        if response.hovered() && !tip_shown {
            meter::draw_tooltip(ui.painter(), window_rect, cell.center().x, reading);
            tip_shown = true;
        }
    }
    tip_shown
}

/// Se o tamanho ou a posicao mudaram (medidor ligado ou desligado, modo compacto, lado da
/// barra), manda a janela ja aberta se ajustar; o construtor so vale na criacao.
fn follow_geometry(ctx: &egui::Context, size: Vec2, position: [f32; 2]) {
    let id = band_id();
    let key = egui::Id::NULL.with("band-geometry");
    let scale = ctx.pixels_per_point();
    let previous: Option<(Vec2, [f32; 2], f32)> = ctx.data(|data| data.get_temp(key));
    if previous == Some((size, position, scale)) {
        return;
    }
    ctx.data_mut(|data| data.insert_temp(key, (size, position, scale)));
    if previous.is_some() {
        ctx.send_viewport_cmd_to(id, egui::ViewportCommand::InnerSize(size));
        ctx.send_viewport_cmd_to(id, egui::ViewportCommand::OuterPosition(pos2(position[0], position[1])));
    }
}
