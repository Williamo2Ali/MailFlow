use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::Engine;
use rand::RngCore;
use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::error::AppError;

const AUTH_ENDPOINT: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const TOKEN_ENDPOINT: &str = "https://oauth2.googleapis.com/token";
const MICROSOFT_AUTH_ENDPOINT: &str =
    "https://login.microsoftonline.com/common/oauth2/v2.0/authorize";
const MICROSOFT_TOKEN_ENDPOINT: &str = "https://login.microsoftonline.com/common/oauth2/v2.0/token";
const GRAPH: &str = "https://graph.microsoft.com/v1.0";
const KEYRING_SERVICE: &str = "mailflow";

/// Scopes requested for every Google account.
///
/// `gmail.modify` covers reading, labels, and drafts, and `gmail.send` covers
/// sending. `https://mail.google.com/` is the only scope that allows permanent
/// deletion (`messages.delete` / `messages.batchDelete`), which Empty Trash
/// needs; `gmail.modify` stops at the recoverable Trash folder.
pub const SCOPES: &str = "openid email \
    https://www.googleapis.com/auth/gmail.modify \
    https://www.googleapis.com/auth/gmail.send \
    https://mail.google.com/";

/// The OAuth client downloaded from Google Cloud Console.
#[derive(Debug, Clone)]
pub struct ClientConfig {
    pub client_id: String,
    pub client_secret: String,
}

#[derive(Deserialize)]
struct Wrapper {
    #[serde(default)]
    installed: Option<RawClient>,
    #[serde(default)]
    web: Option<RawClient>,
}

#[derive(Deserialize)]
struct RawClient {
    client_id: String,
    client_secret: String,
}

/// Loads the desktop client credentials.
///
/// The file stays outside source control. Lookup order: the
/// `MAILFLOW_OAUTH_CLIENT` variable (inline JSON or a path), then a file next
/// to the executable, then the project folders used during development.
pub fn client_config() -> Result<ClientConfig, AppError> {
    let mut candidates: Vec<PathBuf> = Vec::new();

    if let Ok(value) = std::env::var("MAILFLOW_OAUTH_CLIENT") {
        let trimmed = value.trim();
        if trimmed.starts_with('{') {
            return parse(trimmed);
        }
        candidates.push(PathBuf::from(trimmed));
    }

    if let Ok(executable) = std::env::current_exe() {
        if let Some(directory) = executable.parent() {
            candidates.push(directory.join("oauth-client.json"));
        }
    }

    if let Ok(current) = std::env::current_dir() {
        candidates.push(current.join("oauth-client.json"));
        candidates.push(current.join("..").join("oauth-client.json"));

        // The file Google downloads keeps a generated name, so accept it too.
        if let Ok(entries) = std::fs::read_dir(current.join("test")) {
            for entry in entries.flatten() {
                let path = entry.path();
                let name = path
                    .file_name()
                    .and_then(|value| value.to_str())
                    .unwrap_or_default();
                if name.starts_with("client_secret") && name.ends_with(".json") {
                    candidates.push(path);
                }
            }
        }
    }

    for path in candidates {
        if let Ok(text) = std::fs::read_to_string(&path) {
            return parse(&text);
        }
    }

    Err(AppError::Config(
        "Google client credentials were not found. Add oauth-client.json next to the app.".into(),
    ))
}

fn parse(text: &str) -> Result<ClientConfig, AppError> {
    if let Ok(wrapper) = serde_json::from_str::<Wrapper>(text) {
        if let Some(raw) = wrapper.installed.or(wrapper.web) {
            return finish(raw);
        }
    }

    let raw: RawClient = serde_json::from_str(text)
        .map_err(|_| AppError::Config("oauth-client.json is not a valid client file.".into()))?;
    finish(raw)
}

fn finish(raw: RawClient) -> Result<ClientConfig, AppError> {
    if raw.client_id.trim().is_empty() || raw.client_secret.trim().is_empty() {
        return Err(AppError::Config(
            "oauth-client.json is missing the client id or secret.".into(),
        ));
    }

    Ok(ClientConfig {
        client_id: raw.client_id,
        client_secret: raw.client_secret,
    })
}

/// The Microsoft app registration (Entra ID) used for Outlook accounts.
#[derive(Debug, Clone)]
pub struct MicrosoftConfig {
    pub client_id: String,
    /// `common` accepts both work/school and personal accounts.
    pub tenant: String,
}

#[derive(Deserialize)]
struct MicrosoftRaw {
    #[serde(default, alias = "appId")]
    client_id: Option<String>,
    #[serde(default)]
    tenant: Option<String>,
}

/// Loads the Microsoft client id.
///
/// Lookup order: `MAILFLOW_MICROSOFT_CLIENT` (an id or a path), then
/// `microsoft-client.json` next to the executable, then in the project folders.
/// Unlike Google, desktop Microsoft apps are public clients: no secret is read.
pub fn microsoft_config() -> Result<MicrosoftConfig, AppError> {
    let mut candidates: Vec<PathBuf> = Vec::new();

    if let Ok(value) = std::env::var("MAILFLOW_MICROSOFT_CLIENT") {
        let trimmed = value.trim();
        if !trimmed.is_empty() {
            if trimmed.starts_with('{') || trimmed.ends_with(".json") {
                if trimmed.starts_with('{') {
                    return parse_microsoft(trimmed);
                }
                candidates.push(PathBuf::from(trimmed));
            } else {
                return Ok(MicrosoftConfig {
                    client_id: trimmed.to_string(),
                    tenant: "common".into(),
                });
            }
        }
    }

    if let Ok(executable) = std::env::current_exe() {
        if let Some(directory) = executable.parent() {
            candidates.push(directory.join("microsoft-client.json"));
        }
    }

    if let Ok(current) = std::env::current_dir() {
        candidates.push(current.join("microsoft-client.json"));
        candidates.push(current.join("..").join("microsoft-client.json"));
        candidates.push(current.join("src-tauri").join("microsoft-client.json"));
    }

    for path in candidates {
        if let Ok(text) = std::fs::read_to_string(&path) {
            return parse_microsoft(&text);
        }
    }

    Err(AppError::Config(
        "Microsoft client id was not found. Add microsoft-client.json with your Entra app client_id.".into(),
    ))
}

fn parse_microsoft(text: &str) -> Result<MicrosoftConfig, AppError> {
    let raw: MicrosoftRaw = serde_json::from_str(text).map_err(|_| {
        AppError::Config("microsoft-client.json is not a valid client file.".into())
    })?;

    let client_id = raw.client_id.unwrap_or_default().trim().to_string();
    if client_id.is_empty() {
        return Err(AppError::Config(
            "microsoft-client.json is missing the client_id.".into(),
        ));
    }

    Ok(MicrosoftConfig {
        client_id,
        tenant: raw
            .tenant
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| "common".into()),
    })
}

/// The PKCE verifier and its S256 challenge.
pub struct Pkce {
    pub verifier: String,
    pub challenge: String,
}

pub fn pkce() -> Pkce {
    let mut bytes = [0u8; 64];
    rand::thread_rng().fill_bytes(&mut bytes);
    let verifier = base64_url(&bytes);
    let challenge = base64_url(&Sha256::digest(verifier.as_bytes()));

    Pkce {
        verifier,
        challenge,
    }
}

pub fn random_state() -> String {
    let mut bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut bytes);
    base64_url(&bytes)
}

fn base64_url(bytes: &[u8]) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

/// The one sign-in flow the app can have waiting at a time.
///
/// Closing the browser leaves the listener with nothing to answer, so the flow
/// has to be interruptible: without this flag the dialog would sit on "Waiting
/// for Google…" until the timeout expired. Starting a new flow also cancels the
/// previous one, so a stale listener never keeps a port (and its browser tab)
/// half-alive.
#[derive(Default)]
pub struct OAuthFlow {
    current: Mutex<Option<Arc<AtomicBool>>>,
}

impl OAuthFlow {
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a fresh flow and stops any earlier one.
    pub fn begin(&self) -> Arc<AtomicBool> {
        let flag = Arc::new(AtomicBool::new(false));

        if let Ok(mut current) = self.current.lock() {
            if let Some(previous) = current.replace(Arc::clone(&flag)) {
                previous.store(true, Ordering::SeqCst);
            }
        }

        flag
    }

    /// Clears the slot, but only when it still belongs to `flag`, so a late
    /// finish can never cancel the next attempt.
    pub fn finish(&self, flag: &Arc<AtomicBool>) {
        if let Ok(mut current) = self.current.lock() {
            let same = current
                .as_ref()
                .is_some_and(|current| Arc::ptr_eq(current, flag));
            if same {
                *current = None;
            }
        }
    }

    /// Asks the waiting flow to stop. Returns whether one was waiting.
    pub fn cancel(&self) -> bool {
        let Ok(current) = self.current.lock() else {
            return false;
        };

        match current.as_ref() {
            Some(flag) => {
                flag.store(true, Ordering::SeqCst);
                true
            }
            None => false,
        }
    }
}

/// A loopback listener bound before the browser opens, so the redirect port is
/// known and no local firewall prompt appears mid-flow.
pub struct Loopback {
    listener: TcpListener,
    pub port: u16,
}

impl Loopback {
    pub fn bind() -> Result<Self, AppError> {
        let listener = TcpListener::bind(("127.0.0.1", 0))
            .map_err(|error| AppError::Network(error.to_string()))?;
        let port = listener
            .local_addr()
            .map_err(|error| AppError::Network(error.to_string()))?
            .port();
        listener
            .set_nonblocking(true)
            .map_err(|error| AppError::Network(error.to_string()))?;

        Ok(Self { listener, port })
    }

    /// Waits for the provider's redirect and returns the authorization code.
    ///
    /// `cancel` is polled with the listener, so closing the browser and pressing
    /// Cancel in MailFlow ends the wait immediately instead of after the timeout.
    pub fn wait(
        &self,
        expected_state: &str,
        timeout: Duration,
        cancel: &AtomicBool,
    ) -> Result<String, AppError> {
        let deadline = Instant::now() + timeout;

        loop {
            if cancel.load(Ordering::SeqCst) {
                return Err(AppError::Cancelled);
            }

            if Instant::now() >= deadline {
                return Err(AppError::Timeout);
            }

            match self.listener.accept() {
                Ok((stream, _)) => {
                    if let Some(code) = Self::handle(stream, expected_state)? {
                        return Ok(code);
                    }
                }
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(120));
                }
                Err(error) => return Err(AppError::Network(error.to_string())),
            }
        }
    }

    fn handle(mut stream: TcpStream, expected_state: &str) -> Result<Option<String>, AppError> {
        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));

        let mut buffer = [0u8; 8192];
        let read = stream
            .read(&mut buffer)
            .map_err(|error| AppError::Network(error.to_string()))?;
        let request = String::from_utf8_lossy(&buffer[..read]);
        let request_line = request.lines().next().unwrap_or_default();
        let target = request_line.split_whitespace().nth(1).unwrap_or("/");
        let (path, query) = target.split_once('?').unwrap_or((target, ""));

        if path != "/" && path != "/oauth2callback" {
            respond(
                &mut stream,
                404,
                "Not found",
                "This page is not part of the MailFlow sign-in.",
            );
            return Ok(None);
        }

        let mut code = None;
        let mut state = None;
        let mut error = None;
        let mut description = None;

        for (key, value) in url::form_urlencoded::parse(query.as_bytes()) {
            match key.as_ref() {
                "code" => code = Some(value.into_owned()),
                "state" => state = Some(value.into_owned()),
                "error" => error = Some(value.into_owned()),
                "error_description" => description = Some(value.into_owned()),
                _ => {}
            }
        }

        if let Some(error) = error {
            respond(
                &mut stream,
                200,
                "Sign-in cancelled",
                "Google did not finish the sign-in. Close this tab and try again in MailFlow.",
            );
            return Err(AppError::OAuth(description.unwrap_or(error)));
        }

        match (code, state) {
            (Some(code), Some(state)) if state == expected_state => {
                respond(
                    &mut stream,
                    200,
                    "MailFlow is connected",
                    "You can close this tab and return to MailFlow.",
                );
                Ok(Some(code))
            }
            _ => {
                respond(
                    &mut stream,
                    400,
                    "Invalid response",
                    "The sign-in response was incomplete. Please try again from MailFlow.",
                );
                Ok(None)
            }
        }
    }
}

fn respond(stream: &mut TcpStream, status: u16, title: &str, message: &str) {
    let page = format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\
         <title>{title} · MailFlow</title>\
         <style>body{{margin:0;min-height:100vh;display:grid;place-items:center;\
         font-family:system-ui,-apple-system,'Segoe UI',sans-serif;background:#f6f8f7;color:#173029}}\
         .card{{max-width:420px;padding:40px 36px;text-align:center;background:#fff;\
         border:1px solid #e2e8e5;border-radius:14px;box-shadow:0 12px 40px rgba(23,48,41,.08)}}\
         .mark{{width:56px;height:56px;margin:0 auto;display:grid;place-items:center;\
         border-radius:14px;background:#1f6f4f;color:#fff;font-size:26px;font-weight:600}}\
         h1{{font-size:20px;margin:18px 0 8px}}\
         p{{font-size:13px;line-height:1.7;color:#5b6b65;margin:0}}</style></head>\
         <body><div class=\"card\"><div class=\"mark\">@</div>\
         <h1>{title}</h1><p>{message}</p></div></body></html>"
    );

    let response = format!(
        "HTTP/1.1 {status} {title}\r\nContent-Type: text/html; charset=utf-8\r\n\
         Content-Length: {length}\r\nConnection: close\r\n\r\n{page}",
        length = page.len()
    );

    let _ = stream.write_all(response.as_bytes());
    let _ = stream.flush();
}

pub fn authorize_url(
    config: &ClientConfig,
    redirect_uri: &str,
    state: &str,
    pkce: &Pkce,
    login_hint: Option<&str>,
) -> String {
    let mut url = reqwest::Url::parse(AUTH_ENDPOINT).expect("the authorization endpoint is valid");
    url.query_pairs_mut()
        .append_pair("client_id", &config.client_id)
        .append_pair("redirect_uri", redirect_uri)
        .append_pair("response_type", "code")
        .append_pair("scope", SCOPES)
        .append_pair("access_type", "offline")
        .append_pair("prompt", "select_account consent")
        .append_pair("include_granted_scopes", "true")
        .append_pair("state", state)
        .append_pair("code_challenge", &pkce.challenge)
        .append_pair("code_challenge_method", "S256");

    // `prompt=select_account` always shows the chooser, and the hint simply
    // pre-selects the account the person typed. Google still lets them pick a
    // different one, so a wrong hint is an inconvenience, never a dead end.
    if let Some(hint) = login_hint.map(str::trim).filter(|value| !value.is_empty()) {
        url.query_pairs_mut().append_pair("login_hint", hint);
    }

    url.into()
}

/// Scopes requested for every Microsoft account.
///
/// `Mail.ReadWrite` covers reading, folders, and drafts; `Mail.Send` covers
/// sending; `User.Read` identifies which mailbox signed in.
pub const MICROSOFT_SCOPES: &str =
    "openid profile email offline_access User.Read Mail.ReadWrite Mail.Send";

pub fn microsoft_authorize_url(
    config: &MicrosoftConfig,
    redirect_uri: &str,
    state: &str,
    pkce: &Pkce,
    login_hint: Option<&str>,
) -> String {
    let endpoint = microsoft_endpoint(MICROSOFT_AUTH_ENDPOINT, &config.tenant);
    let mut url = reqwest::Url::parse(&endpoint).expect("the authorization endpoint is valid");
    url.query_pairs_mut()
        .append_pair("client_id", &config.client_id)
        .append_pair("redirect_uri", redirect_uri)
        .append_pair("response_type", "code")
        .append_pair("response_mode", "query")
        .append_pair("scope", MICROSOFT_SCOPES)
        .append_pair("state", state)
        .append_pair("code_challenge", &pkce.challenge)
        .append_pair("code_challenge_method", "S256")
        // Always show the account picker, so several Microsoft accounts can
        // live on one machine.
        .append_pair("prompt", "select_account");

    if let Some(hint) = login_hint.map(str::trim).filter(|value| !value.is_empty()) {
        url.query_pairs_mut().append_pair("login_hint", hint);
    }

    url.into()
}

/// Puts the tenant in the endpoint, refusing anything that could rewrite it.
fn microsoft_endpoint(template: &str, tenant: &str) -> String {
    let safe = tenant
        .chars()
        .all(|character| character.is_ascii_alphanumeric() || matches!(character, '.' | '-'));
    let tenant = if safe && !tenant.is_empty() {
        tenant
    } else {
        "common"
    };

    template.replace("/common/", &format!("/{tenant}/"))
}

pub async fn microsoft_exchange_code(
    http: &reqwest::Client,
    config: &MicrosoftConfig,
    code: &str,
    redirect_uri: &str,
    verifier: &str,
) -> Result<TokenResponse, AppError> {
    post_microsoft_token(
        http,
        config,
        &[
            ("client_id", config.client_id.as_str()),
            ("scope", MICROSOFT_SCOPES),
            ("code", code),
            ("redirect_uri", redirect_uri),
            ("grant_type", "authorization_code"),
            ("code_verifier", verifier),
        ],
    )
    .await
}

pub async fn microsoft_refresh(
    http: &reqwest::Client,
    config: &MicrosoftConfig,
    refresh_token: &str,
) -> Result<TokenResponse, AppError> {
    post_microsoft_token(
        http,
        config,
        &[
            ("client_id", config.client_id.as_str()),
            ("scope", MICROSOFT_SCOPES),
            ("refresh_token", refresh_token),
            ("grant_type", "refresh_token"),
        ],
    )
    .await
}

async fn post_microsoft_token(
    http: &reqwest::Client,
    config: &MicrosoftConfig,
    params: &[(&str, &str)],
) -> Result<TokenResponse, AppError> {
    let endpoint = microsoft_endpoint(MICROSOFT_TOKEN_ENDPOINT, &config.tenant);
    let response = http
        .post(endpoint)
        .form(params)
        .send()
        .await
        .map_err(microsoft_network)?;
    let status = response.status();
    let text = response.text().await.map_err(microsoft_network)?;

    if !status.is_success() {
        return Err(microsoft_token_error(&text));
    }

    serde_json::from_str(&text)
        .map_err(|_| AppError::OAuth("Microsoft returned an unexpected token response.".into()))
}

fn microsoft_token_error(body: &str) -> AppError {
    #[derive(Deserialize)]
    struct Body {
        error: String,
        #[serde(default)]
        error_description: Option<String>,
    }

    if let Ok(parsed) = serde_json::from_str::<Body>(body) {
        if parsed.error == "invalid_grant" {
            return AppError::ReconnectRequired;
        }
        if parsed.error == "invalid_client" {
            return AppError::Config(
                "Microsoft rejected the app registration. Check the client id and that the redirect URI is registered as http://localhost."
                    .into(),
            );
        }
        return AppError::OAuth(
            parsed
                .error_description
                .unwrap_or_else(|| "Microsoft rejected the sign-in request.".into()),
        );
    }

    AppError::OAuth("Microsoft rejected the sign-in request.".into())
}

fn microsoft_network(error: reqwest::Error) -> AppError {
    if error.is_timeout() {
        AppError::Network("The connection to Microsoft timed out.".into())
    } else {
        AppError::Network("Could not reach Microsoft. Check your connection.".into())
    }
}

/// The mailbox identity Graph reports for a token.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MicrosoftProfile {
    pub id: String,
    #[serde(default)]
    pub display_name: Option<String>,
    #[serde(default)]
    pub mail: Option<String>,
    #[serde(default)]
    pub user_principal_name: Option<String>,
}

impl MicrosoftProfile {
    /// The address MailFlow shows; personal accounts often have no `mail`.
    pub fn email(&self) -> Option<String> {
        self.mail
            .clone()
            .or_else(|| self.user_principal_name.clone())
            .filter(|value| value.contains('@'))
    }
}

pub async fn microsoft_profile(
    http: &reqwest::Client,
    access_token: &str,
) -> Result<MicrosoftProfile, AppError> {
    let response = http
        .get(format!(
            "{GRAPH}/me?$select=id,displayName,mail,userPrincipalName"
        ))
        .bearer_auth(access_token)
        .send()
        .await
        .map_err(microsoft_network)?;

    if response.status() == reqwest::StatusCode::UNAUTHORIZED {
        return Err(AppError::ReconnectRequired);
    }
    if !response.status().is_success() {
        return Err(AppError::OAuth(
            "Microsoft did not share the account identity.".into(),
        ));
    }

    response
        .json::<MicrosoftProfile>()
        .await
        .map_err(|_| AppError::OAuth("Microsoft returned an unreadable account identity.".into()))
}

#[derive(Debug, Deserialize)]
pub struct TokenResponse {
    pub access_token: String,
    #[serde(default)]
    pub refresh_token: Option<String>,
    #[serde(default)]
    pub expires_in: Option<i64>,
    #[serde(default)]
    pub id_token: Option<String>,
    /// The scopes Google actually granted, space separated.
    #[serde(default)]
    pub scope: Option<String>,
}

/// The scopes MailFlow cannot work without.
pub const REQUIRED_SCOPES: [&str; 3] = [
    "https://www.googleapis.com/auth/gmail.modify",
    "https://www.googleapis.com/auth/gmail.send",
    "https://mail.google.com/",
];

/// The scope that already implies every narrower Gmail scope.
const FULL_GMAIL_SCOPE: &str = "https://mail.google.com/";

fn grants(granted: &[&str], required: &str) -> bool {
    if granted.contains(&required) {
        return true;
    }

    // Google may answer with the full-mail scope alone; it already covers
    // reading, sending, and permanent deletion.
    required.starts_with("https://www.googleapis.com/auth/gmail.")
        && granted.contains(&FULL_GMAIL_SCOPE)
}

/// Returns the required scopes Google did not grant.
///
/// Google's consent screen lets a person uncheck individual permissions, and
/// the flow still "succeeds" with a token that cannot read a single message.
/// Checking here turns that silent half-success into a readable error.
pub fn missing_scopes(granted: Option<&str>) -> Vec<&'static str> {
    let Some(granted) = granted else {
        // No scope list means Google said nothing; do not invent a failure.
        return Vec::new();
    };
    let granted: Vec<&str> = granted.split_whitespace().collect();

    REQUIRED_SCOPES
        .into_iter()
        .filter(|required| !grants(&granted, required))
        .collect()
}

pub async fn exchange_code(
    http: &reqwest::Client,
    config: &ClientConfig,
    code: &str,
    redirect_uri: &str,
    verifier: &str,
) -> Result<TokenResponse, AppError> {
    post_token(
        http,
        &[
            ("code", code),
            ("client_id", &config.client_id),
            ("client_secret", &config.client_secret),
            ("redirect_uri", redirect_uri),
            ("grant_type", "authorization_code"),
            ("code_verifier", verifier),
        ],
    )
    .await
}

pub async fn refresh(
    http: &reqwest::Client,
    config: &ClientConfig,
    refresh_token: &str,
) -> Result<TokenResponse, AppError> {
    post_token(
        http,
        &[
            ("client_id", &config.client_id),
            ("client_secret", &config.client_secret),
            ("refresh_token", refresh_token),
            ("grant_type", "refresh_token"),
        ],
    )
    .await
}

async fn post_token(
    http: &reqwest::Client,
    params: &[(&str, &str)],
) -> Result<TokenResponse, AppError> {
    let response = http
        .post(TOKEN_ENDPOINT)
        .form(params)
        .send()
        .await
        .map_err(network)?;
    let status = response.status();
    let text = response.text().await.map_err(network)?;

    if !status.is_success() {
        return Err(token_error(&text));
    }

    serde_json::from_str(&text)
        .map_err(|_| AppError::OAuth("Google returned an unexpected token response.".into()))
}

fn token_error(body: &str) -> AppError {
    #[derive(Deserialize)]
    struct Body {
        error: String,
        #[serde(default)]
        error_description: Option<String>,
    }

    if let Ok(parsed) = serde_json::from_str::<Body>(body) {
        if parsed.error == "invalid_grant" {
            return AppError::ReconnectRequired;
        }
        return AppError::OAuth(
            parsed
                .error_description
                .unwrap_or_else(|| "Google rejected the sign-in request.".into()),
        );
    }

    AppError::OAuth("Google rejected the sign-in request.".into())
}

fn network(error: reqwest::Error) -> AppError {
    if error.is_timeout() {
        AppError::Network("The connection to Google timed out.".into())
    } else {
        AppError::Network("Could not reach Google. Check your connection.".into())
    }
}

#[derive(Debug, Deserialize)]
pub struct Claims {
    pub sub: String,
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
}

/// Reads the identity claims from Google's ID token.
///
/// The token arrives directly from Google over TLS, so the payload is trusted
/// without a second signature check.
pub fn claims(id_token: &str) -> Result<Claims, AppError> {
    let payload = id_token
        .split('.')
        .nth(1)
        .ok_or_else(|| AppError::OAuth("Google did not return an identity token.".into()))?;
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(payload.trim_end_matches('='))
        .map_err(|_| AppError::OAuth("Google returned an unreadable identity token.".into()))?;

    serde_json::from_slice(&bytes)
        .map_err(|_| AppError::OAuth("Google returned an unreadable identity token.".into()))
}

pub fn save_refresh_token(account_id: &str, token: &str) -> Result<(), AppError> {
    entry(account_id)?
        .set_password(token)
        .map_err(|_| AppError::State("Could not store the Google token securely.".into()))
}

pub fn load_refresh_token(account_id: &str) -> Result<String, AppError> {
    entry(account_id)?
        .get_password()
        .map_err(|_| AppError::ReconnectRequired)
}

pub fn forget_refresh_token(account_id: &str) {
    if let Ok(entry) = entry(account_id) {
        let _ = entry.delete_credential();
    }
}

fn entry(account_id: &str) -> Result<keyring::Entry, AppError> {
    keyring::Entry::new(KEYRING_SERVICE, account_id)
        .map_err(|_| AppError::State("Windows Credential Manager is unavailable.".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_a_token_that_carries_every_required_scope() {
        let granted = format!("openid email {}", REQUIRED_SCOPES.join(" "));

        assert!(missing_scopes(Some(&granted)).is_empty());
    }

    #[test]
    fn catches_sign_in_only_consent() {
        // This is the exact shape that produced an unexplainable Gmail 403.
        let missing = missing_scopes(Some(
            "openid https://www.googleapis.com/auth/userinfo.email",
        ));

        assert_eq!(missing.len(), 3);
    }

    #[test]
    fn the_full_mail_scope_covers_the_narrower_gmail_scopes() {
        let granted = "openid email https://mail.google.com/";

        assert!(missing_scopes(Some(granted)).is_empty());
    }

    #[test]
    fn stays_quiet_when_google_sends_no_scope_list() {
        assert!(missing_scopes(None).is_empty());
    }

    #[test]
    fn a_cancelled_flow_stops_waiting_at_once() {
        // Closing the browser used to leave the dialog waiting for the whole
        // timeout; the flag must end the wait on the next poll instead.
        let loopback = Loopback::bind().expect("a loopback port is available");
        let flow = OAuthFlow::new();
        let cancel = flow.begin();

        assert!(flow.cancel());
        assert!(cancel.load(Ordering::SeqCst));

        let started = Instant::now();
        let result = loopback.wait("state", Duration::from_secs(30), &cancel);

        assert!(matches!(result, Err(AppError::Cancelled)));
        assert!(started.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn starting_a_second_flow_cancels_the_first() {
        let flow = OAuthFlow::new();
        let first = flow.begin();
        let second = flow.begin();

        assert!(first.load(Ordering::SeqCst));
        assert!(!second.load(Ordering::SeqCst));

        // The first flow finishing late must not cancel the second one.
        flow.finish(&first);
        assert!(!second.load(Ordering::SeqCst));

        assert!(flow.cancel());
        assert!(second.load(Ordering::SeqCst));
    }
}
