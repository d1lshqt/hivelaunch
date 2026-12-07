// No console window in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod accounts_store;
mod journal;
mod launch_target;
mod launcher;
mod multi_instance;
mod process_monitor;
mod roblox_api;
mod secrets;
#[cfg(windows)]
mod win;

use accounts_store::{AccountView, AccountsStore};
use launch_target::LaunchTarget;
use launcher::{HandlerInfo, Instance, LaunchState};
use multi_instance::{GuardReport, InstanceGuard, RobloxGuard};
use process_monitor::PLAYER_EXE;
use roblox_api::ApiError;
use secrets::Secret;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;
use tauri::{AppHandle, Emitter, State};
use zeroize::Zeroize;

const VERSION: &str = env!("CARGO_PKG_VERSION");

struct AppState {
    guard: Mutex<RobloxGuard>,
    store: Mutex<AccountsStore>,
    launch: Mutex<LaunchState>,
    http: reqwest::Client,
    cancel: AtomicBool,
    data_dir: PathBuf,
}

/// Panics abort the process (see Cargo.toml), so a poisoned lock cannot happen in
/// release; in tests we still prefer the data over a second panic.
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

// ---------- status ----------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct StatusView {
    version: &'static str,
    guard: GuardReport,
    handler: HandlerInfo,
    free_ram_mb: Option<u64>,
    total_ram_mb: Option<u64>,
    max_instances: usize,
    data_dir: String,
}

#[tauri::command]
fn get_status(state: State<'_, AppState>) -> StatusView {
    let mem = process_monitor::memory();
    StatusView {
        version: VERSION,
        guard: lock(&state.guard).report(),
        handler: launcher::detect_handler(),
        free_ram_mb: mem.map(|m| m.0 / 1_048_576),
        total_ram_mb: mem.map(|m| m.1 / 1_048_576),
        max_instances: launcher::DEFAULT_MAX_INSTANCES,
        data_dir: state.data_dir.display().to_string(),
    }
}

#[tauri::command]
fn guard_retry(state: State<'_, AppState>) -> GuardReport {
    let r = lock(&state.guard).acquire();
    journal::info(format!("Повторный захват многооконности: {}", describe_guard(&r)));
    r
}

fn describe_guard(r: &GuardReport) -> String {
    let parts: Vec<String> = r.names.iter().map(|n| format!("{}={:?}", n.name, n.state)).collect();
    format!("ready={} [{}]", r.ready, parts.join(", "))
}

// ---------- accounts ----------

#[tauri::command]
fn list_accounts(state: State<'_, AppState>) -> Vec<AccountView> {
    lock(&state.store).list()
}

/// The cookie arrives once, is wrapped in `Secret` right away and the IPC copy is wiped.
#[tauri::command]
async fn import_cookie(state: State<'_, AppState>, cookie: String) -> Result<AccountView, String> {
    let mut cookie = cookie;
    let normalized = secrets::normalize_cookie(&cookie);
    cookie.zeroize();
    let secret = match normalized {
        Some(c) => Secret::new(c),
        None => {
            return Err("Это не похоже на cookie .ROBLOSECURITY. Скопируйте значение целиком: оно начинается с _|WARNING.".into())
        }
    };
    let http = state.http.clone();
    let user = roblox_api::authenticated_user(&http, &secret).await.map_err(|e| e.user_message())?;
    let avatar = roblox_api::avatar_url(&http, user.id).await;
    let result = lock(&state.store).upsert(user.id, user.name.clone(), user.display_name.clone(), avatar, &secret);
    let view = result?;
    journal::info(format!("Аккаунт добавлен: {} (id {})", user.name, user.id));
    Ok(view)
}

/// Re-validates a stored cookie and refreshes the avatar.
#[tauri::command]
async fn check_account(state: State<'_, AppState>, user_id: u64) -> Result<AccountView, String> {
    let cookie = lock(&state.store).cookie(user_id)?;
    let http = state.http.clone();
    let user = match roblox_api::authenticated_user(&http, &cookie).await {
        Ok(u) => u,
        Err(e) => {
            journal::warn(format!("Проверка аккаунта {}: {:?}", user_id, e));
            return Err(e.user_message());
        }
    };
    drop(cookie);
    if user.id != user_id {
        return Err("Cookie принадлежит другому аккаунту. Удалите и добавьте его заново.".into());
    }
    let avatar = roblox_api::avatar_url(&http, user_id).await;
    let mut store = lock(&state.store);
    store.set_avatar(user_id, avatar)?;
    let view = store.list().into_iter().find(|a| a.user_id == user_id).ok_or("Аккаунт не найден")?;
    Ok(view)
}

#[tauri::command]
fn remove_account(state: State<'_, AppState>, user_id: u64) -> Result<(), String> {
    {
        let ls = lock(&state.launch);
        if ls.running.contains_key(&user_id) || ls.launching.contains(&user_id) {
            return Err("Сначала закройте клиент этого аккаунта".into());
        }
    }
    lock(&state.store).remove(user_id)?;
    journal::info(format!("Аккаунт удалён: id {}", user_id));
    Ok(())
}

// ---------- launch queue ----------

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LaunchRequest {
    user_ids: Vec<u64>,
    target: String,
    job_id: Option<String>,
    delay_secs: u64,
}

#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
struct LaunchSummary {
    launched: u32,
    failed: u32,
    skipped: u32,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Progress {
    user_id: u64,
    name: String,
    index: usize,
    total: usize,
    step: &'static str,
    message: String,
    pid: Option<u32>,
}

struct Ctx<'a> {
    app: &'a AppHandle,
    user_id: u64,
    name: String,
    index: usize,
    total: usize,
}

impl Ctx<'_> {
    fn emit(&self, step: &'static str, message: impl Into<String>, pid: Option<u32>) {
        let p = Progress {
            user_id: self.user_id,
            name: self.name.clone(),
            index: self.index,
            total: self.total,
            step,
            message: message.into(),
            pid,
        };
        let _ = self.app.emit("launch-progress", p);
    }
}

#[tauri::command]
async fn launch_accounts(app: AppHandle, state: State<'_, AppState>, req: LaunchRequest) -> Result<LaunchSummary, String> {
    let st = state.inner();
    if !lock(&st.guard).report().ready {
        return Err("Многооконность не активна: закройте все окна Roblox и нажмите «Повторить» в блоке 01.".into());
    }
    let target = launch_target::parse_target(&req.target, req.job_id.as_deref())?;
    if !launcher::detect_handler().found {
        return Err("Roblox не установлен: в Windows не зарегистрирована ссылка roblox-player. Установите Roblox с roblox.com/download.".into());
    }
    let ids = launcher::dedupe(&req.user_ids);
    if ids.is_empty() {
        return Err("Выберите хотя бы один аккаунт".into());
    }
    {
        let mut ls = lock(&st.launch);
        ls.prune(process_monitor::is_alive);
        ls.reserve(&ids, launcher::DEFAULT_MAX_INSTANCES)?;
    }
    st.cancel.store(false, Ordering::SeqCst);
    let delay = req.delay_secs.min(120);
    let total = ids.len();
    journal::info(format!("Очередь: {} акк., цель {}, задержка {} с", total, target.describe(), delay));
    let mut summary = LaunchSummary::default();

    for (index, &user_id) in ids.iter().enumerate() {
        let name = lock(&st.store).get(user_id).map(|a| a.name.clone()).unwrap_or_else(|| user_id.to_string());
        let ctx = Ctx { app: &app, user_id, name, index, total };

        let mut cancelled = st.cancel.load(Ordering::SeqCst);
        if !cancelled && index > 0 && delay > 0 {
            ctx.emit("waiting", format!("Пауза {} с перед запуском", delay), None);
            for _ in 0..delay * 4 {
                if st.cancel.load(Ordering::SeqCst) {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
            cancelled = st.cancel.load(Ordering::SeqCst);
        }
        if cancelled {
            lock(&st.launch).launching.remove(&user_id);
            ctx.emit("skipped", "Отменено", None);
            summary.skipped += 1;
            continue;
        }

        let result = launch_one(&ctx, st, &target).await;
        {
            let mut ls = lock(&st.launch);
            ls.launching.remove(&user_id);
            if let Ok(pid) = result {
                let now = journal::now_ms();
                ls.running.insert(user_id, Instance { user_id, name: ctx.name.clone(), pid, started_at_ms: now });
                ls.last_launch_ms = now;
            }
        }
        match result {
            Ok(pid) => {
                journal::info(format!("{}: клиент запущен, PID {}", ctx.name, pid));
                ctx.emit("running", format!("Запущен, PID {}", pid), Some(pid));
                summary.launched += 1;
            }
            Err(msg) => {
                journal::error(format!("{}: {}", ctx.name, msg));
                ctx.emit("failed", msg, None);
                summary.failed += 1;
            }
        }
    }
    journal::info(format!("Очередь завершена: запущено {}, ошибок {}, отменено {}", summary.launched, summary.failed, summary.skipped));
    Ok(summary)
}

async fn launch_one(ctx: &Ctx<'_>, st: &AppState, target: &LaunchTarget) -> Result<u32, String> {
    if let Some((avail, _)) = process_monitor::memory() {
        let mb = avail / 1_048_576;
        if mb < launcher::LOW_RAM_BLOCK_MB {
            return Err(format!("Свободно только {} МБ памяти. Закройте лишние программы или клиенты Roblox.", mb));
        }
        if mb < launcher::LOW_RAM_WARN_MB {
            ctx.emit("warning", format!("Мало свободной памяти: {} МБ. Клиент может тормозить.", mb), None);
        }
    }

    ctx.emit("ticket", "Получаю тикет входа", None);
    let cookie = lock(&st.store).cookie(ctx.user_id)?;

    let target = match target {
        LaunchTarget::ShareLink { code } => {
            let (place_id, link_code) =
                roblox_api::resolve_share_link(&st.http, &cookie, code).await.map_err(|e| e.user_message())?;
            LaunchTarget::PrivateServer { place_id, link_code }
        }
        other => other.clone(),
    };

    let mut attempt = 0usize;
    let ticket = loop {
        match roblox_api::auth_ticket(&st.http, &cookie).await {
            Ok(t) => break t,
            Err(ApiError::RateLimited { retry_after_secs }) if attempt < 3 => {
                let wait = retry_after_secs.max([15u64, 30, 60][attempt]);
                ctx.emit("ratelimit", format!("Roblox просит подождать (429). Повтор через {} с", wait), None);
                tokio::time::sleep(Duration::from_secs(wait)).await;
                attempt += 1;
            }
            Err(e) => return Err(e.user_message()),
        }
    };
    drop(cookie);

    let tracker = launch_target::new_browser_tracker_id();
    let join = launch_target::new_join_attempt_id();
    let launcher_url = launch_target::place_launcher_url(&target, tracker, &join);
    let uri = Secret::new(launch_target::player_uri(ticket.expose(), &launcher_url, tracker, journal::now_ms(), "ru_ru"));
    drop(ticket);

    let before = process_monitor::pids_by_name(PLAYER_EXE);
    ctx.emit("starting", "Открываю Roblox", None);
    launcher::open_uri(&uri)?;
    drop(uri);

    ctx.emit("process", format!("Жду процесс {} (до {} с)", PLAYER_EXE, launcher::PID_WAIT_SECS), None);
    let bound = lock(&st.launch).bound_pids();
    let deadline = journal::now_ms() + launcher::PID_WAIT_SECS * 1000;
    loop {
        tokio::time::sleep(Duration::from_millis(500)).await;
        let now = process_monitor::pids_by_name(PLAYER_EXE);
        if let Some(pid) = process_monitor::pick_new_pid(&before, &now, &bound) {
            return Ok(pid);
        }
        if journal::now_ms() > deadline {
            return Err(format!(
                "Клиент Roblox не появился за {} с. Если открылось окно обновления, дождитесь его и повторите запуск.",
                launcher::PID_WAIT_SECS
            ));
        }
    }
}

#[tauri::command]
fn cancel_launch(state: State<'_, AppState>) {
    state.cancel.store(true, Ordering::SeqCst);
    journal::info("Очередь отменена пользователем");
}

// ---------- instances ----------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct InstanceView {
    user_id: u64,
    name: String,
    pid: u32,
    uptime_secs: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct InstancesView {
    items: Vec<InstanceView>,
    launching: Vec<u64>,
    /// Clients that exited since the last poll, with a hint when it looks like Roblox
    /// closed an older client because a new one started (mutex trick no longer works).
    events: Vec<String>,
}

#[tauri::command]
fn list_instances(state: State<'_, AppState>) -> InstancesView {
    let mut ls = lock(&state.launch);
    let now = journal::now_ms();
    let gone = ls.prune(process_monitor::is_alive);
    let mut events = Vec::new();
    for g in gone {
        let closed_right_after_next_launch =
            g.started_at_ms < ls.last_launch_ms && now.saturating_sub(ls.last_launch_ms) < 20_000;
        let msg = if closed_right_after_next_launch {
            let m = format!(
                "{} (PID {}) закрылся сразу после запуска следующего аккаунта. Похоже, Roblox изменил защиту от нескольких окон.",
                g.name, g.pid
            );
            journal::warn(&m);
            m
        } else {
            let m = format!("{} (PID {}) закрыт, работал {} с", g.name, g.pid, now.saturating_sub(g.started_at_ms) / 1000);
            journal::info(&m);
            m
        };
        events.push(msg);
    }
    let mut items: Vec<InstanceView> = ls
        .running
        .values()
        .map(|i| InstanceView {
            user_id: i.user_id,
            name: i.name.clone(),
            pid: i.pid,
            uptime_secs: now.saturating_sub(i.started_at_ms) / 1000,
        })
        .collect();
    items.sort_by_key(|i| i.pid);
    let launching = ls.launching.iter().copied().collect();
    InstancesView { items, launching, events }
}

#[tauri::command]
fn close_instance(state: State<'_, AppState>, user_id: u64) -> Result<(), String> {
    let pid = lock(&state.launch).running.get(&user_id).map(|i| i.pid).ok_or("Этот аккаунт сейчас не запущен")?;
    process_monitor::terminate(pid)?;
    lock(&state.launch).running.remove(&user_id);
    journal::info(format!("Клиент PID {} закрыт из лаунчера", pid));
    Ok(())
}

// ---------- journal ----------

#[tauri::command]
fn read_journal() -> Vec<String> {
    journal::recent()
}

#[tauri::command]
fn open_data_dir(state: State<'_, AppState>) -> Result<(), String> {
    #[cfg(windows)]
    {
        let w = win::wide(&state.data_dir.display().to_string());
        if win::shell_open(&w) {
            return Ok(());
        }
    }
    Err(format!("Откройте папку вручную: {}", state.data_dir.display()))
}

fn main() {
    let data_dir = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("Hivelaunch");
    journal::init(&data_dir.join("logs"));
    journal::info(format!("Hivelaunch {} запущен", VERSION));

    // Must happen before any Roblox client starts, so it is the first real work we do.
    let mut guard = RobloxGuard::new(multi_instance::DEFAULT_NAMES);
    let report = guard.acquire();
    journal::info(format!("Многооконность: {}", describe_guard(&report)));
    let handler = launcher::detect_handler();
    journal::info(format!("Обработчик roblox-player: {} ({})", handler.kind, handler.command.as_deref().unwrap_or("нет")));

    let (store, warning) = AccountsStore::load(&data_dir.join("vault.json"));
    if let Some(w) = warning {
        journal::warn(w);
    }

    tauri::Builder::default()
        .manage(AppState {
            guard: Mutex::new(guard),
            store: Mutex::new(store),
            launch: Mutex::new(LaunchState::default()),
            http: roblox_api::client(),
            cancel: AtomicBool::new(false),
            data_dir,
        })
        .invoke_handler(tauri::generate_handler![
            get_status,
            guard_retry,
            list_accounts,
            import_cookie,
            check_account,
            remove_account,
            launch_accounts,
            cancel_launch,
            list_instances,
            close_instance,
            read_journal,
            open_data_dir
        ])
        .run(tauri::generate_context!())
        .expect("Hivelaunch failed to start");
}
