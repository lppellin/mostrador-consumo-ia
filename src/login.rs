use crate::claude::{self, CLIENT_ID, SCOPES, Tokens};
use base64::Engine;
use sha2::{Digest, Sha256};

/// O claude.ai nao aceita mais o retorno para `http://localhost`; o fluxo suportado
/// e o mesmo do Claude Code: a ultima pagina mostra um codigo e o usuario cola aqui.
pub const MANUAL_REDIRECT: &str = "https://platform.claude.com/oauth/code/callback";

pub struct Pkce {
    pub verifier: String,
    pub state: String,
}

impl Pkce {
    fn new() -> Self {
        // 32 bytes em base64url dao 43 caracteres, o mesmo formato que o Claude Code usa.
        let mut raw = [0u8; 32];
        getrandom::fill(&mut raw).expect("falha ao gerar aleatoriedade");
        let verifier = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(raw);
        let mut state_raw = [0u8; 32];
        getrandom::fill(&mut state_raw).expect("falha ao gerar aleatoriedade");
        let state = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(state_raw);
        Self { verifier, state }
    }

    fn challenge(&self) -> String {
        base64::engine::general_purpose::URL_SAFE_NO_PAD
            .encode(Sha256::digest(self.verifier.as_bytes()))
    }
}

/// Gera o par PKCE e a URL que o usuario deve abrir no navegador.
pub fn authorize() -> (Pkce, String) {
    let pkce = Pkce::new();
    let scope = SCOPES.join(" ");
    let url = format!(
        "https://claude.ai/oauth/authorize?code=true&client_id={}&response_type=code&redirect_uri={}&scope={}&code_challenge={}&code_challenge_method=S256&state={}",
        CLIENT_ID,
        enc(MANUAL_REDIRECT),
        enc(&scope),
        pkce.challenge(),
        pkce.state,
    );
    (pkce, url)
}

/// O codigo exibido vem no formato `codigo#estado`.
pub fn parse_code(input: &str) -> Result<(String, Option<String>), String> {
    let raw = input.trim();
    if raw.is_empty() {
        return Err("Cole o código que a página de autorização mostrou.".to_owned());
    }
    if raw.starts_with("http://") || raw.starts_with("https://") {
        return Err(
            "Isso é um endereço, não o código. Copie o texto mostrado no fim da página.".to_owned(),
        );
    }
    let (code, state) = match raw.split_once('#') {
        Some((code, state)) => (code.trim(), Some(state.trim().to_owned())),
        None => (raw, None),
    };
    if code.len() < 8 {
        return Err(
            "Esse código parece curto demais. Copie novamente o texto completo da página."
                .to_owned(),
        );
    }
    Ok((code.to_owned(), state.filter(|s| !s.is_empty())))
}

/// Troca o codigo colado pelos tokens, usando o redirecionamento manual.
pub fn exchange(
    agent: &ureq::Agent,
    code: &str,
    verifier: &str,
    state: &str,
) -> Result<Tokens, String> {
    claude::exchange_code(agent, code, verifier, state, MANUAL_REDIRECT).map_err(|e| e.short())
}

fn enc(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for b in input.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}
