use crate::config::{AppConfig, MeterVisibility, TrayDevice};
use crate::meter;
use crate::model::Meter;
use crate::model::Usage;
use crate::worker::{self, Cmd, Evt};
use crate::{band, panel, settings, tray, window};
use eframe::egui;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const POSITION_SAVE_INTERVAL: Duration = Duration::from_secs(3);
const REPAINT_VISIBLE: Duration = Duration::from_millis(500);
const REPAINT_BAND: Duration = Duration::from_millis(250);
const REPAINT_HIDDEN: Duration = Duration::from_secs(2);

/// Pedido de zoom do painel flutuante.
#[derive(Clone, Copy)]
pub enum ZoomChange {
    In,
    Out,
    Reset,
}

const ZOOM_STEP: f32 = 0.1;
const ZOOM_MIN: f32 = 0.7;
const ZOOM_MAX: f32 = 2.0;

pub struct App {
    pub cfg: AppConfig,
    pub tx: Sender<Cmd>,
    rx: Receiver<Evt>,
    /// Compartilhado com a bandeja: o painel esta visivel?
    visible: Arc<AtomicBool>,
    tray: Option<tray::Tray>,

    pub snap: Option<Usage>,
    /// Copia do ultimo snapshot para a faixa, que roda em outro viewport.
    snap_shared: Arc<Mutex<Option<Usage>>>,
    pub error: Option<String>,
    pub busy: bool,
    /// A sessao salva foi recusada e o usuario precisa entrar de novo.
    pub needs_login: bool,

    pub login_waiting: bool,
    pub code_input: String,

    /// Ultimo estado de visibilidade enviado a janela.
    applied_visible: bool,
    /// Ultimo tamanho pedido a janela do painel.
    applied_size: Option<egui::Vec2>,
    /// Altura da area transparente acima do painel visivel (detalhes do modo compacto).
    applied_top_offset: f32,
    /// Escala (pontos para pixels) em que o tamanho foi pedido; o zoom a altera.
    applied_scale: f32,
    floating_position: Option<[f32; 2]>,
    last_position_save: Instant,

    show_settings: bool,
    /// Rascunho editado pela janela de configuracoes.
    settings_draft: Arc<Mutex<AppConfig>>,
    close_settings: Arc<AtomicBool>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, cfg: AppConfig) -> Self {
        let (evt_tx, evt_rx) = std::sync::mpsc::channel();
        let cmd_tx = worker::spawn(cfg.clone(), evt_tx);
        let visible = Arc::new(AtomicBool::new(cfg.show_panel));
        let tray = tray::spawn(cc.egui_ctx.clone(), visible.clone(), cmd_tx.clone(), cfg.show_taskbar).ok();
        let _ = cmd_tx.send(Cmd::Refresh);
        window::remove_native_frame(crate::MAIN_WINDOW_TITLE);

        Self {
            floating_position: cfg.position,
            settings_draft: Arc::new(Mutex::new(cfg.clone())),
            cfg,
            tx: cmd_tx,
            rx: evt_rx,
            visible,
            tray,
            snap: None,
            snap_shared: Arc::new(Mutex::new(None)),
            error: None,
            busy: true,
            needs_login: false,
            login_waiting: false,
            code_input: String::new(),
            applied_visible: true,
            applied_size: None,
            applied_top_offset: 0.0,
            applied_scale: 0.0,
            last_position_save: Instant::now(),
            show_settings: false,
            close_settings: Arc::new(AtomicBool::new(false)),
        }
    }

    // --- Acoes pedidas pela interface ---

    pub fn refresh(&self) {
        let _ = self.tx.send(Cmd::Refresh);
    }

    pub fn hide(&self) {
        self.visible.store(false, Ordering::Relaxed);
    }

    fn is_visible(&self) -> bool {
        self.visible.load(Ordering::Relaxed)
    }

    pub fn open_settings(&mut self) {
        if let Ok(mut draft) = self.settings_draft.lock() {
            *draft = self.cfg.clone();
        }
        self.show_settings = true;
    }

    /// Muda o zoom so do painel flutuante e guarda na configuracao.
    pub fn zoom_floating(&mut self, change: ZoomChange) {
        let current = self.cfg.floating_scale;
        let next = match change {
            ZoomChange::In => current + ZOOM_STEP,
            ZoomChange::Out => current - ZOOM_STEP,
            ZoomChange::Reset => 1.0,
        };
        let next = ((next.clamp(ZOOM_MIN, ZOOM_MAX)) * 10.0).round() / 10.0;
        if (next - current).abs() > f32::EPSILON {
            self.cfg.floating_scale = next;
            self.cfg.save();
        }
    }

    pub fn start_login(&self) {
        let _ = self.tx.send(Cmd::StartLogin);
    }

    pub fn submit_code(&self) {
        let code = self.code_input.trim();
        if !code.is_empty() {
            let _ = self.tx.send(Cmd::SubmitCode(code.to_owned()));
        }
    }

    pub fn cancel_login(&mut self) {
        let _ = self.tx.send(Cmd::CancelLogin);
        self.login_waiting = false;
        self.code_input.clear();
    }

    // --- Eventos do worker ---

    fn on_event(&mut self, event: Evt) {
        match event {
            Evt::Busy(busy) => self.busy = busy,
            Evt::Snapshot(snap) => self.on_snapshot(snap),
            Evt::Tokens(tokens) => {
                self.cfg.own_token = Some(tokens.to_set());
                self.cfg.save();
            }
            Evt::LoginPrompt => {
                self.login_waiting = true;
                self.error = None;
                self.code_input.clear();
            }
            Evt::LoginOk => {
                self.login_waiting = false;
                self.needs_login = false;
                self.code_input.clear();
            }
            Evt::LoginFailed(message) => self.error = Some(message),
            Evt::NeedsLogin(message) => {
                self.login_waiting = false;
                self.needs_login = true;
                self.error = Some(message);
            }
            Evt::Error(message) => {
                self.needs_login = false;
                self.error = Some(message);
            }
        }
    }

    fn on_snapshot(&mut self, snap: Usage) {
        if let Ok(mut shared) = self.snap_shared.lock() {
            *shared = Some(snap.clone());
        }
        self.snap = Some(snap);
        self.error = None;
        self.needs_login = false;
        self.login_waiting = false;
        self.refresh_tray_icon();
    }

    /// O icone da bandeja mostra o medidor escolhido (ou nenhum numero). A dica do mouse mostra
    /// o medidor escolhido, ou os dois quando nenhum foi escolhido.
    fn refresh_tray_icon(&self) {
        let (Some(tray), Some(snap)) = (&self.tray, &self.snap) else { return };
        let readings = meter::readings(snap, &MeterVisibility::default());
        let shown: Vec<&meter::Reading> = readings
            .iter()
            .filter(|reading| match self.cfg.tray_device {
                TrayDevice::Session => reading.meter == Meter::Session,
                TrayDevice::Weekly => reading.meter == Meter::Weekly,
                TrayDevice::None => true,
            })
            .collect();
        let pct = match self.cfg.tray_device {
            TrayDevice::None => None,
            _ => shown.first().map(|reading| reading.pct),
        };
        let tooltip = shown
            .iter()
            .map(|reading| reading.summary())
            .collect::<Vec<_>>()
            .join("\n");
        tray.update_icon(pct, &tooltip);
    }

    // --- Configuracoes ---

    /// Aplica o que foi editado na janela de configuracoes e avisa quem depende disso.
    fn apply_settings_draft(&mut self) {
        let Some(draft) = self.settings_draft.lock().ok().map(|draft| draft.clone()) else {
            return;
        };
        let merged = self.cfg.with_settings_from(&draft);
        if merged == self.cfg {
            return;
        }
        if merged.show_panel != self.cfg.show_panel {
            self.visible.store(merged.show_panel, Ordering::Relaxed);
        }
        let login_source_changed = merged.use_claude_code_login != self.cfg.use_claude_code_login;
        self.cfg = merged;
        self.cfg.save();
        let _ = self.tx.send(Cmd::Configure(self.cfg.clone()));
        if login_source_changed {
            let _ = self.tx.send(Cmd::Refresh);
        }
        self.refresh_tray_icon();
    }

    /// Guarda na configuracao se o painel esta visivel, quando o botao de fechar ou o menu da
    /// bandeja o alteram. Atualiza o rascunho das configuracoes para ele nao desfazer isso.
    fn sync_panel_setting(&mut self) {
        let visible = self.is_visible();
        if self.cfg.show_panel == visible {
            return;
        }
        self.cfg.show_panel = visible;
        self.cfg.save();
        if let Ok(mut draft) = self.settings_draft.lock() {
            draft.show_panel = visible;
        }
    }

    /// Liga ou desliga a faixa da barra de tarefas, vindo do menu da bandeja.
    fn toggle_taskbar_band(&mut self) {
        self.cfg.show_taskbar = !self.cfg.show_taskbar;
        self.cfg.save();
        if let Ok(mut draft) = self.settings_draft.lock() {
            draft.show_taskbar = self.cfg.show_taskbar;
        }
    }

    fn close_settings_if_requested(&mut self) {
        if self.close_settings.swap(false, Ordering::Relaxed) {
            self.apply_settings_draft();
            self.show_settings = false;
        }
    }

    // --- Janela ---

    fn save_position(&mut self, ctx: &egui::Context) {
        if self.last_position_save.elapsed() < POSITION_SAVE_INTERVAL {
            return;
        }
        self.last_position_save = Instant::now();
        let info = ctx.input(|i| i.viewport().clone());
        let (Some(rect), Some(monitor)) = (info.outer_rect, info.monitor_size) else {
            return;
        };
        let mut position = window::clamp_position(rect.min, rect.size(), monitor, info.native_pixels_per_point);
        // A posicao salva e a do painel visivel, que fica abaixo da area dos detalhes.
        position[1] += self.applied_top_offset;
        let moved = self
            .floating_position
            .is_none_or(|old| (old[0] - position[0]).abs() > 1.0 || (old[1] - position[1]).abs() > 1.0);
        if moved {
            self.floating_position = Some(position);
            self.cfg.position = Some(position);
            self.cfg.save();
        }
    }

    /// Ajusta a janela ao conteudo do painel, so quando o tamanho muda.
    pub fn fit_window(&mut self, ctx: &egui::Context, size: egui::Vec2, top_offset: f32) {
        // Com zoom (Ctrl + roda do mouse) o ponto vira mais ou menos pixels: o mesmo tamanho em
        // pontos exige uma janela maior ou menor, entao a escala tambem conta para refazer.
        let scale = ctx.pixels_per_point();
        if self.applied_size != Some(size) || (self.applied_scale - scale).abs() > 0.001 {
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
            self.applied_size = Some(size);
            self.applied_scale = scale;
        }
        // Quando a area dos detalhes aparece ou some, a janela sobe ou desce junto, e o painel
        // visivel fica onde o usuario o deixou.
        if (self.applied_top_offset - top_offset).abs() > 0.5 {
            if let Some(outer) = ctx.input(|i| i.viewport().outer_rect) {
                let shifted = outer.min + egui::vec2(0.0, self.applied_top_offset - top_offset);
                ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(shifted));
            }
            self.applied_top_offset = top_offset;
        }
    }

    /// A bandeja e o botao de fechar alteram `visible`; a janela segue esse valor.
    fn sync_visibility(&mut self, ctx: &egui::Context) {
        let wanted = self.is_visible();
        if wanted == self.applied_visible {
            return;
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(wanted));
        if wanted {
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
        self.applied_visible = wanted;
    }
}

impl eframe::App for App {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0]
    }

    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        while let Ok(event) = self.rx.try_recv() {
            self.on_event(event);
        }

        if ctx.input(|i| i.viewport().close_requested()) && !tray::quit_requested() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.hide();
        }

        if tray::take_taskbar_toggle() {
            self.toggle_taskbar_band();
        }
        if tray::take_open_settings() {
            self.open_settings();
        }
        if self.show_settings {
            self.apply_settings_draft();
        }
        self.close_settings_if_requested();
        self.sync_panel_setting();
        self.sync_visibility(ctx);
        if let Some(tray) = &self.tray {
            tray.sync_checks(self.is_visible(), self.cfg.show_taskbar);
        }

        // Reaplica o recorte de borda quando a janela muda de tamanho.
        window::remove_native_frame(crate::MAIN_WINDOW_TITLE);
        // A faixa precisa de quadros frequentes para voltar ao topo quando a barra a cobrir.
        let band_on = self.cfg.show_taskbar;
        if self.is_visible() {
            self.save_position(ctx);
            ctx.request_repaint_after(if band_on { REPAINT_BAND } else { REPAINT_VISIBLE });
        } else {
            ctx.request_repaint_after(if band_on { REPAINT_BAND } else { REPAINT_HIDDEN });
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();

        if self.is_visible() {
            panel::draw(self, &ctx, ui);
        }
        if self.cfg.show_taskbar {
            band::show(&ctx, self.snap_shared.clone(), self.cfg.clone(), self.tx.clone());
        }
        if self.show_settings {
            settings::show(&ctx, self.settings_draft.clone(), self.close_settings.clone());
        }
    }
}
