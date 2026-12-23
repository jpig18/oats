#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod audio;
mod auth;
mod granola;
mod mcp;
mod recorder;
mod store;
mod whisper;

use anyhow::{anyhow, bail, Context};
use serde::Serialize;
use std::{
    collections::HashSet,
    sync::{Arc, Mutex},
};
use store::{Recording, Settings, State as RecState};
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};
use tauri_plugin_opener::OpenerExt;

/// Errors cross to the web view as readable text.
struct Failure(anyhow::Error);
impl Serialize for Failure {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&format!("{:#}", self.0))
    }
}
impl<E: Into<anyhow::Error>> From<E> for Failure {
    fn from(e: E) -> Self {
        Failure(e.into())
    }
}
type Reply<T> = Result<T, Failure>;

struct App {
    client: mcp::Client,
    settings: Mutex<Settings>,
    active: Mutex<Option<recorder::Active>>,
    /// Set from the moment a start is requested, so two can't overlap.
    starting: tokio::sync::Mutex<()>,
    uploading: Mutex<HashSet<String>>,
    downloading: tokio::sync::Mutex<()>,
    cancel_sign_in: tokio::sync::Notify,
}

type Shared<'a> = State<'a, Arc<App>>;

#[derive(Serialize)]
struct Status {
    signed_in: bool,
    settings: Settings,
    models: Vec<whisper::ModelInfo>,
    /// The recording in progress, if the page was reloaded during one.
    active: Option<Recording>,
}

#[tauri::command]
async fn status(app: Shared<'_>) -> Reply<Status> {
    Ok(Status {
        signed_in: app.client.signed_in().await,
        settings: app.settings.lock().unwrap().clone(),
        models: whisper::MODELS.iter().map(|m| m.info()).collect(),
        active: app.active.lock().unwrap().as_ref().map(|a| a.recording.lock().unwrap().clone()),
    })
}

#[tauri::command]
async fn sign_in(app: Shared<'_>, handle: AppHandle) -> Reply<()> {
    let open = |url: &str| -> anyhow::Result<()> {
        // Lets the end-to-end test play the browser's part.
        #[cfg(debug_assertions)]
        if let Ok(path) = std::env::var("OATS_SIGN_IN_URL_FILE") {
            return Ok(std::fs::write(path, url)?);
        }
        handle.opener().open_url(url, None::<&str>).context("Couldn't open your browser")
    };
    let tokens = tokio::select! {
        result = auth::sign_in(&app.client.http, &app.client.url, open) => result?,
        _ = app.cancel_sign_in.notified() => return Err(anyhow!("Sign-in cancelled").into()),
    };
    app.client.set_tokens(tokens).await?;
    Ok(())
}

#[tauri::command]
fn cancel_sign_in(app: Shared) {
    app.cancel_sign_in.notify_waiters();
}

#[tauri::command]
async fn sign_out(app: Shared<'_>) -> Reply<()> {
    app.client.sign_out().await;
    Ok(())
}

#[tauri::command]
async fn account(app: Shared<'_>) -> Reply<granola::Account> {
    Ok(granola::account(&app.client).await?)
}

#[tauri::command]
async fn meetings(app: Shared<'_>, scope: granola::Scope, query: Option<String>, cursor: Option<String>) -> Reply<granola::MeetingList> {
    let query = query.as_deref().map(str::trim).filter(|q| !q.is_empty());
    Ok(granola::list(&app.client, scope, query, cursor.as_deref()).await?)
}

#[tauri::command]
async fn folders(app: Shared<'_>) -> Reply<Vec<granola::Folder>> {
    Ok(granola::folders(&app.client).await?)
}

#[tauri::command]
async fn ask(app: Shared<'_>, question: String) -> Reply<String> {
    Ok(granola::ask(&app.client, &question).await?)
}

#[tauri::command]
async fn meeting(app: Shared<'_>, id: String) -> Reply<granola::MeetingDetail> {
    Ok(granola::detail(&app.client, &id).await?)
}

#[tauri::command]
async fn transcript(app: Shared<'_>, id: String, offset: u64) -> Reply<granola::TranscriptPage> {
    Ok(granola::transcript(&app.client, &id, offset).await?)
}

#[tauri::command]
fn open_note(handle: AppHandle, url: String) -> Reply<()> {
    let parsed = url::Url::parse(&url)?;
    if parsed.scheme() != "https" || parsed.host_str() != Some("notes.granola.ai") {
        return Err(anyhow!("That isn't a Granola note link").into());
    }
    handle.opener().open_url(parsed.as_str(), None::<&str>)?;
    Ok(())
}

// --- recording -------------------------------------------------------------

#[tauri::command]
async fn start_recording(app: Shared<'_>, handle: AppHandle, title: String) -> Reply<Recording> {
    let _starting = app.starting.lock().await;
    if app.active.lock().unwrap().is_some() {
        return Err(anyhow!("A recording is already running").into());
    }
    let settings = app.settings.lock().unwrap().clone();
    let active = tauri::async_runtime::spawn_blocking(move || {
        let transcriber = whisper::Transcriber::load(whisper::Model::find(&settings.model)?, &settings.language)?;
        recorder::Active::start(title, transcriber, move |event| {
            let _ = handle.emit("recorder", event);
        })
    })
    .await??;
    let recording = active.recording.lock().unwrap().clone();
    *app.active.lock().unwrap() = Some(active);
    Ok(recording)
}

/// Loudness of the microphone and the computer audio.
#[tauri::command]
fn levels(app: Shared) -> Option<[f32; 2]> {
    app.active.lock().unwrap().as_ref().map(|a| a.levels())
}

#[tauri::command]
async fn stop_recording(app: Shared<'_>, title: String, notes: String) -> Reply<Recording> {
    let active = app.active.lock().unwrap().take().context("Nothing is being recorded")?;
    {
        let mut rec = active.recording.lock().unwrap();
        edit(&mut rec, title, notes);
    }
    Ok(tauri::async_runtime::spawn_blocking(move || active.stop()).await??)
}

fn edit(rec: &mut Recording, title: String, notes: String) {
    if !title.trim().is_empty() {
        rec.title = title.trim().chars().take(200).collect();
    }
    rec.notes = notes;
}

#[tauri::command]
fn update_recording(app: Shared, id: String, title: String, notes: String) -> Reply<()> {
    if let Some(active) = app.active.lock().unwrap().as_ref() {
        let mut rec = active.recording.lock().unwrap();
        if rec.id == id {
            edit(&mut rec, title, notes);
            return Ok(rec.save()?);
        }
    }
    // Held while writing, so an upload can't start in between and be overwritten.
    let uploading = app.uploading.lock().unwrap();
    if uploading.contains(&id) {
        return Err(anyhow!("This recording is being sent to Granola").into());
    }
    let mut rec = Recording::load(&id)?;
    edit(&mut rec, title, notes);
    Ok(rec.save()?)
}

/// Recordings that are still only on this computer.
#[tauri::command]
fn pending_recordings() -> Vec<Recording> {
    Recording::all().into_iter().filter(|r| r.state == RecState::Pending).collect()
}

#[tauri::command]
fn delete_recording(app: Shared, id: String) -> Reply<()> {
    let uploading = app.uploading.lock().unwrap();
    if uploading.contains(&id) {
        return Err(anyhow!("This recording is being sent to Granola").into());
    }
    Ok(Recording::delete(&id)?)
}

#[tauri::command]
async fn upload_recording(app: Shared<'_>, id: String) -> Reply<Recording> {
    if !app.uploading.lock().unwrap().insert(id.clone()) {
        return Err(anyhow!("This recording is already being sent").into());
    }
    let result = upload(&app, &id).await;
    app.uploading.lock().unwrap().remove(&id);
    Ok(result?)
}

async fn upload(app: &App, id: &str) -> anyhow::Result<Recording> {
    let mut rec = Recording::load(id)?;
    if rec.state != RecState::Pending {
        bail!("This recording is already in Granola");
    }
    let checkpoint = |rec: &Recording| {
        if let Err(e) = rec.save() {
            log::error!("saving upload progress: {e:#}");
        }
    };
    let result = granola::upload(&app.client, &mut rec, checkpoint).await;
    match &result {
        Ok(()) => {
            rec.state = RecState::Uploaded;
            rec.error = None;
        }
        Err(e) => rec.error = Some(format!("{e:#}")),
    }
    rec.save()?;
    result.map(|()| rec)
}

// --- settings --------------------------------------------------------------

#[tauri::command]
fn save_settings(app: Shared, settings: Settings) -> Reply<()> {
    whisper::Model::find(&settings.model)?;
    if settings.language != "auto" && !(settings.language.len() == 2 && settings.language.is_ascii()) {
        return Err(anyhow!("Unknown language").into());
    }
    store::save_settings(&settings)?;
    *app.settings.lock().unwrap() = settings;
    Ok(())
}

#[tauri::command]
async fn download_model(app: Shared<'_>, handle: AppHandle, id: String) -> Reply<()> {
    let Ok(_guard) = app.downloading.try_lock() else {
        return Err(anyhow!("A download is already running").into());
    };
    let model = whisper::Model::find(&id)?;
    if !model.installed() {
        model.download(&app.client.http, |p| drop(handle.emit("download", p))).await?;
    }
    Ok(())
}

fn tidy_recordings() {
    Recording::recover_interrupted();
    // Granola has these now. Keep a local copy for a week as a safety net.
    let cutoff = chrono::Local::now() - chrono::Duration::days(7);
    for rec in Recording::all() {
        if rec.state == RecState::Uploaded && rec.started_at < cutoff {
            let _ = Recording::delete(&rec.id);
        }
    }
}

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn,rusty_oats=info")).init();
    whisper_rs::install_logging_hooks();

    tauri::Builder::default()
        // First, so a second launch exits before touching the session or recordings.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            tidy_recordings();
            app.manage(Arc::new(App {
                client: mcp::Client::new()?,
                settings: Mutex::new(store::load_settings()),
                active: Mutex::new(None),
                starting: Default::default(),
                uploading: Default::default(),
                downloading: Default::default(),
                cancel_sign_in: Default::default(),
            }));
            #[cfg(debug_assertions)]
            if let Ok(path) = std::env::var("OATS_DEBUG_SCRIPT") {
                let window = app.get_webview_window("main").context("no window")?;
                let script = std::fs::read_to_string(path)?;
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_secs(3));
                    let _ = window.eval(script);
                });
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let recording = window.state::<Arc<App>>().active.lock().unwrap().is_some();
                if recording {
                    api.prevent_close();
                    let _ = window.emit("close-blocked", ());
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            status,
            sign_in,
            cancel_sign_in,
            sign_out,
            account,
            meetings,
            folders,
            ask,
            meeting,
            transcript,
            open_note,
            start_recording,
            levels,
            stop_recording,
            update_recording,
            pending_recordings,
            delete_recording,
            upload_recording,
            save_settings,
            download_model,
        ])
        .run(tauri::generate_context!())
        .expect("couldn't start Oats");
}
