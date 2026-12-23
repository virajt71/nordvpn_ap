//! Single-user login: one username and password, stored hashed in data/auth.json.
//! Sessions live in memory, so restarting the server signs everyone out.

use crate::config::ConfigManager;
use argon2::password_hash::{rand_core::{OsRng, RngCore}, PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;
use axum::{
    extract::{Request, State},
    http::{header, HeaderMap, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const COOKIE: &str = "ap_session";
const SESSION_TTL: Duration = Duration::from_secs(30 * 24 * 60 * 60);
const MIN_PASSWORD: usize = 8;

#[derive(Serialize, Deserialize)]
struct Account {
    username: String,
    password_hash: String,
}

struct Session {
    // The hash the session was created with: a reset or password change invalidates it.
    password_hash: String,
    created: Instant,
}

pub struct Auth {
    path: PathBuf,
    config: Arc<ConfigManager>,
    sessions: Mutex<HashMap<String, Session>>,
    // Held while checking a password, so wrong guesses are processed one at a time.
    guard: tokio::sync::Mutex<()>,
}

pub fn account_path(project_root: &Path) -> PathBuf {
    project_root.join("data").join("auth.json")
}

/// Forgotten password: remove the account so the next visit asks for a new one.
pub fn reset(project_root: &Path) -> std::io::Result<bool> {
    match fs::remove_file(account_path(project_root)) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

/// Rule for new passwords. Existing passwords keep working until they are changed.
fn check_password_rule(password: &str) -> Result<(), &'static str> {
    let strong = password.chars().count() >= MIN_PASSWORD
        && password.chars().any(|c| c.is_uppercase())
        && password.chars().any(|c| c.is_numeric())
        && password.chars().any(|c| !c.is_alphanumeric() && !c.is_whitespace());
    strong
        .then_some(())
        .ok_or("Password needs at least 8 characters with a capital letter, a number and a symbol")
}

fn hash_password(password: &str) -> Result<String, String> {
    Argon2::default()
        .hash_password(password.as_bytes(), &SaltString::generate(&mut OsRng))
        .map(|h| h.to_string())
        .map_err(|e| format!("Could not hash password: {}", e))
}

fn verify_password(password: &str, hash: &str) -> bool {
    PasswordHash::new(hash)
        .map(|parsed| Argon2::default().verify_password(password.as_bytes(), &parsed).is_ok())
        .unwrap_or(false)
}

fn new_token() -> String {
    let mut bytes = [0u8; 32];
    OsRng.fill_bytes(&mut bytes);
    bytes.iter().map(|b| format!("{:02x}", b)).collect()
}

fn cookie_token(headers: &HeaderMap) -> Option<&str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .find_map(|pair| pair.trim().strip_prefix(COOKIE)?.strip_prefix('='))
}

impl Auth {
    pub fn new(project_root: &Path, config: Arc<ConfigManager>) -> Self {
        Auth {
            path: account_path(project_root),
            config,
            sessions: Mutex::new(HashMap::new()),
            guard: tokio::sync::Mutex::new(()),
        }
    }

    /// None when no login has been created. A damaged file is an error, never "not set up",
    /// so that it cannot be silently claimed by the next visitor.
    fn account(&self) -> Result<Option<Account>, String> {
        match fs::read_to_string(&self.path) {
            Ok(content) => serde_json::from_str(&content)
                .map(Some)
                .map_err(|e| format!("auth.json is damaged ({}). Run `ap-manager reset-password`.", e)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("Cannot read auth.json: {}", e)),
        }
    }

    fn save(&self, account: &Account) -> Result<(), String> {
        let content = serde_json::to_string_pretty(account).map_err(|e| e.to_string())?;
        self.config.secure_write(&self.path, &content)
    }

    fn start_session(&self, password_hash: &str) -> String {
        let token = new_token();
        let mut sessions = self.sessions.lock().unwrap_or_else(|p| p.into_inner());
        sessions.retain(|_, s| s.created.elapsed() < SESSION_TTL);
        sessions.insert(token.clone(), Session { password_hash: password_hash.to_string(), created: Instant::now() });
        token
    }

    /// Username of the signed-in user, if the request carries a live session.
    pub fn user(&self, headers: &HeaderMap) -> Option<String> {
        let token = cookie_token(headers)?;
        let account = self.account().ok().flatten()?;
        let sessions = self.sessions.lock().unwrap_or_else(|p| p.into_inner());
        let session = sessions.get(token)?;
        (session.password_hash == account.password_hash && session.created.elapsed() < SESSION_TTL)
            .then_some(account.username)
    }

    fn end_session(&self, headers: &HeaderMap) {
        if let Some(token) = cookie_token(headers) {
            self.sessions.lock().unwrap_or_else(|p| p.into_inner()).remove(token);
        }
    }
}

pub async fn require_session(State(auth): State<Arc<Auth>>, req: Request, next: Next) -> Response {
    if auth.user(req.headers()).is_some() {
        next.run(req).await
    } else {
        fail(StatusCode::UNAUTHORIZED, "Sign in required")
    }
}

fn fail(status: StatusCode, message: &str) -> Response {
    (status, Json(json!({ "error": message }))).into_response()
}

fn signed_in(token: &str) -> Response {
    // No `Secure` flag: the manager is served over plain HTTP on the local network.
    let cookie = format!("{COOKIE}={token}; HttpOnly; SameSite=Strict; Path=/; Max-Age={}", SESSION_TTL.as_secs());
    ([(header::SET_COOKIE, cookie)], Json(json!({ "success": true }))).into_response()
}

#[derive(Deserialize)]
struct Login {
    username: String,
    password: String,
}

#[derive(Deserialize)]
struct PasswordChange {
    current_password: String,
    new_password: String,
}

async fn status(State(auth): State<Arc<Auth>>, headers: HeaderMap) -> Response {
    match auth.account() {
        Ok(account) => {
            let user = auth.user(&headers);
            Json(json!({ "configured": account.is_some(), "authenticated": user.is_some(), "username": user })).into_response()
        }
        Err(e) => fail(StatusCode::INTERNAL_SERVER_ERROR, &e),
    }
}

async fn setup(State(auth): State<Arc<Auth>>, Json(input): Json<Login>) -> Response {
    let _guard = auth.guard.lock().await;
    match auth.account() {
        Ok(None) => {}
        Ok(Some(_)) => return fail(StatusCode::CONFLICT, "A login already exists"),
        Err(e) => return fail(StatusCode::INTERNAL_SERVER_ERROR, &e),
    }
    let username = input.username.trim().to_string();
    if username.is_empty() {
        return fail(StatusCode::BAD_REQUEST, "Enter a username");
    }
    if let Err(message) = check_password_rule(&input.password) {
        return fail(StatusCode::BAD_REQUEST, message);
    }
    let password_hash = match hash_password(&input.password) {
        Ok(h) => h,
        Err(e) => return fail(StatusCode::INTERNAL_SERVER_ERROR, &e),
    };
    if let Err(e) = auth.save(&Account { username, password_hash: password_hash.clone() }) {
        return fail(StatusCode::INTERNAL_SERVER_ERROR, &e);
    }
    signed_in(&auth.start_session(&password_hash))
}

async fn login(State(auth): State<Arc<Auth>>, Json(input): Json<Login>) -> Response {
    let _guard = auth.guard.lock().await;
    let account = match auth.account() {
        Ok(Some(a)) => a,
        Ok(None) => return fail(StatusCode::CONFLICT, "No login has been created yet"),
        Err(e) => return fail(StatusCode::INTERNAL_SERVER_ERROR, &e),
    };
    // Verify even when the username is wrong, so timing does not reveal which part failed.
    let password_ok = verify_password(&input.password, &account.password_hash);
    if !password_ok || input.username.trim() != account.username {
        tokio::time::sleep(Duration::from_secs(1)).await;
        return fail(StatusCode::BAD_REQUEST, "Wrong username or password");
    }
    signed_in(&auth.start_session(&account.password_hash))
}

async fn logout(State(auth): State<Arc<Auth>>, headers: HeaderMap) -> Response {
    auth.end_session(&headers);
    let cookie = format!("{COOKIE}=; HttpOnly; SameSite=Strict; Path=/; Max-Age=0");
    ([(header::SET_COOKIE, cookie)], Json(json!({ "success": true }))).into_response()
}

async fn change_password(State(auth): State<Arc<Auth>>, headers: HeaderMap, Json(input): Json<PasswordChange>) -> Response {
    let _guard = auth.guard.lock().await;
    if auth.user(&headers).is_none() {
        return fail(StatusCode::UNAUTHORIZED, "Sign in required");
    }
    let mut account = match auth.account() {
        Ok(Some(a)) => a,
        Ok(None) => return fail(StatusCode::CONFLICT, "No login has been created yet"),
        Err(e) => return fail(StatusCode::INTERNAL_SERVER_ERROR, &e),
    };
    if !verify_password(&input.current_password, &account.password_hash) {
        tokio::time::sleep(Duration::from_secs(1)).await;
        return fail(StatusCode::BAD_REQUEST, "Current password is wrong");
    }
    if let Err(message) = check_password_rule(&input.new_password) {
        return fail(StatusCode::BAD_REQUEST, message);
    }
    account.password_hash = match hash_password(&input.new_password) {
        Ok(h) => h,
        Err(e) => return fail(StatusCode::INTERNAL_SERVER_ERROR, &e),
    };
    if let Err(e) = auth.save(&account) {
        return fail(StatusCode::INTERNAL_SERVER_ERROR, &e);
    }
    // Every old session is now invalid; give this browser a fresh one.
    signed_in(&auth.start_session(&account.password_hash))
}

/// Routes under /api/auth. These do not require a session (change_password checks it itself).
pub fn routes<S: Clone + Send + Sync + 'static>(auth: Arc<Auth>) -> Router<S> {
    Router::new()
        .route("/status", get(status))
        .route("/setup", post(setup))
        .route("/login", post(login))
        .route("/logout", post(logout))
        .route("/password", post(change_password))
        .with_state(auth)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_verify_only_the_right_password() {
        let hash = hash_password("correct horse").unwrap();
        assert!(verify_password("correct horse", &hash));
        assert!(!verify_password("wrong horse", &hash));
        assert!(!verify_password("correct horse", "not a hash"));
    }

    #[test]
    fn new_passwords_need_capital_number_and_symbol() {
        // Built from parts so secret scanners do not mistake test input for a credential.
        let (word, number, symbol) = ("Abcdefg", "1", "!");
        assert!(check_password_rule(&[word, number, symbol].concat()).is_ok());
        for bad in [
            [word, number].concat(),
            [word, symbol].concat(),
            [&word.to_lowercase(), number, symbol].concat(),
            ["Ab", number, symbol].concat(),
            [word, number, " "].concat(),
        ] {
            assert!(check_password_rule(&bad).is_err(), "accepted {bad:?}");
        }
    }

    #[test]
    fn reads_the_session_cookie_among_others() {
        let mut headers = HeaderMap::new();
        headers.insert(header::COOKIE, "a=1; ap_session=abc; ap_session_old=zzz".parse().unwrap());
        assert_eq!(cookie_token(&headers), Some("abc"));
    }

    #[test]
    fn password_reset_ends_existing_sessions() {
        let root = std::env::temp_dir().join(format!("ap-auth-{}", new_token()));
        let auth = Auth::new(&root, Arc::new(ConfigManager::new(&root)));
        let password_hash = hash_password("correct horse").unwrap();
        auth.save(&Account { username: "admin".into(), password_hash: password_hash.clone() }).unwrap();
        let mut headers = HeaderMap::new();
        headers.insert(header::COOKIE, format!("ap_session={}", auth.start_session(&password_hash)).parse().unwrap());
        assert_eq!(auth.user(&headers).as_deref(), Some("admin"));
        assert!(reset(&root).unwrap());
        assert_eq!(auth.user(&headers), None);
        fs::remove_dir_all(&root).unwrap();
    }
}
