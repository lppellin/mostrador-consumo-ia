use crate::{theme, window};
use crate::worker::Cmd;
use eframe::egui;
use eframe::egui::ViewportCommand;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

pub static QUIT: AtomicBool = AtomicBool::new(false);
/// O usuario pediu, pelo menu, para mostrar ou ocultar a faixa na barra de tarefas.
static TASKBAR_TOGGLE: AtomicBool = AtomicBool::new(false);
/// O usuario pediu, pelo menu, para abrir as configuracoes.
static OPEN_SETTINGS: AtomicBool = AtomicBool::new(false);

pub fn quit_requested() -> bool {
    QUIT.load(Ordering::SeqCst)
}

/// `true` uma vez por pedido de alternar a faixa da barra de tarefas.
pub fn take_taskbar_toggle() -> bool {
    TASKBAR_TOGGLE.swap(false, Ordering::SeqCst)
}

/// `true` uma vez por pedido de abrir as configuracoes.
pub fn take_open_settings() -> bool {
    OPEN_SETTINGS.swap(false, Ordering::SeqCst)
}

/// Icone da bandeja e itens do menu que mostram um check quando o widget esta visivel.
pub struct Tray {
    icon: TrayIcon,
    panel_item: CheckMenuItem,
    taskbar_item: CheckMenuItem,
}

impl Tray {
    /// Atualiza o icone: com a porcentagem, ou liso se `pct` for `None`, e a dica do mouse.
    pub fn update_icon(&self, pct: Option<f32>, tooltip: &str) {
        update_icon(&self.icon, pct, tooltip);
    }

    /// Deixa os checks do menu iguais ao estado real dos widgets.
    pub fn sync_checks(&self, panel_visible: bool, taskbar_visible: bool) {
        if self.panel_item.is_checked() != panel_visible {
            self.panel_item.set_checked(panel_visible);
        }
        if self.taskbar_item.is_checked() != taskbar_visible {
            self.taskbar_item.set_checked(taskbar_visible);
        }
    }
}

pub fn spawn(
    ctx: egui::Context,
    visible: Arc<AtomicBool>,
    cmd_tx: Sender<Cmd>,
    taskbar_visible: bool,
) -> Result<Tray, String> {
    let toggle = CheckMenuItem::with_id("toggle", "Mostrar / ocultar painel", true, true, None);
    let taskbar = CheckMenuItem::with_id(
        "taskbar",
        "Mostrar / ocultar na barra de tarefas",
        true,
        taskbar_visible,
        None,
    );
    let settings = MenuItem::with_id("settings", "Configurações", true, None);
    let refresh = MenuItem::with_id("refresh", "Atualizar agora", true, None);
    let quit = MenuItem::with_id("quit", "Sair", true, None);
    let separator = PredefinedMenuItem::separator();
    let menu = Menu::with_items(&[&toggle, &taskbar, &refresh, &settings, &separator, &quit])
        .map_err(|e| format!("menu da bandeja: {e}"))?;

    let size = window::tray_icon_size();
    let icon = Icon::from_rgba(theme::icon_rgba(size), size, size)
        .map_err(|e| format!("ícone da bandeja: {e}"))?;

    let tray = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip("Mostrador de consumo")
        .with_icon(icon)
        .with_menu_on_left_click(false)
        .with_menu_on_right_click(true)
        .build()
        .map_err(|e| format!("bandeja indisponível: {e}"))?;

    let cmd_tx = Arc::new(Mutex::new(cmd_tx));
    let menu_ctx = ctx.clone();
    let menu_visible = visible.clone();
    MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
        match event.id.as_ref() {
            "toggle" => toggle_visible(&menu_ctx, &menu_visible),
            "taskbar" => {
                TASKBAR_TOGGLE.store(true, Ordering::SeqCst);
                menu_ctx.request_repaint();
            }
            "settings" => {
                OPEN_SETTINGS.store(true, Ordering::SeqCst);
                menu_ctx.request_repaint();
            }
            "refresh" => {
                if let Ok(tx) = cmd_tx.lock() {
                    let _ = tx.send(Cmd::Refresh);
                }
                menu_ctx.request_repaint();
            }
            "quit" => {
                QUIT.store(true, Ordering::SeqCst);
                menu_ctx.send_viewport_cmd(ViewportCommand::Close);
            }
            _ => {}
        }
    })));

    TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
        if let TrayIconEvent::Click {
            button,
            button_state,
            ..
        } = event
        {
            if button == MouseButton::Left && button_state == MouseButtonState::Up {
                toggle_visible(&ctx, &visible);
            }
        }
    }));

    Ok(Tray { icon: tray, panel_item: toggle, taskbar_item: taskbar })
}

/// Atualiza o icone da bandeja: anel com a porcentagem, ou o icone laranja liso sem porcentagem.
fn update_icon(tray: &TrayIcon, pct: Option<f32>, tooltip: &str) {
    let size = window::tray_icon_size();
    let rgba = match pct {
        Some(pct) => {
            let digits = format!("{pct:.0}");
            let fill = pct.clamp(0.0, 100.0) / 100.0;
            theme::number_icon_rgba(size, &digits, theme::ACCENT, fill)
        }
        None => theme::icon_rgba(size),
    };
    if let Ok(icon) = Icon::from_rgba(rgba, size, size) {
        let _ = tray.set_icon(Some(icon));
        let _ = tray.set_tooltip(Some(tooltip));
    }
}

fn toggle_visible(ctx: &egui::Context, visible: &AtomicBool) {
    let show = !visible.load(Ordering::Relaxed);
    visible.store(show, Ordering::Relaxed);
    if show {
        ctx.send_viewport_cmd(ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(ViewportCommand::Focus);
    } else {
        ctx.send_viewport_cmd(ViewportCommand::Visible(false));
    }
    ctx.request_repaint();
}
