use crate::AuthError;
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

/// Public Xbox/Minecraft title client ID used for Microsoft OAuth2 flows.
/// Can be overridden via `TUFF_MS_CLIENT_ID` if needed.
const DEFAULT_DEVICE_CLIENT_ID: &str = "00000000441cc96b";
const DEFAULT_BROWSER_CLIENT_ID: &str = "00000000402b5328";

const MS_DEVICE_CODE_URL: &str =
    "https://login.microsoftonline.com/consumers/oauth2/v2.0/devicecode";
const MS_TOKEN_URL: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/token";
const XBL_AUTH_URL: &str = "https://user.auth.xboxlive.com/user/authenticate";
const XSTS_AUTH_URL: &str = "https://xsts.auth.xboxlive.com/xsts/authorize";
const MC_LOGIN_XBOX_URL: &str = "https://api.minecraftservices.com/authentication/login_with_xbox";
const MC_PROFILE_URL: &str = "https://api.minecraftservices.com/minecraft/profile";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum AccountSession {
    Offline {
        username: String,
    },
    Microsoft {
        username: String,
        uuid: String,
        access_token: String,
        refresh_token: String,
        skin_url: Option<String>,
        cape_url: Option<String>,
        is_slim: bool,
    },
}

impl AccountSession {
    pub fn username(&self) -> &str {
        match self {
            Self::Offline { username } => username,
            Self::Microsoft { username, .. } => username,
        }
    }

    pub fn is_microsoft(&self) -> bool {
        matches!(self, Self::Microsoft { .. })
    }
}

pub fn random_offline_name() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(12345);
    format!("Player{}", 100 + (nanos % 900))
}

pub fn load_account(path: &Path) -> AccountSession {
    if let Ok(raw) = std::fs::read_to_string(path)
        && let Ok(session) = serde_json::from_str::<AccountSession>(&raw)
    {
        return session;
    }
    AccountSession::Offline {
        username: random_offline_name(),
    }
}

pub fn save_account(path: &Path, session: &AccountSession) -> Result<(), AuthError> {
    let json = serde_json::to_string_pretty(session)?;
    std::fs::write(path, json)?;
    Ok(())
}

#[derive(Debug, Clone)]
pub struct DeviceCodePrompt {
    pub device_code: String,
    pub user_code: String,
    pub verification_uri: String,
    pub interval_secs: u64,
}

#[derive(Deserialize)]
struct DeviceCodeResponse {
    device_code: String,
    user_code: String,
    verification_uri: String,
    #[serde(default = "default_interval")]
    interval: u64,
}

fn default_interval() -> u64 {
    5
}

#[derive(Deserialize)]
struct MsTokenResponse {
    access_token: String,
    refresh_token: Option<String>,
}

#[derive(Deserialize)]
struct MsTokenError {
    error: String,
    error_description: Option<String>,
}

fn ms_client_id() -> String {
    std::env::var("TUFF_MS_CLIENT_ID").unwrap_or_else(|_| DEFAULT_DEVICE_CLIENT_ID.to_string())
}

/// Starts Microsoft Device Code flow for in-menu display.
pub fn start_device_code() -> Result<DeviceCodePrompt, AuthError> {
    let client_id = ms_client_id();
    let mut resp = ureq::post(MS_DEVICE_CODE_URL)
        .send_form([
            ("client_id", client_id.as_str()),
            ("scope", "XboxLive.signin offline_access"),
        ])?;
    let body = resp.body_mut().read_to_string()?;
    let parsed: DeviceCodeResponse = serde_json::from_str(&body)?;
    Ok(DeviceCodePrompt {
        device_code: parsed.device_code,
        user_code: parsed.user_code,
        verification_uri: parsed.verification_uri,
        interval_secs: parsed.interval.max(2),
    })
}

/// Polls Microsoft Device Code once; returns `Err(AuthError::OAuthPending)` while waiting.
pub fn poll_device_code(prompt: &DeviceCodePrompt) -> Result<AccountSession, AuthError> {
    let client_id = ms_client_id();
    let mut resp = ureq::post(MS_TOKEN_URL)
        .config()
        .http_status_as_error(false)
        .build()
        .send_form([
            ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
            ("client_id", client_id.as_str()),
            ("device_code", prompt.device_code.as_str()),
        ])?;

    let status = resp.status().as_u16();
    let body = resp.body_mut().read_to_string()?;
    if status >= 400 {
        if let Ok(err) = serde_json::from_str::<MsTokenError>(&body) {
            return match err.error.as_str() {
                "authorization_pending" | "slow_down" => Err(AuthError::OAuthPending),
                "expired_token" => Err(AuthError::OAuthExpired),
                _ => Err(AuthError::OAuthDenied(
                    err.error_description.unwrap_or(err.error),
                )),
            };
        }
        return Err(AuthError::Http(format!("HTTP {status}: {body}")));
    }

    let token: MsTokenResponse = serde_json::from_str(&body)?;
    complete_xbox_minecraft_login(
        &token.access_token,
        token.refresh_token.unwrap_or_default(),
    )
}

/// Refreshes a saved Microsoft session using its refresh token.
pub fn refresh_microsoft_session(refresh_token: &str) -> Result<AccountSession, AuthError> {
    let client_id = ms_client_id();
    let mut resp = ureq::post(MS_TOKEN_URL).send_form([
        ("grant_type", "refresh_token"),
        ("client_id", client_id.as_str()),
        ("refresh_token", refresh_token),
        ("scope", "XboxLive.signin offline_access"),
    ])?;
    let body = resp.body_mut().read_to_string()?;
    let token: MsTokenResponse = serde_json::from_str(&body)?;
    complete_xbox_minecraft_login(
        &token.access_token,
        token
            .refresh_token
            .unwrap_or_else(|| refresh_token.to_string()),
    )
}

/// Fallback: opens the system browser to Microsoft OAuth and listens on a localhost port.
pub fn login_via_browser_localhost() -> Result<AccountSession, AuthError> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let port = listener.local_addr()?.port();
    let redirect_uri = format!("http://127.0.0.1:{port}/callback");
    let client_id = std::env::var("TUFF_MS_CLIENT_ID")
        .unwrap_or_else(|_| DEFAULT_BROWSER_CLIENT_ID.to_string());

    let auth_url = format!(
        "https://login.live.com/oauth20_authorize.srf?client_id={client_id}&response_type=code&redirect_uri={redirect_uri}&scope=XboxLive.signin%20offline_access"
    );
    open_url_in_browser(&auth_url);

    let (mut stream, _) = listener.accept()?;
    let mut buf = [0u8; 4096];
    let n = stream.read(&mut buf)?;
    let req_str = String::from_utf8_lossy(&buf[..n]);
    let code = extract_query_param(&req_str, "code")
        .ok_or_else(|| AuthError::OAuthDenied("No authorization code received".into()))?;

    let html = "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\n\r\n\
                <html><body><h2>tuff login complete</h2><p>You can close this tab.</p></body></html>";
    let _ = stream.write_all(html.as_bytes());

    let mut resp = ureq::post("https://login.live.com/oauth20_token.srf").send_form([
        ("client_id", client_id.as_str()),
        ("code", code.as_str()),
        ("grant_type", "authorization_code"),
        ("redirect_uri", redirect_uri.as_str()),
    ])?;
    let body = resp.body_mut().read_to_string()?;
    let token: MsTokenResponse = serde_json::from_str(&body)?;
    complete_xbox_minecraft_login(
        &token.access_token,
        token.refresh_token.unwrap_or_default(),
    )
}

fn extract_query_param(http_req: &str, key: &str) -> Option<String> {
    let first_line = http_req.lines().next()?;
    let path = first_line.split_whitespace().nth(1)?;
    let query = path.split('?').nth(1)?;
    for pair in query.split('&') {
        let mut kv = pair.splitn(2, '=');
        if kv.next() == Some(key) {
            return kv.next().map(|v| v.to_string());
        }
    }
    None
}

fn open_url_in_browser(url: &str) {
    #[cfg(target_os = "linux")]
    let _ = std::process::Command::new("xdg-open").arg(url).spawn();
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(url).spawn();
    #[cfg(target_os = "windows")]
    let _ = std::process::Command::new("cmd")
        .args(["/C", "start", "", url])
        .spawn();
}

#[derive(Serialize)]
struct XblRequest<'a> {
    #[serde(rename = "Properties")]
    properties: XblProperties<'a>,
    #[serde(rename = "RelyingParty")]
    relying_party: &'a str,
    #[serde(rename = "TokenType")]
    token_type: &'a str,
}

#[derive(Serialize)]
struct XblProperties<'a> {
    #[serde(rename = "AuthMethod")]
    auth_method: &'a str,
    #[serde(rename = "SiteName")]
    site_name: &'a str,
    #[serde(rename = "RpsTicket")]
    rps_ticket: String,
}

#[derive(Serialize)]
struct XstsRequest<'a> {
    #[serde(rename = "Properties")]
    properties: XstsProperties<'a>,
    #[serde(rename = "RelyingParty")]
    relying_party: &'a str,
    #[serde(rename = "TokenType")]
    token_type: &'a str,
}

#[derive(Serialize)]
struct XstsProperties<'a> {
    #[serde(rename = "SandboxId")]
    sandbox_id: &'a str,
    #[serde(rename = "UserTokens")]
    user_tokens: Vec<&'a str>,
}

#[derive(Deserialize)]
struct XboxTokenResponse {
    #[serde(rename = "Token")]
    token: String,
    #[serde(rename = "DisplayClaims")]
    display_claims: XboxDisplayClaims,
}

#[derive(Deserialize)]
struct XboxDisplayClaims {
    xui: Vec<XboxUhs>,
}

#[derive(Deserialize)]
struct XboxUhs {
    uhs: String,
}

#[derive(Serialize)]
struct McXboxLoginRequest {
    #[serde(rename = "identityToken")]
    identity_token: String,
}

#[derive(Deserialize)]
struct McXboxLoginResponse {
    access_token: String,
}

#[derive(Deserialize)]
struct McProfileResponse {
    id: String,
    name: String,
    #[serde(default)]
    skins: Vec<McSkin>,
    #[serde(default)]
    capes: Vec<McCape>,
}

#[derive(Deserialize)]
struct McSkin {
    state: String,
    url: String,
    variant: Option<String>,
}

#[derive(Deserialize)]
struct McCape {
    state: String,
    url: String,
}

fn complete_xbox_minecraft_login(
    ms_access_token: &str,
    ms_refresh_token: String,
) -> Result<AccountSession, AuthError> {
    let xbl_req = XblRequest {
        properties: XblProperties {
            auth_method: "RPS",
            site_name: "user.auth.xboxlive.com",
            rps_ticket: format!("d={ms_access_token}"),
        },
        relying_party: "http://auth.xboxlive.com",
        token_type: "JWT",
    };
    let xbl_body = ureq::post(XBL_AUTH_URL)
        .header("Accept", "application/json")
        .header("Content-Type", "application/json")
        .send(serde_json::to_string(&xbl_req)?)?
        .body_mut()
        .read_to_string()?;
    let xbl_resp: XboxTokenResponse = serde_json::from_str(&xbl_body)?;

    let xsts_req = XstsRequest {
        properties: XstsProperties {
            sandbox_id: "RETAIL",
            user_tokens: vec![&xbl_resp.token],
        },
        relying_party: "rp://api.minecraftservices.com/",
        token_type: "JWT",
    };
    let xsts_body = ureq::post(XSTS_AUTH_URL)
        .header("Accept", "application/json")
        .header("Content-Type", "application/json")
        .send(serde_json::to_string(&xsts_req)?)?
        .body_mut()
        .read_to_string()?;
    let xsts_resp: XboxTokenResponse = serde_json::from_str(&xsts_body)?;

    let uhs = xsts_resp
        .display_claims
        .xui
        .first()
        .map(|u| u.uhs.as_str())
        .ok_or_else(|| AuthError::InvalidState("Missing Xbox userhash".into()))?;

    let mc_login_req = McXboxLoginRequest {
        identity_token: format!("XBL3.0 x={uhs};{}", xsts_resp.token),
    };
    let mut mc_resp = ureq::post(MC_LOGIN_XBOX_URL)
        .header("Content-Type", "application/json")
        .config()
        .http_status_as_error(false)
        .build()
        .send(serde_json::to_string(&mc_login_req)?)?;
    if mc_resp.status().as_u16() == 403 {
        return Err(AuthError::ClientIdRestricted);
    }
    if mc_resp.status().as_u16() >= 400 {
        let body = mc_resp.body_mut().read_to_string()?;
        return Err(AuthError::Http(format!(
            "Minecraft login failed ({}): {body}",
            mc_resp.status()
        )));
    }
    let mc_token_body = mc_resp.body_mut().read_to_string()?;
    let mc_token: McXboxLoginResponse = serde_json::from_str(&mc_token_body)?;

    let profile_body = ureq::get(MC_PROFILE_URL)
        .header("Authorization", &format!("Bearer {}", mc_token.access_token))
        .call()?
        .body_mut()
        .read_to_string()?;
    let profile: McProfileResponse = serde_json::from_str(&profile_body)?;

    let active_skin = profile
        .skins
        .iter()
        .find(|s| s.state.eq_ignore_ascii_case("ACTIVE"))
        .or_else(|| profile.skins.first());

    let skin_url = active_skin.map(|s| s.url.clone());
    let is_slim = active_skin
        .and_then(|s| s.variant.as_deref())
        .map(|v| v.eq_ignore_ascii_case("SLIM"))
        .unwrap_or(false);

    let cape_url = profile
        .capes
        .iter()
        .find(|c| c.state.eq_ignore_ascii_case("ACTIVE"))
        .map(|c| c.url.clone());

    Ok(AccountSession::Microsoft {
        username: profile.name,
        uuid: profile.id,
        access_token: mc_token.access_token,
        refresh_token: ms_refresh_token,
        skin_url,
        cape_url,
        is_slim,
    })
}

/// Downloads raw PNG bytes for a skin or cape URL.
pub fn download_texture_png(url: &str) -> Result<Vec<u8>, AuthError> {
    let mut resp = ureq::get(url).call()?;
    let bytes = resp
        .body_mut()
        .with_config()
        .limit(4 * 1024 * 1024)
        .read_to_vec()?;
    Ok(bytes)
}
