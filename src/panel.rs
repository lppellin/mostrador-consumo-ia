//! Painel flutuante. So os medidores e um botao de atualizar ao lado, sobre um fundo.
//! Avisos e o login aparecem no mesmo lugar, no lugar dos medidores.
//! No modo compacto so os aneis aparecem; nome e renovacao saem ao passar o mouse.

use crate::app::{App, ZoomChange};
use crate::meter::{self, Reading, compact_cell_width, px, stacked_height, stacked_width, tip_area_height, tip_width};
use crate::theme;
use crate::widgets::{icon_button, link, paint_card, paint_text, paint_wrapped};
use crate::window;
use eframe::egui::{self, Align2, Rect, Vec2, pos2, vec2};

// Medidas em funcoes: acompanham a escala do painel (zoom).
fn pad() -> f32 {
    px(8.0)
}
fn icon_size() -> f32 {
    px(16.0)
}
fn icon_gap() -> f32 {
    px(2.0)
}
fn side_width() -> f32 {
    icon_size() + px(4.0)
}

/// Altura do painel compacto: cabem os tres botoes empilhados.
fn compact_height() -> f32 {
    3.0 * icon_size() + 2.0 * icon_gap() + px(2.0)
}
/// Area acima do painel compacto onde aparece a dica; fica recortada sem o mouse em cima.
fn detail_height() -> f32 {
    tip_area_height()
}

const NOTICE_WIDTH: f32 = 300.0;
const NOTICE_HEIGHT: f32 = 64.0;
const NOTICE_WITH_LINK_HEIGHT: f32 = 80.0;
const LOGIN_HEIGHT: f32 = 96.0;
const LINK_MARGIN: f32 = 12.0;

/// O que o painel mostra agora.
enum View {
    Meters { readings: Vec<Reading>, compact: bool },
    Notice { message: String, offer_login: bool },
    Login,
}

impl View {
    fn of(app: &App) -> Self {
        if app.login_waiting {
            return View::Login;
        }
        if app.needs_login {
            let message = app.error.clone().unwrap_or_else(|| "Sessão expirada.".to_owned());
            return View::Notice { message, offer_login: true };
        }
        let Some(snap) = &app.snap else {
            let message = match (&app.error, app.busy) {
                (Some(error), false) => error.clone(),
                (_, true) => "Lendo a cota do Claude Code…".to_owned(),
                _ => "Procurando sua sessão…".to_owned(),
            };
            return View::Notice { message, offer_login: false };
        };
        let readings = meter::readings(snap, &app.cfg.floating);
        if readings.is_empty() {
            let message = "Nenhum medidor visível. Escolha quais mostrar nas configurações.";
            return View::Notice { message: message.to_owned(), offer_login: false };
        }
        View::Meters { readings, compact: app.cfg.floating_compact }
    }

    /// Quanto da janela fica acima do painel visivel: a area dos detalhes do modo compacto.
    fn top_offset(&self) -> f32 {
        match self {
            View::Meters { compact: true, .. } => detail_height(),
            _ => 0.0,
        }
    }

    fn size(&self) -> Vec2 {
        match self {
            View::Meters { readings, compact: true } => vec2(
                compact_width(readings.len()).max(tip_width()),
                compact_height() + detail_height(),
            ),
            View::Meters { readings, compact: false } => vec2(
                readings.len() as f32 * stacked_width() + side_width() + 2.0 * pad(),
                stacked_height() + 2.0 * pad(),
            ),
            View::Notice { offer_login: true, .. } => vec2(NOTICE_WIDTH, NOTICE_WITH_LINK_HEIGHT),
            View::Notice { .. } => vec2(NOTICE_WIDTH, NOTICE_HEIGHT),
            View::Login => vec2(NOTICE_WIDTH, LOGIN_HEIGHT),
        }
    }
}

pub fn draw(app: &mut App, ctx: &egui::Context, ui: &mut egui::Ui) {
    let view = View::of(app);
    // A escala (zoom) vale so para os medidores; avisos e login ficam no tamanho normal.
    let is_meters = matches!(view, View::Meters { .. });
    if is_meters {
        if let Some(change) = zoom_request(ctx) {
            app.zoom_floating(change);
        }
    }
    let _scale = meter::ScaleGuard::new(if is_meters { app.cfg.floating_scale } else { 1.0 });
    let size = view.size();
    app.fit_window(ctx, size, view.top_offset());
    let rect = Rect::from_min_size(ui.max_rect().min, size);

    // No compacto uma dica aparece acima do painel, fora dele, enquanto o mouse esta num anel.
    let hovered = match &view {
        View::Meters { readings, compact: true } => {
            hovered_cell(ui, compact_cells(rect, readings.len()), readings.len())
        }
        _ => None,
    };
    let compact = matches!(view, View::Meters { compact: true, .. });
    let visible = match &view {
        View::Meters { readings, compact: true } => Rect::from_min_size(
            rect.min + vec2(0.0, detail_height()),
            vec2(compact_width(readings.len()), compact_height()),
        ),
        _ => rect,
    };
    paint_card(ui.painter(), visible);

    // Registrado primeiro: os botoes, registrados depois, tem prioridade sobre o arraste.
    let drag = ui.interact(visible, ui.make_persistent_id("drag-region"), egui::Sense::drag());
    if drag.drag_started() {
        ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }

    match view {
        View::Meters { readings, compact: true } => draw_compact_meters(app, ui, rect, &readings, hovered),
        View::Meters { readings, compact: false } => draw_meters(app, ui, rect, &readings),
        View::Notice { message, offer_login } => draw_notice(app, ui, rect, &message, offer_login),
        View::Login => draw_login(app, ui, rect),
    }

    // Recorta a linha cinza do topo e, no compacto sem mouse, a area da dica e o que passa do painel.
    let ppp = ctx.pixels_per_point();
    let (hidden_top, visible_width) = if compact && hovered.is_none() {
        ((detail_height() * ppp).round() as i32, Some((visible.width() * ppp).round() as i32))
    } else {
        (1, None)
    };
    window::clip_window(crate::MAIN_WINDOW_TITLE, hidden_top, 0, visible_width);
}

/// Atalhos de zoom do painel flutuante: Ctrl +, Ctrl - e Ctrl 0.
fn zoom_request(ctx: &egui::Context) -> Option<ZoomChange> {
    ctx.input_mut(|input| {
        let command = egui::Modifiers::COMMAND;
        if input.consume_key(command, egui::Key::Plus) || input.consume_key(command, egui::Key::Equals) {
            Some(ZoomChange::In)
        } else if input.consume_key(command, egui::Key::Minus) {
            Some(ZoomChange::Out)
        } else if input.consume_key(command, egui::Key::Num0) {
            Some(ZoomChange::Reset)
        } else {
            None
        }
    })
}

fn pointer_inside(ui: &egui::Ui, rect: Rect) -> bool {
    ui.input(|i| i.pointer.hover_pos()).is_some_and(|pos| rect.contains(pos))
}

/// Indice do anel sob o mouse, se houver.
fn hovered_cell(ui: &egui::Ui, cells: Rect, count: usize) -> Option<usize> {
    let pos = ui.input(|i| i.pointer.hover_pos())?;
    meter::columns(cells, count).position(|cell| cell.contains(pos))
}

/// Largura do painel compacto; a janela pode ser mais larga por causa da dica.
fn compact_width(count: usize) -> f32 {
    count as f32 * compact_cell_width() + side_width() + 2.0 * pad()
}

fn compact_cells(rect: Rect, count: usize) -> Rect {
    Rect::from_min_size(
        rect.min + vec2(pad(), detail_height()),
        vec2(count as f32 * compact_cell_width(), compact_height()),
    )
}

/// Coluna de botoes: atualizar sempre visivel; configuracoes e fechar so com o mouse em cima.
fn draw_side_buttons(app: &mut App, ui: &egui::Ui, hover_area: Rect, x: f32, first_y: f32) {
    let button = |index: usize| {
        let y = first_y + index as f32 * (icon_size() + icon_gap());
        Rect::from_center_size(pos2(x, y), vec2(icon_size(), icon_size()))
    };

    let refresh_color = if app.busy {
        theme::DIM
    } else if app.error.is_some() {
        theme::WARN
    } else {
        theme::MUTED
    };
    if icon_button(ui, button(0), "float-refresh", theme::draw_refresh_icon, refresh_color) {
        app.refresh();
    }
    if pointer_inside(ui, hover_area) {
        if icon_button(ui, button(1), "float-settings", theme::draw_settings_icon, theme::MUTED) {
            app.open_settings();
        }
        if icon_button(ui, button(2), "float-close", theme::draw_close_icon, theme::MUTED) {
            app.hide();
        }
    }
}

fn draw_meters(app: &mut App, ui: &egui::Ui, rect: Rect, readings: &[Reading]) {
    let cells = Rect::from_min_size(
        rect.min + vec2(pad(), pad()),
        vec2(readings.len() as f32 * stacked_width(), stacked_height()),
    );
    for (cell, reading) in meter::columns(cells, readings.len()).zip(readings) {
        meter::draw_stacked_cell(ui.painter(), cell, reading);
    }
    let x = cells.right() + side_width() / 2.0;
    draw_side_buttons(app, ui, rect, x, meter::stacked_ring_y(cells.top()));
}

/// So os aneis; ao passar o mouse num deles, uma dica com o nome e a renovacao abre acima do painel.
fn draw_compact_meters(app: &mut App, ui: &egui::Ui, rect: Rect, readings: &[Reading], hovered: Option<usize>) {
    let cells = compact_cells(rect, readings.len());
    for (cell, reading) in meter::columns(cells, readings.len()).zip(readings) {
        meter::draw_compact_cell(ui.painter(), cell, reading);
    }

    if let Some(index) = hovered {
        let anchor_x = meter::columns(cells, readings.len()).nth(index).map_or(cells.center().x, |cell| cell.center().x);
        meter::draw_tooltip(ui.painter(), rect, anchor_x, &readings[index]);
    }

    let visible = Rect::from_min_size(
        rect.min + vec2(0.0, detail_height()),
        vec2(compact_width(readings.len()), compact_height()),
    );
    let x = cells.right() + side_width() / 2.0;
    draw_side_buttons(app, ui, visible, x, cells.center().y - icon_size() - icon_gap());
}

/// Icones de configuracoes e fechar no canto superior direito, sem fundo.
fn draw_corner_icons(app: &mut App, ui: &egui::Ui, rect: Rect) {
    let icon = |index: usize| {
        let offset = pad() + icon_size() / 2.0 + index as f32 * (icon_size() + icon_gap());
        Rect::from_center_size(
            pos2(rect.right() - offset, rect.top() + pad() + icon_size() / 2.0),
            vec2(icon_size(), icon_size()),
        )
    };
    if icon_button(ui, icon(0), "card-close", theme::draw_close_icon, theme::MUTED) {
        app.hide();
    }
    if icon_button(ui, icon(1), "card-settings", theme::draw_settings_icon, theme::MUTED) {
        app.open_settings();
    }
}

fn draw_notice(app: &mut App, ui: &egui::Ui, rect: Rect, message: &str, offer_login: bool) {
    draw_corner_icons(app, ui, rect);

    let bottom_reserved = if offer_login { 24.0 } else { pad() };
    let text_area = Rect::from_min_max(
        rect.min + vec2(pad() + 4.0, pad()),
        pos2(rect.right() - 2.0 * icon_size() - 3.0 * pad(), rect.bottom() - bottom_reserved),
    );
    paint_wrapped(ui.painter(), text_area, message, 11.0, theme::TEXT);

    if offer_login {
        let anchor = pos2(rect.left() + pad() + 4.0, rect.bottom() - LINK_MARGIN);
        if link(ui, anchor, Align2::LEFT_CENTER, "entrar com o navegador") {
            app.start_login();
        }
    }
}

fn draw_login(app: &mut App, ui: &mut egui::Ui, rect: Rect) {
    const INPUT_HEIGHT: f32 = 24.0;
    const BUTTON_WIDTH: f32 = 84.0;
    const GAP: f32 = 8.0;
    const SIDE_MARGIN: f32 = 12.0;

    draw_corner_icons(app, ui, rect);
    paint_text(
        ui.painter(),
        pos2(rect.left() + SIDE_MARGIN, rect.top() + 18.0),
        Align2::LEFT_CENTER,
        "Cole o código mostrado no navegador",
        10.5,
        theme::MUTED,
    );

    let row_top = rect.top() + 34.0;
    let inner_width = rect.width() - 2.0 * SIDE_MARGIN;
    let input_rect = Rect::from_min_size(
        pos2(rect.left() + SIDE_MARGIN, row_top),
        vec2(inner_width - BUTTON_WIDTH - GAP, INPUT_HEIGHT),
    );
    let button_rect = Rect::from_min_size(
        pos2(input_rect.right() + GAP, row_top),
        vec2(BUTTON_WIDTH, INPUT_HEIGHT),
    );

    let input = ui.put(
        input_rect,
        egui::TextEdit::singleline(&mut app.code_input)
            .hint_text("código")
            .desired_width(f32::INFINITY),
    );
    let enter_pressed = input.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    let button_clicked = ui.put(button_rect, egui::Button::new("conectar")).clicked();
    if enter_pressed || button_clicked {
        app.submit_code();
    }

    let anchor = pos2(rect.left() + SIDE_MARGIN, rect.bottom() - LINK_MARGIN);
    if link(ui, anchor, Align2::LEFT_CENTER, "cancelar") {
        app.cancel_login();
    }
}
