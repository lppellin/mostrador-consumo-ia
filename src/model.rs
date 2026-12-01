use chrono::{DateTime, Utc};

#[derive(Clone, Debug, Default)]
pub struct QuotaWindow {
    pub used_pct: f32,
    pub resets_at: Option<DateTime<Utc>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Meter {
    Session,
    Weekly,
}

impl Meter {
    pub fn short(self) -> &'static str {
        match self {
            Meter::Session => "5h",
            Meter::Weekly => "7d",
        }
    }
    pub fn title(self) -> &'static str {
        match self {
            Meter::Session => "Sessão",
            Meter::Weekly => "Semanal",
        }
    }
}

/// De qual credencial veio o token usado na consulta.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Via {
    ClaudeCode,
    Own,
}

#[derive(Clone, Debug)]
pub struct Usage {
    pub session: QuotaWindow,
    pub weekly: QuotaWindow,
}

impl Usage {
    pub fn window(&self, meter: Meter) -> &QuotaWindow {
        match meter {
            Meter::Session => &self.session,
            Meter::Weekly => &self.weekly,
        }
    }
}

