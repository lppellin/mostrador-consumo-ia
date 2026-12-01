//! Janela de configuracoes (viewport filho). Edita um rascunho; o app aplica as mudancas.
//! A janela abre grande o bastante para o conteudo todo expandido, com folga, e so cresce se
//! uma opcao nova pedir mais espaco. O usuario pode redimensiona-la; a rolagem e so reserva.

use crate::config::{AppConfig, MeterVisibility, TaskbarSide, TrayDevice};
use crate::model::Meter;
use crate::theme;
use eframe::egui::{self, RichText, vec2};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

const WINDOW_WIDTH: f32 = 440.0;
const MIN_SIZE: [f32; 2] = [380.0, 320.0];
/// Altura inicial: cabe todas as secoes abertas, inclusive as opcoes da barra de tarefas.
const INITIAL_HEIGHT: f32 = 640.0;
/// Espaco vazio mantido abaixo do conteudo.
const BOTTOM_SPARE: f32 = 32.0;
const CONTENT_MARGIN: i8 = 16;
/// Folga para a barra de titulo e a barra de tarefas do Windows ao limitar a altura.
const SCREEN_RESERVE: f32 = 120.0;
/// Altura aproximada da barra de titulo do Windows.
const TITLE_BAR_HEIGHT: f32 = 32.0;
const COMPACT_LABEL: &str = "Modo compacto (detalhes ao passar o mouse)";

pub fn show(
    ctx: &egui::Context,
    draft: Arc<Mutex<AppConfig>>,
    close_requested: Arc<AtomicBool>,
) {
    let height = initial_height(ctx);
    let builder = egui::ViewportBuilder::default()
        .with_inner_size([WINDOW_WIDTH, height])
        .with_position(centered_position(ctx, vec2(WINDOW_WIDTH, height)))
        .with_min_inner_size(MIN_SIZE)
        .with_resizable(true)
        .with_title("Configurações - Mostrador");

    ctx.show_viewport_deferred(
        egui::ViewportId::from_hash_of("settings"),
        builder,
        move |ui, _class| {
            if ui.ctx().input(|i| i.viewport().close_requested()) {
                close_requested.store(true, Ordering::Relaxed);
            }
            let Ok(mut cfg) = draft.lock() else { return };
            draw(&mut cfg, ui, &close_requested);
        },
    );
}

fn draw(cfg: &mut AppConfig, ui: &mut egui::Ui, close_requested: &AtomicBool) {
    ui.painter().rect_filled(ui.max_rect(), 0.0, theme::BG);
    let margin = f32::from(CONTENT_MARGIN);

    let mut content_height = 0.0;
    egui::Frame::new()
        .inner_margin(egui::Margin::same(CONTENT_MARGIN))
        .show(ui, |ui| {
            let scroll = egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| content(cfg, ui, close_requested));
            content_height = scroll.content_size.y;
        });
    grow_to_fit(ui.ctx(), content_height + 2.0 * margin + BOTTOM_SPARE);
}

/// Altura de abertura: a padrao, ou menos se a tela for baixa.
fn initial_height(ctx: &egui::Context) -> f32 {
    INITIAL_HEIGHT.min(max_window_height(ctx))
}

/// Posicao que deixa a janela no centro da tela, contando a barra de titulo.
fn centered_position(ctx: &egui::Context, size: egui::Vec2) -> egui::Pos2 {
    let monitor = ctx.input(|i| i.viewport().monitor_size).unwrap_or(vec2(1920.0, 1080.0));
    egui::pos2(
        ((monitor.x - size.x) / 2.0).max(0.0),
        ((monitor.y - size.y - TITLE_BAR_HEIGHT) / 2.0).max(0.0),
    )
}

/// Maior altura que a janela pode ter sem passar da tela.
fn max_window_height(ctx: &egui::Context) -> f32 {
    ctx.input(|i| i.viewport().monitor_size)
        .map_or(f32::MAX, |monitor| monitor.y - SCREEN_RESERVE)
}

fn content(cfg: &mut AppConfig, ui: &mut egui::Ui, close_requested: &AtomicBool) {
    ui.heading("Configurações");
    refresh_section(cfg, ui);
    tray_section(cfg, ui);
    floating_section(cfg, ui);
    taskbar_section(cfg, ui);

    ui.add_space(8.0);
    if ui.button("Fechar").clicked() {
        close_requested.store(true, Ordering::Relaxed);
    }
}

/// Aumenta a janela se o conteudo precisar de mais altura que ela tem. Nunca diminui, para nao
/// brigar com um tamanho escolhido pelo usuario.
fn grow_to_fit(ctx: &egui::Context, required_height: f32) {
    let Some(inner) = ctx.input(|i| i.viewport().inner_rect) else {
        return;
    };
    let wanted = required_height.min(max_window_height(ctx));
    if wanted > inner.height() + 0.5 {
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(vec2(inner.width(), wanted)));
        ctx.request_repaint();
    }
}

fn section_title(ui: &mut egui::Ui, title: &str) {
    ui.add_space(6.0);
    ui.separator();
    ui.label(RichText::new(title).strong());
}

fn refresh_section(cfg: &mut AppConfig, ui: &mut egui::Ui) {
    section_title(ui, "Atualização");
    ui.horizontal(|ui| {
        ui.label("Consultar a cada");
        ui.add(
            egui::DragValue::new(&mut cfg.refresh_secs)
                .range(60..=3600)
                .suffix(" s"),
        );
    });
    ui.checkbox(
        &mut cfg.use_claude_code_login,
        "Usar o login do Claude Code quando existir",
    );
    ui.checkbox(
        &mut cfg.write_back,
        "Gravar o token renovado no arquivo do Claude Code",
    );
}

fn tray_section(cfg: &mut AppConfig, ui: &mut egui::Ui) {
    section_title(ui, "Ícone da bandeja");
    ui.horizontal(|ui| {
        ui.label("Medidor:");
        for device in [TrayDevice::Session, TrayDevice::Weekly, TrayDevice::None] {
            ui.radio_value(&mut cfg.tray_device, device, device.label());
        }
    });
}

/// Tudo do painel flutuante numa secao: medidores visiveis e modo compacto.
fn floating_section(cfg: &mut AppConfig, ui: &mut egui::Ui) {
    section_title(ui, "Painel flutuante");
    ui.checkbox(&mut cfg.show_panel, "Mostrar o painel flutuante");
    meters_row(ui, &mut cfg.floating);
    ui.checkbox(&mut cfg.floating_compact, COMPACT_LABEL);
}

/// Tudo da barra de tarefas numa secao: ligar, lado, modo compacto e medidores visiveis.
fn taskbar_section(cfg: &mut AppConfig, ui: &mut egui::Ui) {
    section_title(ui, "Barra de tarefas");
    ui.checkbox(&mut cfg.show_taskbar, "Mostrar os medidores dentro da barra de tarefas");
    if !cfg.show_taskbar {
        return;
    }
    ui.horizontal(|ui| {
        ui.label("Lado:");
        for side in [TaskbarSide::Left, TaskbarSide::Right] {
            ui.radio_value(&mut cfg.taskbar_side, side, side.label());
        }
    });
    ui.checkbox(&mut cfg.taskbar_compact, COMPACT_LABEL);
    meters_row(ui, &mut cfg.taskbar);
}

/// Linha com as caixas de marcar dos medidores: sessao 5h e semanal.
fn meters_row(ui: &mut egui::Ui, visibility: &mut MeterVisibility) {
    ui.horizontal(|ui| {
        ui.label("Medidores:");
        for meter in [Meter::Session, Meter::Weekly] {
            let mut visible = visibility.get(meter);
            let label = format!("{} · {}", meter.title(), meter.short());
            if ui.checkbox(&mut visible, label).changed() {
                visibility.set(meter, visible);
            }
        }
    });
}
