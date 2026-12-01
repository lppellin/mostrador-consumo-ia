use crate::config::TokenSet;
use crate::model::QuotaWindow;
pub use crate::model::Usage;
use chrono::{DateTime, Utc};
use serde_json::Value;
use std::path::PathBuf;
use std::time::Duration;

pub const CLIENT_ID: &str = "9d1c250a-e61b-44d9-88ed-5944d1962f5e";
/// O endpoint de renovacao recusa clientes desconhecidos com 429; este UA e o do proprio Claude Code.
pub const USER_AGENT: &str = "claude-cli/2.1.332 (external, cli)";
pub const OAUTH_BETA: &str = "oauth-2025-04-20";
pub const USAGE_URL: &str = "https://api.anthropic.com/api/oauth/usage";
pub const TOKEN_URLS: [&str; 2] = [
    "https://platform.claude.com/v1/oauth/token",
    "https://console.anthropic.com/v1/oauth/token",
];
/// Unica permissao pedida no login do Mostrador: ler o perfil e a cota de uso.
pub const SCOPES: [&str; 1] = ["user:profile"];

#[derive(Debug)]
pub enum ApiError {
    /// Ainda nao ha nenhum login: usuario novo, ou o login do Claude Code esta desligado.
    NoLogin,
    Unauthorized(String),
    RateLimited(String),
    Other(String),
}

impl ApiError {
    pub fn short(&self) -> String {
        match self {
            ApiError::NoLogin => "nenhum login".to_owned(),
            ApiError::Unauthorized(m) => format!("sessão expirada: {}", brief(m)),
            ApiError::RateLimited(_) => "limite de requisições da Anthropic".to_owned(),
            ApiError::Other(m) => brief(m),
        }
    }
}

fn brief(s: &str) -> String {
    let compact = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let compact = compact.trim();
    if compact.chars().count() > 150 {
        format!("{}…", compact.chars().take(150).collect::<String>())
    } else if compact.is_empty() {
        "sem detalhes".to_owned()
    } else {
        compact.to_owned()
    }
}

pub fn agent() -> ureq::Agent {
    ureq::Agent::new_with_config(
        ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(25)))
            .http_status_as_error(false)
            .build(),
    )
}

#[derive(Clone, Debug)]
pub struct Tokens {
    pub access_token: String,
    pub refresh_token: String,
    pub expires_at_ms: i64,
    pub refresh_expires_at_ms: i64,
    pub scope: Option<String>,
    pub account_uuid: Option<String>,
    pub organization_uuid: Option<String>,
}

impl Tokens {
    pub fn to_set(&self) -> TokenSet {
        TokenSet {
            access_token: self.access_token.clone(),
            refresh_token: self.refresh_token.clone(),
            expires_at_ms: self.expires_at_ms,
            refresh_expires_at_ms: self.refresh_expires_at_ms,
            scope: self.scope.clone(),
        }
    }

    pub fn from_set(set: &TokenSet) -> Self {
        Self {
            access_token: set.access_token.clone(),
            refresh_token: set.refresh_token.clone(),
            expires_at_ms: set.expires_at_ms,
            refresh_expires_at_ms: set.refresh_expires_at_ms,
            scope: set.scope.clone(),
            account_uuid: None,
            organization_uuid: None,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Creds {
    pub access_token: String,
    pub refresh_token: String,
    pub expires_at_ms: i64,
}

#[derive(Debug, serde::Deserialize)]
struct TokenResponse {
    access_token: String,
    #[serde(default)]
    refresh_token: Option<String>,
    #[serde(default)]
    expires_in: Option<f64>,
    #[serde(default)]
    refresh_token_expires_in: Option<f64>,
    #[serde(default)]
    scope: Option<String>,
    #[serde(default)]
    account: Option<Account>,
    #[serde(default)]
    organization: Option<Account>,
}

#[derive(Debug, serde::Deserialize)]
struct Account {
    #[serde(default)]
    uuid: Option<String>,
}

pub fn credentials_path() -> PathBuf {
    dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".claude")
        .join(".credentials.json")
}

pub fn read_creds() -> Option<Creds> {
    let raw = std::fs::read_to_string(credentials_path()).ok()?;
    let value: Value = serde_json::from_str(&raw).ok()?;
    let oauth = value.get("claudeAiOauth")?;
    Some(Creds {
        access_token: oauth.get("accessToken")?.as_str()?.to_owned(),
        refresh_token: oauth
            .get("refreshToken")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_owned(),
        expires_at_ms: oauth.get("expiresAt").and_then(|v| v.as_i64()).unwrap_or(0),
    })
}

fn post_token(
    agent: &ureq::Agent,
    body: Value,
    fallback_refresh: Option<&str>,
) -> Result<Tokens, ApiError> {
    let mut last_err: Option<ApiError> = None;
    for url in TOKEN_URLS {
        let req = agent
            .post(url)
            .header("content-type", "application/json")
            .header("accept", "application/json")
            .header("user-agent", USER_AGENT)
            .header("anthropic-beta", OAUTH_BETA);
        let mut resp = match req.send(body.to_string()) {
            Ok(r) => r,
            Err(e) => {
                last_err = Some(ApiError::Other(format!("falha de rede: {e}")));
                continue;
            }
        };
        let status = resp.status().as_u16();
        let text = resp.body_mut().read_to_string().unwrap_or_default();
        match status {
            200 => {
                let parsed: TokenResponse = serde_json::from_str(&text)
                    .map_err(|e| ApiError::Other(format!("resposta inválida do login: {e}")))?;
                let refresh = parsed
                    .refresh_token
                    .or_else(|| fallback_refresh.map(str::to_owned))
                    .ok_or_else(|| {
                        ApiError::Other("a resposta do login veio sem refresh token".to_owned())
                    })?;
                let now = Utc::now().timestamp_millis();
                let expires_in = parsed.expires_in.unwrap_or(28_800.0);
                return Ok(Tokens {
                    access_token: parsed.access_token,
                    refresh_token: refresh,
                    expires_at_ms: now + (expires_in * 1000.0) as i64,
                    refresh_expires_at_ms: parsed
                        .refresh_token_expires_in
                        .map(|s| now + (s * 1000.0) as i64)
                        .unwrap_or(0),
                    scope: parsed.scope,
                    account_uuid: parsed.account.and_then(|a| a.uuid),
                    organization_uuid: parsed.organization.and_then(|o| o.uuid),
                });
            }
            429 => return Err(ApiError::RateLimited(brief(&text))),
            400 | 401 | 403 => return Err(ApiError::Unauthorized(brief(&text))),
            _ => last_err = Some(ApiError::Other(format!("HTTP {status}: {}", brief(&text)))),
        }
    }
    Err(last_err.unwrap_or_else(|| ApiError::Other("não consegui falar com o login".to_owned())))
}

pub fn refresh(agent: &ureq::Agent, refresh_token: &str) -> Result<Tokens, ApiError> {
    let body = serde_json::json!({
        "grant_type": "refresh_token",
        "refresh_token": refresh_token,
        "client_id": CLIENT_ID,
    });
    post_token(agent, body, Some(refresh_token))
}

pub fn exchange_code(
    agent: &ureq::Agent,
    code: &str,
    verifier: &str,
    state: &str,
    redirect_uri: &str,
) -> Result<Tokens, ApiError> {
    let body = serde_json::json!({
        "grant_type": "authorization_code",
        "code": code,
        "redirect_uri": redirect_uri,
        "client_id": CLIENT_ID,
        "code_verifier": verifier,
        "state": state,
    });
    post_token(agent, body, None)
}

pub fn fetch_usage(agent: &ureq::Agent, access_token: &str) -> Result<Usage, ApiError> {
    let mut resp = agent
        .get(USAGE_URL)
        .header("authorization", format!("Bearer {access_token}"))
        .header("anthropic-beta", OAUTH_BETA)
        .header("accept", "application/json")
        .header("user-agent", USER_AGENT)
        .call()
        .map_err(|e| ApiError::Other(format!("falha de rede: {e}")))?;
    let status = resp.status().as_u16();
    let text = resp.body_mut().read_to_string().unwrap_or_default();
    match status {
        200 => {
            let root: Value = serde_json::from_str(&text)
                .map_err(|e| ApiError::Other(format!("resposta de cota inválida: {e}")))?;
            Ok(parse_usage(&root))
        }
        401 => Err(ApiError::Unauthorized(brief(&text))),
        429 => Err(ApiError::RateLimited(brief(&text))),
        _ => Err(ApiError::Other(format!("HTTP {status}: {}", brief(&text)))),
    }
}

fn resets_at(value: &Value) -> Option<DateTime<Utc>> {
    value
        .get("resets_at")
        .and_then(|v| v.as_str())
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map(|d| d.with_timezone(&Utc))
}

fn window_for(root: &Value, key: &str, limit_kinds: &[&str]) -> QuotaWindow {
    if let Some(w) = root.get(key).filter(|v| !v.is_null()) {
        if let Some(pct) = w.get("utilization").and_then(|v| v.as_f64()) {
            return QuotaWindow {
                used_pct: pct as f32,
                resets_at: resets_at(w),
            };
        }
    }
    if let Some(limits) = root.get("limits").and_then(|v| v.as_array()) {
        for limit in limits {
            let kind = limit.get("kind").and_then(|v| v.as_str());
            let group = limit.get("group").and_then(|v| v.as_str());
            let matches = limit_kinds
                .iter()
                .any(|k| kind == Some(*k) || group == Some(*k));
            if !matches {
                continue;
            }
            let pct = limit
                .get("percent")
                .and_then(|v| v.as_f64())
                .or_else(|| limit.get("utilization").and_then(|v| v.as_f64()));
            if let Some(pct) = pct {
                return QuotaWindow {
                    used_pct: pct as f32,
                    resets_at: resets_at(limit),
                };
            }
        }
    }
    QuotaWindow::default()
}

pub fn parse_usage(root: &Value) -> Usage {
    Usage {
        session: window_for(root, "five_hour", &["session"]),
        weekly: window_for(root, "seven_day", &["weekly_all", "weekly"]),
    }
}

/// Grava os tokens no arquivo do Claude Code, sem sobrescrever uma renovacao concorrente.
/// `prev_refresh` e o refresh token lido antes da renovacao; `None` pula a checagem (login novo).
pub fn write_back(tokens: &Tokens, prev_refresh: Option<&str>) -> bool {
    let path = credentials_path();
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return false;
    };
    let Ok(mut value) = serde_json::from_str::<Value>(&raw) else {
        return false;
    };
    if let Some(prev) = prev_refresh {
        let current = value
            .pointer("/claudeAiOauth/refreshToken")
            .and_then(|v| v.as_str())
            .unwrap_or_default();
        if current != prev {
            // O Claude Code renovou por conta propria nesse meio tempo: nao pisar no token dele.
            return false;
        }
    }
    let Some(oauth) = value
        .get_mut("claudeAiOauth")
        .and_then(|v| v.as_object_mut())
    else {
        return false;
    };

    let backup = path.with_extension("json.mostrador.bak");
    if !backup.exists() {
        let _ = std::fs::copy(&path, &backup);
    }

    oauth.insert(
        "accessToken".to_owned(),
        Value::String(tokens.access_token.clone()),
    );
    oauth.insert(
        "refreshToken".to_owned(),
        Value::String(tokens.refresh_token.clone()),
    );
    oauth.insert("expiresAt".to_owned(), Value::from(tokens.expires_at_ms));
    if tokens.refresh_expires_at_ms > 0 {
        oauth.insert(
            "refreshTokenExpiresAt".to_owned(),
            Value::from(tokens.refresh_expires_at_ms),
        );
    }
    if let Some(scope) = &tokens.scope {
        let list: Vec<Value> = scope
            .split(|c: char| c.is_whitespace() || c == ',')
            .filter(|s| !s.is_empty())
            .map(|s| Value::String(s.to_owned()))
            .collect();
        if !list.is_empty() {
            oauth.insert("scopes".to_owned(), Value::Array(list));
        }
    }
    if let Some(uuid) = &tokens.account_uuid {
        oauth.insert("accountUuid".to_owned(), Value::String(uuid.clone()));
    }
    if let Some(uuid) = &tokens.organization_uuid {
        oauth.insert("organizationUuid".to_owned(), Value::String(uuid.clone()));
    }

    let Ok(json) = serde_json::to_vec(&value) else {
        return false;
    };
    let tmp = path.with_extension(format!("json.tmp{}", std::process::id()));
    if std::fs::write(&tmp, json).is_err() {
        return false;
    }
    std::fs::rename(&tmp, &path).is_ok()
}
