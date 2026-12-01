use eframe::egui;
use eframe::egui::{Color32, FontData, FontDefinitions, FontFamily};
use std::sync::Arc;

/// Tamanho do painel flutuante (sem fundo, so os mostradores).
pub const W: f32 = 330.0;
pub const H: f32 = 120.0;

/// Altura da faixa da barra de tarefas.
pub const BAR_H: f32 = 40.0;

pub const BG: Color32 = Color32::from_rgb(0x1A, 0x14, 0x11);
pub const BORDER: Color32 = Color32::from_rgb(0x2E, 0x24, 0x1F);
pub const TEXT: Color32 = Color32::from_rgb(0xF2, 0xEB, 0xE4);
pub const MUTED: Color32 = Color32::from_rgb(0xA6, 0x9A, 0x92);
pub const DIM: Color32 = Color32::from_rgb(0x7C, 0x6F, 0x68);
pub const ACCENT: Color32 = Color32::from_rgb(0xD9, 0x77, 0x57); // laranja Claude
pub const TRACK: Color32 = Color32::from_rgb(0x3A, 0x2E, 0x28);
pub const HOVER: Color32 = Color32::from_rgb(0x33, 0x28, 0x22);
pub const WARN: Color32 = Color32::from_rgb(0xE8, 0xA3, 0x3D);
pub const DANGER: Color32 = Color32::from_rgb(0xE5, 0x48, 0x4D);

const ARC_STEPS: usize = 72;

/// Cor do preenchimento conforme o consumo: laranja normal, e aviso a partir de 75%.
pub fn severity(pct: f32) -> Color32 {
    if pct >= 90.0 {
        DANGER
    } else if pct >= 75.0 {
        WARN
    } else {
        ACCENT
    }
}

pub fn install(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\segoeui.ttf") {
        fonts
            .font_data
            .insert("segoe-ui".to_owned(), Arc::new(FontData::from_owned(bytes)));
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, "segoe-ui".to_owned());
    }
    ctx.set_fonts(fonts);

    let mut visuals = egui::Visuals::dark();
    visuals.override_text_color = Some(TEXT);
    visuals.panel_fill = Color32::TRANSPARENT;
    visuals.window_fill = Color32::TRANSPARENT;
    visuals.extreme_bg_color = BG;
    visuals.selection.bg_fill = ACCENT.gamma_multiply(0.35);
    visuals.widgets.inactive.bg_fill = TRACK;
    visuals.widgets.inactive.weak_bg_fill = HOVER;
    visuals.widgets.hovered.bg_fill = BORDER;
    visuals.widgets.hovered.weak_bg_fill = BORDER;
    visuals.widgets.active.bg_fill = BORDER;
    visuals.widgets.active.weak_bg_fill = BORDER;

    // O zoom por teclado do egui vale para todas as janelas; o painel flutuante tem o seu proprio.
    ctx.options_mut(|options| options.zoom_with_keyboard = false);
    ctx.set_theme(egui::ThemePreference::Dark);
    ctx.all_styles_mut(|style| {
        style.animation_time = 0.12;
        style.spacing.item_spacing = egui::vec2(8.0, 8.0);
        style
            .text_styles
            .insert(egui::TextStyle::Body, egui::FontId::proportional(12.0));
        style.visuals = visuals.clone();
    });
}

/// Pontos de um arco a partir do topo, no sentido horario. `fraction` vai de 0 a 1.
fn arc_points(center: egui::Pos2, radius: f32, fraction: f32) -> Vec<egui::Pos2> {
    let steps = ((ARC_STEPS as f32 * fraction).ceil() as usize).max(2);
    let span = std::f32::consts::TAU * fraction;
    (0..=steps)
        .map(|i| {
            let angle = -std::f32::consts::FRAC_PI_2 + span * (i as f32 / steps as f32);
            center + egui::vec2(angle.cos(), angle.sin()) * radius
        })
        .collect()
}

/// Desenha o medidor circular: trilho completo e arco preenchido ate `pct` (0 a 100).
pub fn draw_gauge(
    painter: &egui::Painter,
    center: egui::Pos2,
    radius: f32,
    thickness: f32,
    pct: f32,
) {
    painter.circle_stroke(center, radius, egui::Stroke::new(thickness, TRACK));

    let fraction = (pct / 100.0).clamp(0.0, 1.0);
    if fraction <= 0.0 {
        return;
    }
    let color = severity(pct);
    let points = arc_points(center, radius, fraction);
    let (first, last) = (points[0], points[points.len() - 1]);
    painter.add(egui::Shape::line(
        points,
        egui::epaint::PathStroke::new(thickness, color),
    ));
    // Pontas arredondadas.
    painter.circle_filled(first, thickness / 2.0, color);
    painter.circle_filled(last, thickness / 2.0, color);
}

/// Fonte de digitos 3x5, estreita para que o numero fique grande dentro do anel.
const GLYPH_COLS: usize = 3;
const GLYPH_ROWS: usize = 5;
const GLYPH_SPACING_CELLS: f32 = 1.0;

fn digit_glyph(ch: char) -> Option<[&'static str; GLYPH_ROWS]> {
    Some(match ch {
        '0' => ["###", "# #", "# #", "# #", "###"],
        '1' => [" # ", "## ", " # ", " # ", "###"],
        '2' => ["###", "  #", "###", "#  ", "###"],
        '3' => ["###", "  #", "###", "  #", "###"],
        '4' => ["# #", "# #", "###", "  #", "  #"],
        '5' => ["###", "#  ", "###", "  #", "###"],
        '6' => ["###", "#  ", "###", "# #", "###"],
        '7' => ["###", "  #", " # ", " # ", " # "],
        '8' => ["###", "# #", "###", "# #", "###"],
        '9' => ["###", "# #", "###", "  #", "###"],
        _ => return None,
    })
}

/// Cor dos digitos do icone: branco, para ler sobre a barra de tarefas escura.
const DIGIT_COLOR: Color32 = Color32::WHITE;
/// Fundo do anel ainda nao preenchido.
const ICON_TRACK: Color32 = Color32::from_rgb(0x55, 0x45, 0x3C);

/// Icone da bandeja: anel fino que se preenche com o consumo e o numero grande no meio.
/// `fill` vai de 0 a 1. O desenho usa cobertura parcial de pixel, entao fica nitido em qualquer tamanho.
pub fn number_icon_rgba(size: u32, digits: &str, color: Color32, fill: f32) -> Vec<u8> {
    let s = size as f32;
    let center = s / 2.0;
    let outer = s / 2.0 - 0.25;
    let inner = outer - (s * 0.07).max(1.2);
    let fill = fill.clamp(0.0, 1.0);
    let mut out = vec![0u8; (size * size * 4) as usize];

    for y in 0..size {
        for x in 0..size {
            let dx = x as f32 + 0.5 - center;
            let dy = y as f32 + 0.5 - center;
            let distance = (dx * dx + dy * dy).sqrt();
            let coverage = ((outer - distance).min(distance - inner) + 0.5).clamp(0.0, 1.0);
            if coverage <= 0.0 {
                continue;
            }
            // Angulo a partir do topo, no sentido horario.
            let mut angle = dy.atan2(dx) + std::f32::consts::FRAC_PI_2;
            if angle < 0.0 {
                angle += std::f32::consts::TAU;
            }
            let ring_color = if angle <= fill * std::f32::consts::TAU { color } else { ICON_TRACK };
            blend_pixel(&mut out, size, x, y, ring_color, coverage);
        }
    }

    draw_digits(&mut out, size, digits, (outer + inner) / 2.0);
    out
}

/// Escreve o numero no meio do icone, na maior celula cujos cantos chegam ate o meio do anel.
/// Os cantos do bloco de texto podem encostar no anel; isso deixa os digitos bem maiores.
fn draw_digits(out: &mut [u8], size: u32, digits: &str, fit_radius: f32) {
    let center = size as f32 / 2.0;
    let count = digits.chars().count().max(1) as f32;
    let text_cells = count * GLYPH_COLS as f32 + (count - 1.0) * GLYPH_SPACING_CELLS;
    let half_diagonal_cells = ((text_cells / 2.0).powi(2) + (GLYPH_ROWS as f32 / 2.0).powi(2)).sqrt();
    // Os cantos do bloco de texto tem que ficar dentro do icone.
    let cell = (fit_radius - 0.4) / half_diagonal_cells;

    let advance = (GLYPH_COLS as f32 + GLYPH_SPACING_CELLS) * cell;
    let left = center - text_cells * cell / 2.0;
    let top = center - GLYPH_ROWS as f32 * cell / 2.0;
    for (index, ch) in digits.chars().enumerate() {
        let Some(glyph) = digit_glyph(ch) else { continue };
        let glyph_left = left + index as f32 * advance;
        for (row, line) in glyph.iter().enumerate() {
            for (col, mark) in line.chars().enumerate() {
                if mark == '#' {
                    let x = glyph_left + col as f32 * cell;
                    let y = top + row as f32 * cell;
                    fill_rect(out, size, (x, y), (cell, cell), DIGIT_COLOR);
                }
            }
        }
    }
}

/// Pinta um retangulo com cobertura parcial nas bordas.
fn fill_rect(out: &mut [u8], size: u32, origin: (f32, f32), extent: (f32, f32), color: Color32) {
    let (x0, y0) = origin;
    let (x1, y1) = (x0 + extent.0, y0 + extent.1);
    let first_x = x0.floor().max(0.0) as u32;
    let first_y = y0.floor().max(0.0) as u32;
    let last_x = (x1.ceil() as u32).min(size);
    let last_y = (y1.ceil() as u32).min(size);
    for y in first_y..last_y {
        for x in first_x..last_x {
            let overlap_x = (x1.min(x as f32 + 1.0) - x0.max(x as f32)).max(0.0);
            let overlap_y = (y1.min(y as f32 + 1.0) - y0.max(y as f32)).max(0.0);
            blend_pixel(out, size, x, y, color, overlap_x * overlap_y);
        }
    }
}

/// Compoe `color` com opacidade `alpha` sobre o pixel, mantendo o canal alfa do icone.
fn blend_pixel(out: &mut [u8], size: u32, x: u32, y: u32, color: Color32, alpha: f32) {
    let index = ((y * size + x) * 4) as usize;
    let dst_alpha = out[index + 3] as f32 / 255.0;
    let result_alpha = alpha + dst_alpha * (1.0 - alpha);
    if result_alpha <= 0.0 {
        return;
    }
    let source = [color.r(), color.g(), color.b()];
    for channel in 0..3 {
        let dst = out[index + channel] as f32;
        let mixed = (source[channel] as f32 * alpha + dst * dst_alpha * (1.0 - alpha)) / result_alpha;
        out[index + channel] = mixed.round() as u8;
    }
    out[index + 3] = (result_alpha * 255.0).round() as u8;
}

/// Icone da janela e do executavel: circulo simples.
pub fn icon_rgba(size: u32) -> Vec<u8> {
    let s = size as f32;
    let c = s / 2.0;
    let outer = s * 0.40;
    let inner = s * 0.255;
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let dx = x as f32 + 0.5 - c;
            let dy = y as f32 + 0.5 - c;
            let d = (dx * dx + dy * dy).sqrt();
            let coverage = ((outer - d).min(d - inner) + 0.5).clamp(0.0, 1.0);
            let a = (coverage * 255.0) as u8;
            if a == 0 {
                out.extend_from_slice(&[0, 0, 0, 0]);
            } else {
                out.extend_from_slice(&[ACCENT.r(), ACCENT.g(), ACCENT.b(), a]);
            }
        }
    }
    out
}

pub fn icon_data(size: u32) -> egui::IconData {
    egui::IconData {
        rgba: icon_rgba(size),
        width: size,
        height: size,
    }
}

/// Desenha um icone de engrenagem (configuracoes): anel central e oito dentes.
pub fn draw_settings_icon(painter: &egui::Painter, rect: egui::Rect, color: Color32) {
    let center = rect.center();
    let outer = rect.width() / 2.0 - 4.0;
    let ring = outer * 0.62;

    painter.circle_stroke(center, ring, egui::Stroke::new(1.4, color));
    let teeth = 8;
    for i in 0..teeth {
        let angle = std::f32::consts::TAU * (i as f32 / teeth as f32);
        let direction = egui::vec2(angle.cos(), angle.sin());
        painter.line_segment(
            [center + direction * ring, center + direction * outer],
            egui::Stroke::new(2.2, color),
        );
    }
}

/// Desenha um icone de fechar (X).
pub fn draw_close_icon(painter: &egui::Painter, rect: egui::Rect, color: Color32) {
    let c = rect.center();
    let d = 4.5;
    let stroke = egui::Stroke::new(1.4, color);
    painter.line_segment([c + egui::vec2(-d, -d), c + egui::vec2(d, d)], stroke);
    painter.line_segment([c + egui::vec2(-d, d), c + egui::vec2(d, -d)], stroke);
}

/// Desenha um icone de atualizar simples: arco aberto com uma ponta de seta cheia no fim.
pub fn draw_refresh_icon(painter: &egui::Painter, rect: egui::Rect, color: Color32) {
    let center = rect.center();
    let radius = rect.width() / 2.0 - 4.5;

    let start = 60f32.to_radians();
    let end = start + 280f32.to_radians();
    let steps = 24;
    let arc: Vec<egui::Pos2> = (0..=steps)
        .map(|i| {
            let angle = start + (end - start) * (i as f32 / steps as f32);
            center + egui::vec2(angle.cos(), angle.sin()) * radius
        })
        .collect();
    painter.add(egui::Shape::line(arc, egui::epaint::PathStroke::new(1.5, color)));

    // Ponta de seta cheia no fim do arco, apontando na direcao do giro.
    let radial = egui::vec2(end.cos(), end.sin());
    let tangent = egui::vec2(-end.sin(), end.cos());
    let base = center + radial * radius - tangent * 1.0;
    let head = vec![
        base + tangent * 4.5,
        base + radial * 3.2,
        base - radial * 3.2,
    ];
    painter.add(egui::Shape::convex_polygon(head, color, egui::Stroke::NONE));
}
