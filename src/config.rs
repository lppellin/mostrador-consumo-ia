use crate::model::Meter;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Token obtido pelo login proprio do Mostrador (fallback do login do Claude Code).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct TokenSet {
    pub access_token: String,
    #[serde(default)]
    pub refresh_token: String,
    #[serde(default)]
    pub expires_at_ms: i64,
    #[serde(default)]
    pub refresh_expires_at_ms: i64,
    #[serde(default)]
    pub scope: Option<String>,
}

/// Qual medidor aparece no icone da bandeja, ou nenhum.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum TrayDevice {
    #[default]
    Session,
    Weekly,
    /// Sem numero: so o icone laranja liso.
    None,
}

impl TrayDevice {
    pub fn label(self) -> &'static str {
        match self {
            TrayDevice::Session => "Sessão 5h",
            TrayDevice::Weekly => "Semanal 7d",
            TrayDevice::None => "Nenhum",
        }
    }
}

/// Lado da tela onde a faixa da barra de tarefas se encaixa.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum TaskbarSide {
    #[default]
    Right,
    Left,
}

impl TaskbarSide {
    pub fn label(self) -> &'static str {
        match self {
            TaskbarSide::Left => "esquerda",
            TaskbarSide::Right => "direita",
        }
    }
}

/// Quais medidores ficam visiveis em um lugar.
/// Os apelidos leem arquivos de configuracao de versoes antigas.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct MeterVisibility {
    #[serde(alias = "claude_session")]
    pub session: bool,
    #[serde(alias = "claude_weekly")]
    pub weekly: bool,
}

impl Default for MeterVisibility {
    fn default() -> Self {
        Self { session: true, weekly: true }
    }
}

impl MeterVisibility {
    pub fn get(&self, meter: Meter) -> bool {
        match meter {
            Meter::Session => self.session,
            Meter::Weekly => self.weekly,
        }
    }

    pub fn set(&mut self, meter: Meter, value: bool) {
        match meter {
            Meter::Session => self.session = value,
            Meter::Weekly => self.weekly = value,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct AppConfig {
    #[serde(default = "default_refresh")]
    pub refresh_secs: u64,
    /// Gravar o token renovado de volta no `.claude/.credentials.json`.
    #[serde(default = "default_true")]
    pub write_back: bool,
    #[serde(default)]
    pub position: Option<[f32; 2]>,
    #[serde(default)]
    pub own_token: Option<TokenSet>,
    /// Medidor mostrado no icone da bandeja.
    #[serde(default)]
    pub tray_device: TrayDevice,
    /// Medidores visiveis no painel flutuante.
    #[serde(default)]
    pub floating: MeterVisibility,
    /// Medidores visiveis na faixa da barra de tarefas.
    #[serde(default)]
    pub taskbar: MeterVisibility,
    /// Usa o login do Claude Code (.claude/.credentials.json) quando existir. Desligado, so vale o
    /// login feito pelo proprio Mostrador.
    #[serde(default = "default_true")]
    pub use_claude_code_login: bool,
    /// Mostra o painel flutuante. Acompanha o botao de fechar e o menu da bandeja.
    #[serde(default = "default_true")]
    pub show_panel: bool,
    /// Mostra a faixa sobre a barra de tarefas do Windows.
    #[serde(default = "default_false")]
    pub show_taskbar: bool,
    /// Lado da barra de tarefas onde a faixa se encaixa.
    #[serde(default)]
    pub taskbar_side: TaskbarSide,
    /// Faixa compacta: so os aneis, com os detalhes numa dica ao passar o mouse.
    #[serde(default)]
    pub taskbar_compact: bool,
    /// Painel flutuante compacto: so os aneis, com os detalhes ao passar o mouse.
    #[serde(default)]
    pub floating_compact: bool,
    /// Zoom so do painel flutuante (1.0 = normal), ajustado com Ctrl + e Ctrl - nele.
    #[serde(default = "default_scale")]
    pub floating_scale: f32,
}

/// Limites do intervalo de consulta, para nunca martelar a API.
pub const MIN_REFRESH_SECS: u64 = 60;
pub const MAX_REFRESH_SECS: u64 = 3600;

fn default_scale() -> f32 {
    1.0
}

fn default_refresh() -> u64 {
    300
}

fn default_true() -> bool {
    true
}

fn default_false() -> bool {
    false
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            refresh_secs: 300,
            write_back: true,
            position: None,
            own_token: None,
            tray_device: TrayDevice::Session,
            floating: MeterVisibility::default(),
            taskbar: MeterVisibility::default(),
            use_claude_code_login: true,
            show_panel: true,
            show_taskbar: false,
            taskbar_side: TaskbarSide::Right,
            taskbar_compact: false,
            floating_compact: false,
            floating_scale: 1.0,
        }
    }
}

impl AppConfig {
    /// Copia de `self` com os campos editaveis na janela de configuracoes tomados de `edited`.
    pub fn with_settings_from(&self, edited: &AppConfig) -> AppConfig {
        AppConfig {
            refresh_secs: edited.refresh_secs.clamp(MIN_REFRESH_SECS, MAX_REFRESH_SECS),
            write_back: edited.write_back,
            tray_device: edited.tray_device,
            floating: edited.floating,
            taskbar: edited.taskbar,
            use_claude_code_login: edited.use_claude_code_login,
            show_panel: edited.show_panel,
            show_taskbar: edited.show_taskbar,
            taskbar_side: edited.taskbar_side,
            taskbar_compact: edited.taskbar_compact,
            floating_compact: edited.floating_compact,
            ..self.clone()
        }
    }

    pub fn load() -> Self {
        let mut cfg: AppConfig = std::fs::read_to_string(path())
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();
        // Nunca consultar a API em intervalos agressivos.
        cfg.refresh_secs = cfg.refresh_secs.clamp(MIN_REFRESH_SECS, MAX_REFRESH_SECS);
        cfg
    }

    pub fn save(&self) -> bool {
        let p = path();
        let Some(dir) = p.parent() else {
            return false;
        };
        if std::fs::create_dir_all(dir).is_err() {
            return false;
        }
        let Ok(json) = serde_json::to_vec_pretty(self) else {
            return false;
        };
        let tmp = p.with_extension("json.tmp");
        if std::fs::write(&tmp, json).is_err() {
            return false;
        }
        std::fs::rename(&tmp, &p).is_ok()
    }
}

pub fn dir() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Mostrador")
}

pub fn path() -> PathBuf {
    dir().join("config.json")
}

/// Registro simples de diagnostico, sem depender de log crate.
pub fn log_line(message: &str) {
    let stamp = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
    let line = format!("{stamp} {message}\n");
    let path = dir().join("log.txt");
    let _ = std::fs::create_dir_all(dir());
    if let Ok(meta) = std::fs::metadata(&path) {
        if meta.len() > 512 * 1024 {
            let _ = std::fs::remove_file(&path);
        }
    }
    use std::io::Write;
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        let _ = file.write_all(line.as_bytes());
    }
}
