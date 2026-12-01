use crate::claude::{self, ApiError, Tokens};
use crate::config::AppConfig;
use crate::login::Pkce;
use crate::model::{Usage, Via};
use std::sync::mpsc::{self, Sender};
use std::thread;
use std::time::{Duration, Instant};

pub enum Cmd {
    Refresh,
    StartLogin,
    SubmitCode(String),
    CancelLogin,
    Configure(AppConfig),
}

pub enum Evt {
    Busy(bool),
    Snapshot(Usage),
    Tokens(Tokens),
    LoginPrompt,
    LoginOk,
    LoginFailed(String),
    NeedsLogin(String),
    Error(String),
}

struct Cand {
    via: Via,
    access: String,
    refresh: String,
    access_exp: i64,
}

pub fn spawn(cfg: AppConfig, evt_tx: Sender<Evt>) -> Sender<Cmd> {
    let (cmd_tx, cmd_rx) = mpsc::channel::<Cmd>();
    thread::spawn(move || {
        let mut cfg = cfg;
        let agent = claude::agent();
        let mut own: Option<Tokens> = cfg.own_token.as_ref().map(Tokens::from_set);
        let mut pending: Option<Pkce> = None;
        let mut next = Instant::now();
        loop {
            let wait = next
                .saturating_duration_since(Instant::now())
                .max(Duration::from_millis(200));
            match cmd_rx.recv_timeout(wait) {
                Ok(Cmd::Refresh) => {
                    if pending.is_none() {
                        next = refresh(&agent, &cfg, &mut own, &evt_tx);
                    }
                }
                Ok(Cmd::StartLogin) => {
                    pending = Some(start_login(&evt_tx));
                    next = Instant::now() + Duration::from_secs(3600);
                }
                Ok(Cmd::CancelLogin) => {
                    pending = None;
                    next = Instant::now();
                }
                Ok(Cmd::Configure(new_cfg)) => cfg = new_cfg,
                Ok(Cmd::SubmitCode(input)) => {
                    next = submit_code(&agent, &cfg, &mut own, &evt_tx, &mut pending, &input);
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if pending.is_none() {
                        next = refresh(&agent, &cfg, &mut own, &evt_tx);
                    } else {
                        next = Instant::now() + Duration::from_secs(600);
                    }
                }
            }
        }
    });
    cmd_tx
}

fn refresh(
    agent: &ureq::Agent,
    cfg: &AppConfig,
    own: &mut Option<Tokens>,
    tx: &Sender<Evt>,
) -> Instant {
    let _ = tx.send(Evt::Busy(true));
    let result = fetch_once(agent, cfg, own, tx);
    let _ = tx.send(Evt::Busy(false));
    match result {
        Ok(snapshot) => {
            let _ = tx.send(Evt::Snapshot(snapshot));
            Instant::now() + Duration::from_secs(cfg.refresh_secs.max(60))
        }
        Err(ApiError::RateLimited(_)) => {
            let _ = tx.send(Evt::Error(
                "A Anthropic está limitando as consultas. Tento de novo em 5 minutos.".to_owned(),
            ));
            Instant::now() + Duration::from_secs(300)
        }
        Err(ApiError::NoLogin) => {
            let _ = tx.send(Evt::NeedsLogin(
                "Entre com a sua conta do Claude para ver o consumo.".to_owned(),
            ));
            Instant::now() + Duration::from_secs(600)
        }
        Err(ApiError::Unauthorized(detail)) => {
            crate::config::log_line(&format!("sessão recusada: {detail}"));
            let _ = tx.send(Evt::NeedsLogin(
                "A sessão salva não vale mais. Entre com o navegador para renovar.".to_owned(),
            ));
            Instant::now() + Duration::from_secs(600)
        }
        Err(e) => {
            crate::config::log_line(&format!("falha ao consultar: {}", e.short()));
            let _ = tx.send(Evt::Error(e.short()));
            Instant::now() + Duration::from_secs(120)
        }
    }
}

fn fetch_once(
    agent: &ureq::Agent,
    cfg: &AppConfig,
    own: &mut Option<Tokens>,
    tx: &std::sync::mpsc::Sender<Evt>,
) -> Result<Usage, ApiError> {
    let now = chrono::Utc::now().timestamp_millis();
    let file = if cfg.use_claude_code_login { claude::read_creds() } else { None };

    let mut candidates: Vec<Cand> = Vec::new();
    if let Some(f) = &file {
        candidates.push(Cand {
            via: Via::ClaudeCode,
            access: f.access_token.clone(),
            refresh: f.refresh_token.clone(),
            access_exp: f.expires_at_ms,
        });
    }
    if let Some(o) = own.as_ref() {
        candidates.push(Cand {
            via: Via::Own,
            access: o.access_token.clone(),
            refresh: o.refresh_token.clone(),
            access_exp: o.expires_at_ms,
        });
    }

    if candidates.is_empty() {
        return Err(ApiError::NoLogin);
    }

    let mut last_auth: Option<ApiError> = None;

    // 1. Tokens de acesso ainda válidos.
    for cand in &candidates {
        if cand.access_exp <= now + 30_000 {
            continue;
        }
        match claude::fetch_usage(agent, &cand.access) {
            Ok(usage) => {
                return Ok(usage);
            }
            Err(ApiError::Unauthorized(msg)) => last_auth = Some(ApiError::Unauthorized(msg)),
            Err(e) => return Err(e),
        }
    }

    // 2. Renovação, preferindo a credencial do Claude Code.
    for cand in &candidates {
        if cand.refresh.is_empty() {
            continue;
        }
        match claude::refresh(agent, &cand.refresh) {
            Ok(tokens) => {
                // A credencial do Claude Code volta para o arquivo dele (o refresh token antigo
                // deixa de valer); so guardamos copia propria se nao puder gravar la.
                if cand.via == Via::ClaudeCode && cfg.write_back {
                    claude::write_back(&tokens, Some(cand.refresh.as_str()));
                } else {
                    *own = Some(tokens.clone());
                    let _ = tx.send(Evt::Tokens(tokens.clone()));
                }
                let value = claude::fetch_usage(agent, &tokens.access_token)?;
                return Ok(value);
            }
            Err(ApiError::Unauthorized(msg)) => last_auth = Some(ApiError::Unauthorized(msg)),
            Err(ApiError::RateLimited(text)) => return Err(ApiError::RateLimited(text)),
            Err(e) => return Err(e),
        }
    }

    Err(last_auth.unwrap_or_else(|| {
        ApiError::Unauthorized("Não consegui autenticar. Entre com o navegador.".to_owned())
    }))
}

fn start_login(tx: &Sender<Evt>) -> Pkce {
    let (pkce, url) = crate::login::authorize();
    let _ = tx.send(Evt::LoginPrompt);
    crate::config::log_line(&format!("login: abrir {url}"));
    if open::that(&url).is_err() {
        let _ = tx.send(Evt::LoginFailed(
            "Não consegui abrir o navegador. Use o link na janela.".to_owned(),
        ));
    }
    pkce
}

fn submit_code(
    agent: &ureq::Agent,
    cfg: &AppConfig,
    own: &mut Option<Tokens>,
    tx: &Sender<Evt>,
    pending: &mut Option<Pkce>,
    input: &str,
) -> Instant {
    let Some(pkce) = pending.as_ref() else {
        let _ = tx.send(Evt::LoginFailed(
            "Nenhuma tentativa de login em andamento. Comece de novo pelo link.".to_owned(),
        ));
        return Instant::now() + Duration::from_secs(600);
    };
    let verifier = pkce.verifier.clone();
    let state = pkce.state.clone();

    let (code, pasted_state) = match crate::login::parse_code(input) {
        Ok(parts) => parts,
        Err(message) => {
            let _ = tx.send(Evt::LoginFailed(message));
            return Instant::now() + Duration::from_secs(600);
        }
    };
    if let Some(pasted) = pasted_state {
        if pasted != state {
            let _ = tx.send(Evt::LoginFailed(
                "Esse código é de outra tentativa. Abra o link de novo e copie o código novo."
                    .to_owned(),
            ));
            return Instant::now() + Duration::from_secs(600);
        }
    }

    let _ = tx.send(Evt::Busy(true));
    match crate::login::exchange(agent, &code, &verifier, &state) {
        Ok(tokens) => {
            // O login do Mostrador so tem permissao de leitura do consumo: nunca vai para o
            // arquivo do Claude Code, para nao tirar as permissoes dele.
            *own = Some(tokens.clone());
            let _ = tx.send(Evt::Tokens(tokens.clone()));
            *pending = None;
            let _ = tx.send(Evt::LoginOk);
            match claude::fetch_usage(agent, &tokens.access_token) {
                Ok(usage) => {
                    let _ = tx.send(Evt::Snapshot(usage));
                }
                Err(e) => {
                    let _ = tx.send(Evt::Error(e.short()));
                }
            }
            let _ = tx.send(Evt::Busy(false));
            Instant::now() + Duration::from_secs(cfg.refresh_secs.max(60))
        }
        Err(message) => {
            crate::config::log_line(&format!("login: troca do código falhou: {message}"));
            let _ = tx.send(Evt::LoginFailed(message));
            let _ = tx.send(Evt::Busy(false));
            Instant::now() + Duration::from_secs(600)
        }
    }
}
