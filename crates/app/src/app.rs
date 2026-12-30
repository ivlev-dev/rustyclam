use crate::format::file_name;
use crate::i18n::{Strings, format as fmt, strings};
use crate::picker::{PickerPurpose, PickerState, home_dir};
use crate::theme::Theme;
use crate::widgets::ToastKind;
use async_channel::unbounded;
use chrono::{DateTime, Utc};
use gpui::{Context, Render, SharedString, Window, prelude::*};
use rustyclam_core::{
    AppPaths, AppSettings, DesktopNotifier, Detection, EngineInfo, HistoryStore, Language,
    Notifier, Quarantine, QuarantineEntry, ScanConfig, ScanEvent, ScanReport, ScanStatus,
    SettingsStore, ThemeMode, UpdateProgress, UpdateStage, default_database_path, new_scan_id,
    quick_scan_targets,
};
use rustyclam_daemon::client as daemon_client;
use rustyclam_daemon::protocol::{
    DaemonConfig, EngineStatusWire, RealtimeEvent, Request, ServerMessage,
};
use std::io::{BufReader, Read};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Screen {
    Overview,
    Scan,
    Quarantine,
    History,
    Settings,
}

impl Screen {
    pub const ALL: [Screen; 5] = [
        Screen::Overview,
        Screen::Scan,
        Screen::Quarantine,
        Screen::History,
        Screen::Settings,
    ];
}

#[derive(Clone)]
pub enum EngineState {
    Loading { percent: Option<u8> },
    Ready(EngineInfo),
    Unavailable(String),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ScanScope {
    Quick,
    Custom,
}

pub struct ScanRunning {
    pub total: u64,
    pub done: u64,
    pub current: PathBuf,
    pub bytes: u64,
    pub detections: Vec<Detection>,
    pub errors: u64,
    pub started_at: Instant,
}

pub enum ScanRuntime {
    Idle,
    Preparing { targets: Vec<PathBuf> },
    Running(ScanRunning),
    Finished(ScanReport),
    Failed(String),
}

impl ScanRuntime {
    pub fn is_scanning(&self) -> bool {
        matches!(self, ScanRuntime::Preparing { .. } | ScanRuntime::Running(_))
    }
}

#[derive(Clone)]
pub struct UpdateRunning {
    pub stage: UpdateStage,
    pub message: String,
}

pub enum UpdateState {
    Idle,
    Running(UpdateRunning),
}

#[derive(Clone)]
pub enum EventKind {
    ScanClean,
    ScanThreats { count: usize },
    ScanCancelled,
    ScanFailed,
    UpdateUpdated,
    UpdateUpToDate,
    UpdateFailed,
    Quarantined { name: String },
    Restored { name: String },
    Deleted { name: String },
    RealtimeQuarantined { name: String },
    RealtimeFailed { name: String },
}

#[derive(Clone)]
pub struct EventItem {
    pub at: DateTime<Utc>,
    pub kind: EventKind,
}

#[derive(Clone)]
pub enum ConfirmAction {
    Quarantine {
        path: PathBuf,
        signature: String,
        file_name: String,
    },
    QuarantineAll {
        detections: Vec<Detection>,
    },
    Restore {
        id: String,
        file_name: String,
    },
    Delete {
        id: String,
        file_name: String,
    },
    ClearHistory,
}

#[derive(Clone)]
pub struct ConfirmDialog {
    pub action: ConfirmAction,
    pub title: String,
    pub body: String,
    pub confirm_label: String,
    pub danger: bool,
}

#[derive(Clone)]
pub struct ToastItem {
    pub id: u64,
    pub text: String,
    pub kind: ToastKind,
}

enum BackgroundAction {
    Quarantine {
        path: PathBuf,
        signature: String,
        file_name: String,
    },
    QuarantineAll {
        detections: Vec<Detection>,
    },
    Restore {
        id: String,
        file_name: String,
    },
    Delete {
        id: String,
        file_name: String,
    },
}

enum BackgroundOutcome {
    Quarantine {
        path: PathBuf,
        signature: String,
        file_name: String,
        result: Result<(), String>,
    },
    QuarantineAll {
        results: Vec<(PathBuf, String, String, Result<(), String>)>,
    },
    Restore {
        file_name: String,
        result: Result<PathBuf, String>,
    },
    Delete {
        file_name: String,
        result: Result<(), String>,
    },
}

enum ScanMessage {
    Event(ScanEvent),
    Failed(String),
}

enum UpdateMessage {
    Progress(UpdateProgress),
    Finished(Result<rustyclam_core::UpdateOutcome, String>),
}

enum DaemonInbound {
    Message(ServerMessage),
    Disconnected(String),
}

enum UiSignal {
    Activate,
    QuickScan,
}

pub struct RustyClamApp {
    pub(crate) settings_store: SettingsStore,
    pub(crate) settings: AppSettings,
    pub(crate) history_store: HistoryStore,
    pub(crate) quarantine: Quarantine,
    pub(crate) screen: Screen,
    pub(crate) engine: EngineState,
    pub(crate) quarantine_entries: Vec<QuarantineEntry>,
    pub(crate) history: Vec<ScanReport>,
    pub(crate) scan_scope: ScanScope,
    pub(crate) custom_paths: Vec<PathBuf>,
    pub(crate) scan: ScanRuntime,
    pub(crate) update: UpdateState,
    pub(crate) events: Vec<EventItem>,
    pub(crate) toasts: Vec<ToastItem>,
    pub(crate) next_toast_id: u64,
    pub(crate) confirm: Option<ConfirmDialog>,
    pub(crate) picker: Option<PickerState>,
    pub(crate) hovered: Option<SharedString>,
    socket_path: PathBuf,
    daemon_program: PathBuf,
    current_scan_id: Option<String>,
    auto_scan_pending: bool,
    auto_scan_target: Option<PathBuf>,
    pending_quick_scan: bool,
}

impl RustyClamApp {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let paths = AppPaths::discover().unwrap_or_else(|_| {
            AppPaths::with_root(home_dir().join(".rustyclam"))
        });
        let _ = paths.ensure_dirs();
        let settings_store = SettingsStore::new(paths.settings_file());
        let settings = settings_store.load().unwrap_or_default();
        let history_store = HistoryStore::new(paths.history_file());
        let history = history_store.load().unwrap_or_default();
        let quarantine = Quarantine::new(paths.quarantine_dir());
        let quarantine_entries = quarantine.list().unwrap_or_default();
        let events: Vec<EventItem> = history
            .iter()
            .take(8)
            .map(|report| EventItem {
                at: report.finished_at,
                kind: event_kind_from_report(report),
            })
            .collect();
        let socket_path = paths.socket_path();
        let daemon_program = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("rustyclam"));

        let mut app = RustyClamApp {
            settings_store,
            settings,
            history_store,
            quarantine,
            screen: Screen::Overview,
            engine: EngineState::Loading { percent: None },
            quarantine_entries,
            history,
            scan_scope: ScanScope::Quick,
            custom_paths: Vec::new(),
            scan: ScanRuntime::Idle,
            update: UpdateState::Idle,
            events,
            toasts: Vec::new(),
            next_toast_id: 1,
            confirm: None,
            picker: None,
            hovered: None,
            socket_path,
            daemon_program,
            current_scan_id: None,
            auto_scan_pending: std::env::var("RUSTYCLAM_AUTO_SCAN").ok().as_deref() == Some("quick"),
            auto_scan_target: std::env::var_os("RUSTYCLAM_AUTO_TARGET").map(PathBuf::from),
            pending_quick_scan: false,
        };
        app.sync_autostart();
        app.connect_to_daemon(cx);
        app.apply_debug_env(cx);
        app
    }

    pub fn start_single_instance(&mut self, window: &mut Window, cx: &mut Context<Self>, socket_path: PathBuf) {
        let _ = std::fs::remove_file(&socket_path);
        let listener = match UnixListener::bind(&socket_path) {
            Ok(listener) => listener,
            Err(_) => return,
        };
        let _ = std::fs::set_permissions(&socket_path, std::fs::Permissions::from_mode(0o600));
        let (tx, rx) = unbounded::<UiSignal>();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else {
                    continue;
                };
                let mut buffer = [0u8; 64];
                let count = stream.read(&mut buffer).unwrap_or(0);
                let command = String::from_utf8_lossy(&buffer[..count]);
                let signal = if command.contains("scan-quick") {
                    UiSignal::QuickScan
                } else {
                    UiSignal::Activate
                };
                if tx.try_send(signal).is_err() {
                    break;
                }
            }
        });
        cx.spawn_in(window, async move |this, cx| {
            while let Ok(signal) = rx.recv().await {
                let _ = this.update_in(cx, |app, window, cx| {
                    window.activate_window();
                    cx.activate(true);
                    if matches!(signal, UiSignal::QuickScan) {
                        if app.engine_ready() && !app.is_scanning() {
                            app.start_quick_scan(cx);
                        } else if !app.engine_ready() {
                            app.pending_quick_scan = true;
                        }
                    }
                });
            }
        })
        .detach();
    }

    pub fn set_hovered(&mut self, id: SharedString, hovered: bool, cx: &mut Context<Self>) {
        let changed = if hovered {
            if self.hovered.as_ref() != Some(&id) {
                self.hovered = Some(id);
                true
            } else {
                false
            }
        } else if self.hovered.as_ref() == Some(&id) {
            self.hovered = None;
            true
        } else {
            false
        };
        if changed {
            cx.notify();
        }
    }

    pub fn is_hovered(&self, id: &str) -> bool {
        self.hovered.as_deref() == Some(id)
    }

    fn sync_autostart(&self) {
        let _ = rustyclam_daemon::autostart::set_enabled(
            &self.daemon_program,
            "--daemon",
            self.settings.autostart,
        );
    }

    fn connect_to_daemon(&mut self, cx: &mut Context<Self>) {
        let socket_path = self.socket_path.clone();
        let program = self.daemon_program.clone();
        let (tx, rx) = unbounded::<DaemonInbound>();
        std::thread::spawn(move || {
            let mut announced_error = false;
            loop {
                if let Err(error) = daemon_client::ensure_running(&socket_path, &program, Some("--daemon")) {
                    if !announced_error {
                        announced_error = true;
                        let _ = tx.try_send(DaemonInbound::Disconnected(error.to_string()));
                    }
                    std::thread::sleep(Duration::from_millis(400));
                    continue;
                }
                let Ok(stream) = daemon_client::connect(&socket_path) else {
                    std::thread::sleep(Duration::from_millis(120));
                    continue;
                };
                let Ok(mut writer) = stream.try_clone() else {
                    std::thread::sleep(Duration::from_millis(120));
                    continue;
                };
                if daemon_client::send_request(&mut writer, &Request::Subscribe).is_err() {
                    std::thread::sleep(Duration::from_millis(120));
                    continue;
                }
                announced_error = false;
                let mut reader = BufReader::new(stream);
                loop {
                    match daemon_client::read_message(&mut reader) {
                        Ok(Some(message)) => {
                            if tx.try_send(DaemonInbound::Message(message)).is_err() {
                                return;
                            }
                        }
                        Ok(None) => break,
                        Err(_) => break,
                    }
                }
                std::thread::sleep(Duration::from_millis(150));
            }
        });
        cx.spawn(async move |this, cx| {
            while let Ok(inbound) = rx.recv().await {
                let alive = this.update(cx, |app, cx| {
                    app.handle_daemon_inbound(inbound, cx);
                    cx.notify();
                });
                if alive.is_err() {
                    break;
                }
            }
        })
        .detach();
        cx.notify();
    }

    fn handle_daemon_inbound(&mut self, inbound: DaemonInbound, cx: &mut Context<Self>) {
        match inbound {
            DaemonInbound::Message(ServerMessage::Engine { status }) => {
                let ready = matches!(status, EngineStatusWire::Ready { .. });
                self.engine = match status {
                    EngineStatusWire::Loading { percent } => EngineState::Loading { percent },
                    EngineStatusWire::Ready { info } => EngineState::Ready(info),
                    EngineStatusWire::Unavailable { message } => EngineState::Unavailable(message),
                };
                if ready && self.auto_scan_pending {
                    self.auto_scan_pending = false;
                    match self.auto_scan_target.take() {
                        Some(target) => {
                            self.scan_scope = ScanScope::Custom;
                            self.custom_paths = vec![target];
                            self.screen = Screen::Scan;
                            self.start_scan(cx);
                        }
                        None => self.start_quick_scan(cx),
                    }
                } else if ready && self.pending_quick_scan && !self.is_scanning() {
                    self.pending_quick_scan = false;
                    self.start_quick_scan(cx);
                }
            }
            DaemonInbound::Message(ServerMessage::Realtime { event }) => {
                let s = self.strings();
                match event {
                    RealtimeEvent::Quarantined { file_name: name, .. } => {
                        self.refresh_quarantine();
                        self.push_event(EventKind::RealtimeQuarantined { name: name.clone() }, cx);
                        self.push_toast(
                            fmt(s.toast_realtime_quarantined, &[("name", &name)]),
                            ToastKind::Error,
                            cx,
                        );
                    }
                    RealtimeEvent::QuarantineFailed { path, .. } => {
                        let name = file_name(&path);
                        self.refresh_quarantine();
                        self.push_event(EventKind::RealtimeFailed { name: name.clone() }, cx);
                        self.push_toast(
                            fmt(s.toast_realtime_failed, &[("name", &name)]),
                            ToastKind::Error,
                            cx,
                        );
                    }
                }
            }
            DaemonInbound::Message(_) => {}
            DaemonInbound::Disconnected(message) => {
                self.engine = EngineState::Unavailable(message);
            }
        }
    }

    fn apply_debug_env(&mut self, cx: &mut Context<Self>) {
        match std::env::var("RUSTYCLAM_START_SCREEN").ok().as_deref() {
            Some("scan") => self.screen = Screen::Scan,
            Some("quarantine") => self.screen = Screen::Quarantine,
            Some("history") => self.screen = Screen::History,
            Some("settings") => self.screen = Screen::Settings,
            _ => {}
        }
        match std::env::var("RUSTYCLAM_OPEN_PICKER").ok().as_deref() {
            Some("scan_folder") => self.open_picker(PickerPurpose::ScanFolder, cx),
            Some("scan_file") => self.open_picker(PickerPurpose::ScanFile, cx),
            Some("exclude") => self.open_picker(PickerPurpose::ExcludeFolder, cx),
            Some("db") => self.open_picker(PickerPurpose::DatabaseFolder, cx),
            _ => {}
        }
        if std::env::var("RUSTYCLAM_DEMO_CONFIRM").is_ok() {
            self.ask_clear_history(cx);
        }
    }

    pub fn theme(&self, window: &Window) -> &'static Theme {
        crate::theme::resolve(self.settings.theme, Some(window))
    }

    pub fn strings(&self) -> &'static Strings {
        strings(self.settings.language)
    }

    pub fn database_path(&self) -> PathBuf {
        self.settings
            .database_path
            .clone()
            .unwrap_or_else(default_database_path)
    }

    pub fn last_report(&self) -> Option<&ScanReport> {
        self.history.first()
    }

    pub fn is_scanning(&self) -> bool {
        self.scan.is_scanning()
    }

    pub fn is_updating(&self) -> bool {
        matches!(self.update, UpdateState::Running(_))
    }

    pub fn engine_ready(&self) -> bool {
        matches!(self.engine, EngineState::Ready(_))
    }

    pub fn loading_text(&self, s: &Strings) -> String {
        match &self.engine {
            EngineState::Loading { percent: Some(percent) } => {
                if *percent >= 85 {
                    format!("{} {percent}%", s.database_compiling)
                } else {
                    format!("{} {percent}%", s.database_loading)
                }
            }
            EngineState::Loading { percent: None } => s.database_loading.to_string(),
            _ => String::new(),
        }
    }

    pub fn scan_progress(&self) -> Option<f32> {
        match &self.scan {
            ScanRuntime::Running(run) => {
                if run.total == 0 {
                    Some(0.0)
                } else {
                    Some((run.done as f32 / run.total as f32).clamp(0.0, 1.0))
                }
            }
            _ => None,
        }
    }

    fn current_daemon_config(&self) -> DaemonConfig {
        DaemonConfig::from_settings(&self.settings, self.database_path())
    }

    fn send_config(&mut self, cx: &mut Context<Self>) {
        let config = self.current_daemon_config();
        let socket = self.socket_path.clone();
        std::thread::spawn(move || {
            if let Ok(mut stream) = daemon_client::connect(&socket) {
                let _ = daemon_client::send_request(&mut stream, &Request::SetConfig { config });
            }
        });
        cx.notify();
    }

    pub fn set_screen(&mut self, screen: Screen, cx: &mut Context<Self>) {
        if self.screen != screen {
            self.screen = screen;
            cx.notify();
        }
    }

    pub fn set_scan_scope(&mut self, scope: ScanScope, cx: &mut Context<Self>) {
        if self.scan.is_scanning() {
            return;
        }
        if self.scan_scope != scope {
            self.scan_scope = scope;
            cx.notify();
        }
    }

    pub fn remove_custom_path(&mut self, path: &Path, cx: &mut Context<Self>) {
        self.custom_paths.retain(|item| item != path);
        cx.notify();
    }

    pub fn start_quick_scan(&mut self, cx: &mut Context<Self>) {
        self.screen = Screen::Scan;
        if self.scan.is_scanning() {
            cx.notify();
            return;
        }
        self.scan_scope = ScanScope::Quick;
        self.start_scan(cx);
    }

    pub fn start_scan(&mut self, cx: &mut Context<Self>) {
        if self.scan.is_scanning() {
            return;
        }
        let targets = match self.scan_scope {
            ScanScope::Quick => quick_scan_targets(),
            ScanScope::Custom => self.custom_paths.clone(),
        };
        if targets.is_empty() {
            let text = self.strings().scan_targets_invalid;
            self.push_toast(text, ToastKind::Error, cx);
            return;
        }
        let id = new_scan_id();
        let config = ScanConfig::from(&self.settings.scan);
        self.current_scan_id = Some(id.clone());
        self.scan = ScanRuntime::Preparing {
            targets: targets.clone(),
        };
        cx.notify();

        let socket = self.socket_path.clone();
        let request = Request::Scan {
            id,
            targets,
            config,
        };
        let (tx, rx) = unbounded::<ScanMessage>();
        std::thread::spawn(move || {
            let mut stream = match daemon_client::connect(&socket) {
                Ok(stream) => stream,
                Err(error) => {
                    let _ = tx.try_send(ScanMessage::Failed(format!("daemon unavailable: {error}")));
                    return;
                }
            };
            if let Err(error) = daemon_client::send_request(&mut stream, &request) {
                let _ = tx.try_send(ScanMessage::Failed(error.to_string()));
                return;
            }
            let mut reader = BufReader::new(stream);
            loop {
                match daemon_client::read_message(&mut reader) {
                    Ok(Some(ServerMessage::Scan { event })) => {
                        if tx.try_send(ScanMessage::Event(event)).is_err() {
                            break;
                        }
                    }
                    Ok(Some(ServerMessage::Error { message })) => {
                        let _ = tx.try_send(ScanMessage::Failed(message));
                        break;
                    }
                    Ok(Some(_)) => {}
                    Ok(None) => {
                        let _ = tx.try_send(ScanMessage::Failed(String::from(
                            "daemon closed the connection",
                        )));
                        break;
                    }
                    Err(error) => {
                        let _ = tx.try_send(ScanMessage::Failed(error.to_string()));
                        break;
                    }
                }
            }
        });

        cx.spawn(async move |this, cx| {
            let mut last_notify = Instant::now();
            loop {
                let Ok(first) = rx.recv().await else {
                    break;
                };
                let mut batch = vec![first];
                while let Ok(next) = rx.try_recv() {
                    batch.push(next);
                }
                let finished = batch.iter().any(|message| {
                    matches!(message, ScanMessage::Failed(_))
                        || matches!(message, ScanMessage::Event(ScanEvent::Finished { .. }))
                });
                let urgent = finished
                    || batch.iter().any(|message| {
                        matches!(
                            message,
                            ScanMessage::Event(ScanEvent::Detected { .. })
                        )
                    });
                let alive = this.update(cx, |app, cx| {
                    for message in batch {
                        app.handle_scan_message(message, cx);
                    }
                    if urgent || last_notify.elapsed() >= Duration::from_millis(60) {
                        last_notify = Instant::now();
                        cx.notify();
                    }
                });
                if alive.is_err() || finished {
                    break;
                }
            }
        })
        .detach();
    }

    fn handle_scan_message(&mut self, message: ScanMessage, cx: &mut Context<Self>) {
        match message {
            ScanMessage::Event(event) => match event {
                ScanEvent::Preparing { targets } => {
                    if self.scan.is_scanning() {
                        self.scan = ScanRuntime::Preparing { targets };
                    }
                }
                ScanEvent::Started { total_files, .. } => {
                    self.scan = ScanRuntime::Running(ScanRunning {
                        total: total_files,
                        done: 0,
                        current: PathBuf::new(),
                        bytes: 0,
                        detections: Vec::new(),
                        errors: 0,
                        started_at: Instant::now(),
                    });
                }
                ScanEvent::Progress {
                    done,
                    total,
                    current,
                    bytes,
                } => {
                    if let ScanRuntime::Running(run) = &mut self.scan {
                        run.done = done;
                        run.total = total;
                        run.current = current;
                        run.bytes = bytes;
                    }
                }
                ScanEvent::Detected { detection } => {
                    if let ScanRuntime::Running(run) = &mut self.scan {
                        run.detections.push(detection);
                    }
                }
                ScanEvent::Warning { .. } => {
                    if let ScanRuntime::Running(run) = &mut self.scan {
                        run.errors += 1;
                    }
                }
                ScanEvent::Finished { report } => {
                    self.finish_scan(report, cx);
                }
            },
            ScanMessage::Failed(message) => {
                self.current_scan_id = None;
                let s = self.strings();
                let toast_text = fmt(s.scan_failed, &[("error", &message)]);
                self.scan = ScanRuntime::Failed(message);
                self.push_event(EventKind::ScanFailed, cx);
                self.push_toast(toast_text, ToastKind::Error, cx);
            }
        }
    }

    fn finish_scan(&mut self, report: ScanReport, cx: &mut Context<Self>) {
        if let Err(error) = self.history_store.append(&report) {
            self.push_toast(error.to_string(), ToastKind::Error, cx);
        }
        self.history = self.history_store.load().unwrap_or_else(|_| vec![report.clone()]);
        self.events.insert(
            0,
            EventItem {
                at: report.finished_at,
                kind: event_kind_from_report(&report),
            },
        );
        self.events.truncate(60);
        self.current_scan_id = None;
        let status = report.status;
        let threats = report.detections.len();
        self.scan = ScanRuntime::Finished(report);

        let s = self.strings();
        match status {
            ScanStatus::Clean => {
                let body = s.scan_done_clean.to_string();
                self.send_notification(body);
            }
            ScanStatus::ThreatsFound => {
                let body = fmt(s.scan_done_threats, &[("n", &threats.to_string())]);
                self.send_notification(body);
            }
            ScanStatus::Cancelled | ScanStatus::Failed => {}
        }
        cx.notify();
    }

    pub fn cancel_scan(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = &self.current_scan_id {
            let socket = self.socket_path.clone();
            let id = id.clone();
            std::thread::spawn(move || {
                if let Ok(mut stream) = daemon_client::connect(&socket) {
                    let _ = daemon_client::send_request(&mut stream, &Request::Cancel { id });
                }
            });
            cx.notify();
        }
    }

    pub fn start_update(&mut self, cx: &mut Context<Self>) {
        if self.is_updating() {
            return;
        }
        self.update = UpdateState::Running(UpdateRunning {
            stage: UpdateStage::Checking,
            message: String::new(),
        });
        cx.notify();

        let socket = self.socket_path.clone();
        let (tx, rx) = unbounded::<UpdateMessage>();
        std::thread::spawn(move || {
            let mut stream = match daemon_client::connect(&socket) {
                Ok(stream) => stream,
                Err(error) => {
                    let _ = tx.try_send(UpdateMessage::Finished(Err(format!(
                        "daemon unavailable: {error}"
                    ))));
                    return;
                }
            };
            if let Err(error) = daemon_client::send_request(&mut stream, &Request::Update) {
                let _ = tx.try_send(UpdateMessage::Finished(Err(error.to_string())));
                return;
            }
            let mut reader = BufReader::new(stream);
            loop {
                match daemon_client::read_message(&mut reader) {
                    Ok(Some(ServerMessage::UpdateProgress { progress })) => {
                        let _ = tx.try_send(UpdateMessage::Progress(progress));
                    }
                    Ok(Some(ServerMessage::UpdateFinished { result })) => {
                        let _ = tx.try_send(UpdateMessage::Finished(result));
                        break;
                    }
                    Ok(Some(ServerMessage::Error { message })) => {
                        let _ = tx.try_send(UpdateMessage::Finished(Err(message)));
                        break;
                    }
                    Ok(Some(_)) => {}
                    Ok(None) => {
                        let _ = tx.try_send(UpdateMessage::Finished(Err(
                            "daemon closed the connection".to_string(),
                        )));
                        break;
                    }
                    Err(error) => {
                        let _ = tx.try_send(UpdateMessage::Finished(Err(error.to_string())));
                        break;
                    }
                }
            }
        });

        cx.spawn(async move |this, cx| {
            while let Ok(message) = rx.recv().await {
                let finished = matches!(message, UpdateMessage::Finished(_));
                let alive = this.update(cx, |app, cx| {
                    app.handle_update_message(message, cx);
                    cx.notify();
                });
                if alive.is_err() || finished {
                    break;
                }
            }
        })
        .detach();
    }

    fn handle_update_message(&mut self, message: UpdateMessage, cx: &mut Context<Self>) {
        match message {
            UpdateMessage::Progress(progress) => {
                if let UpdateState::Running(running) = &mut self.update {
                    running.stage = progress.stage;
                    running.message = progress.message;
                }
            }
            UpdateMessage::Finished(Ok(outcome)) => {
                self.update = UpdateState::Idle;
                let s = self.strings();
                let event = if outcome.updated {
                    EventKind::UpdateUpdated
                } else {
                    EventKind::UpdateUpToDate
                };
                let toast = if outcome.updated {
                    s.update_ok
                } else {
                    s.update_uptodate
                };
                self.push_event(event, cx);
                self.push_toast(toast, ToastKind::Success, cx);
                self.send_notification(toast.to_string());
            }
            UpdateMessage::Finished(Err(error)) => {
                self.update = UpdateState::Idle;
                let s = self.strings();
                let toast = fmt(s.update_failed, &[("error", &error)]);
                self.push_event(EventKind::UpdateFailed, cx);
                self.push_toast(toast.clone(), ToastKind::Error, cx);
                self.send_notification(toast);
            }
        }
    }

    fn send_notification(&self, body: String) {
        if !self.settings.notifications {
            return;
        }
        let title = self.strings().app_name.to_string();
        std::thread::spawn(move || {
            DesktopNotifier.notify(&title, &body);
        });
    }

    pub fn push_event(&mut self, kind: EventKind, cx: &mut Context<Self>) {
        self.events.insert(
            0,
            EventItem {
                at: Utc::now(),
                kind,
            },
        );
        self.events.truncate(60);
        cx.notify();
    }

    pub fn push_toast(&mut self, text: impl Into<String>, kind: ToastKind, cx: &mut Context<Self>) {
        let id = self.next_toast_id;
        self.next_toast_id += 1;
        self.toasts.push(ToastItem {
            id,
            text: text.into(),
            kind,
        });
        if self.toasts.len() > 4 {
            let overflow = self.toasts.len() - 4;
            self.toasts.drain(0..overflow);
        }
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(4500))
                .await;
            let _ = this.update(cx, |app, cx| {
                app.toasts.retain(|toast| toast.id != id);
                cx.notify();
            });
        })
        .detach();
    }

    pub fn dismiss_toast(&mut self, id: u64, cx: &mut Context<Self>) {
        self.toasts.retain(|toast| toast.id != id);
        cx.notify();
    }

    pub fn refresh_quarantine(&mut self) {
        self.quarantine_entries = self.quarantine.list().unwrap_or_default();
    }

    pub fn ask_quarantine(&mut self, detection: Detection, cx: &mut Context<Self>) {
        let s = self.strings();
        let name = file_name(&detection.path);
        self.confirm = Some(ConfirmDialog {
            action: ConfirmAction::Quarantine {
                path: detection.path.clone(),
                signature: detection.signature.clone(),
                file_name: name.clone(),
            },
            title: s.quarantine_confirm_title.to_string(),
            body: fmt(s.quarantine_confirm_body, &[("name", &name)]),
            confirm_label: s.quarantine_confirm_action.to_string(),
            danger: true,
        });
        cx.notify();
    }

    pub fn ask_quarantine_all(&mut self, detections: Vec<Detection>, cx: &mut Context<Self>) {
        if detections.is_empty() {
            return;
        }
        let s = self.strings();
        let count = detections.len().to_string();
        self.confirm = Some(ConfirmDialog {
            action: ConfirmAction::QuarantineAll { detections },
            title: s.quarantine_all_confirm_title.to_string(),
            body: fmt(s.quarantine_all_confirm_body, &[("n", &count)]),
            confirm_label: s.quarantine_all.to_string(),
            danger: true,
        });
        cx.notify();
    }

    pub fn ask_restore(&mut self, entry: &QuarantineEntry, cx: &mut Context<Self>) {
        let s = self.strings();
        self.confirm = Some(ConfirmDialog {
            action: ConfirmAction::Restore {
                id: entry.id.clone(),
                file_name: entry.file_name.clone(),
            },
            title: s.restore_confirm_title.to_string(),
            body: fmt(s.restore_confirm_body, &[("name", &entry.file_name)]),
            confirm_label: s.restore_confirm_action.to_string(),
            danger: false,
        });
        cx.notify();
    }

    pub fn ask_delete(&mut self, entry: &QuarantineEntry, cx: &mut Context<Self>) {
        let s = self.strings();
        self.confirm = Some(ConfirmDialog {
            action: ConfirmAction::Delete {
                id: entry.id.clone(),
                file_name: entry.file_name.clone(),
            },
            title: s.delete_confirm_title.to_string(),
            body: fmt(s.delete_confirm_body, &[("name", &entry.file_name)]),
            confirm_label: s.delete_confirm_action.to_string(),
            danger: true,
        });
        cx.notify();
    }

    pub fn ask_clear_history(&mut self, cx: &mut Context<Self>) {
        let s = self.strings();
        self.confirm = Some(ConfirmDialog {
            action: ConfirmAction::ClearHistory,
            title: s.clear_confirm_title.to_string(),
            body: s.clear_confirm_body.to_string(),
            confirm_label: s.clear_confirm_action.to_string(),
            danger: true,
        });
        cx.notify();
    }

    pub fn close_confirm(&mut self, cx: &mut Context<Self>) {
        self.confirm = None;
        cx.notify();
    }

    pub fn execute_confirm(&mut self, cx: &mut Context<Self>) {
        let Some(dialog) = self.confirm.take() else {
            return;
        };
        let s = self.strings();
        match dialog.action {
            ConfirmAction::ClearHistory => {
                match self.history_store.clear() {
                    Ok(()) => {
                        self.history.clear();
                        self.push_toast(s.history_cleared_toast, ToastKind::Success, cx);
                    }
                    Err(error) => {
                        self.push_toast(error.to_string(), ToastKind::Error, cx);
                    }
                }
                cx.notify();
            }
            ConfirmAction::Quarantine {
                path,
                signature,
                file_name,
            } => self.run_background_action(
                BackgroundAction::Quarantine {
                    path,
                    signature,
                    file_name,
                },
                cx,
            ),
            ConfirmAction::QuarantineAll { detections } => {
                self.run_background_action(BackgroundAction::QuarantineAll { detections }, cx)
            }
            ConfirmAction::Restore { id, file_name } => {
                self.run_background_action(BackgroundAction::Restore { id, file_name }, cx)
            }
            ConfirmAction::Delete { id, file_name } => {
                self.run_background_action(BackgroundAction::Delete { id, file_name }, cx)
            }
        }
    }

    fn run_background_action(&mut self, action: BackgroundAction, cx: &mut Context<Self>) {
        let quarantine = self.quarantine.clone();
        let (tx, rx) = unbounded::<BackgroundOutcome>();
        std::thread::spawn(move || {
            let outcome = match action {
                BackgroundAction::Quarantine {
                    path,
                    signature,
                    file_name,
                } => {
                    let result = quarantine
                        .add(&path, &signature)
                        .map(|_| ())
                        .map_err(|error| error.to_string());
                    BackgroundOutcome::Quarantine {
                        path,
                        signature,
                        file_name,
                        result,
                    }
                }
                BackgroundAction::QuarantineAll { detections } => {
                    let mut results = Vec::with_capacity(detections.len());
                    for detection in detections {
                        let name = file_name(&detection.path);
                        let result = quarantine
                            .add(&detection.path, &detection.signature)
                            .map(|_| ())
                            .map_err(|error| error.to_string());
                        results.push((detection.path, detection.signature, name, result));
                    }
                    BackgroundOutcome::QuarantineAll { results }
                }
                BackgroundAction::Restore { id, file_name } => {
                    let result = quarantine.restore(&id).map_err(|error| error.to_string());
                    BackgroundOutcome::Restore { file_name, result }
                }
                BackgroundAction::Delete { id, file_name } => {
                    let result = quarantine.delete(&id).map_err(|error| error.to_string());
                    BackgroundOutcome::Delete { file_name, result }
                }
            };
            let _ = tx.try_send(outcome);
        });
        cx.spawn(async move |this, cx| {
            if let Ok(outcome) = rx.recv().await {
                let _ = this.update(cx, |app, cx| {
                    app.handle_background_outcome(outcome, cx);
                    cx.notify();
                });
            }
        })
        .detach();
        cx.notify();
    }

    fn handle_background_outcome(&mut self, outcome: BackgroundOutcome, cx: &mut Context<Self>) {
        let s = self.strings();
        match outcome {
            BackgroundOutcome::Quarantine {
                path,
                signature,
                file_name,
                result,
            } => {
                self.refresh_quarantine();
                match result {
                    Ok(()) => {
                        self.remove_detection(&path, &signature);
                        self.push_event(EventKind::Quarantined { name: file_name }, cx);
                        self.push_toast(s.quarantined_toast, ToastKind::Success, cx);
                    }
                    Err(error) => {
                        let text = fmt(s.quarantine_failed, &[("error", &error)]);
                        self.push_toast(text, ToastKind::Error, cx);
                    }
                }
            }
            BackgroundOutcome::QuarantineAll { results } => {
                let mut moved = 0usize;
                let mut failed: Vec<String> = Vec::new();
                let total = results.len();
                for (path, signature, name, result) in results {
                    match result {
                        Ok(()) => {
                            moved += 1;
                            self.remove_detection(&path, &signature);
                            self.events.insert(
                                0,
                                EventItem {
                                    at: Utc::now(),
                                    kind: EventKind::Quarantined { name },
                                },
                            );
                        }
                        Err(error) => failed.push(error),
                    }
                }
                self.events.truncate(60);
                self.refresh_quarantine();
                if moved > 0 && failed.is_empty() {
                    self.push_toast(s.quarantined_toast, ToastKind::Success, cx);
                } else if let Some(error) = failed.first() {
                    let text = fmt(s.quarantine_failed, &[("error", error)]);
                    self.push_toast(text, ToastKind::Error, cx);
                } else if total > 0 {
                    self.push_toast(s.quarantined_toast, ToastKind::Success, cx);
                }
            }
            BackgroundOutcome::Restore { file_name, result } => {
                self.refresh_quarantine();
                match result {
                    Ok(path) => {
                        self.push_event(EventKind::Restored { name: file_name }, cx);
                        let text = fmt(s.restored_toast, &[("path", &path.display().to_string())]);
                        self.push_toast(text, ToastKind::Success, cx);
                    }
                    Err(error) => {
                        let text = fmt(s.quarantine_error, &[("error", &error)]);
                        self.push_toast(text, ToastKind::Error, cx);
                    }
                }
            }
            BackgroundOutcome::Delete { file_name, result } => {
                self.refresh_quarantine();
                match result {
                    Ok(()) => {
                        self.push_event(EventKind::Deleted { name: file_name }, cx);
                        self.push_toast(s.deleted_toast, ToastKind::Success, cx);
                    }
                    Err(error) => {
                        let text = fmt(s.quarantine_error, &[("error", &error)]);
                        self.push_toast(text, ToastKind::Error, cx);
                    }
                }
            }
        }
    }

    fn remove_detection(&mut self, path: &Path, signature: &str) {
        let matches = |detection: &Detection| detection.path == path && detection.signature == signature;
        match &mut self.scan {
            ScanRuntime::Running(run) => {
                if let Some(index) = run.detections.iter().position(matches) {
                    run.detections.remove(index);
                }
            }
            ScanRuntime::Finished(report) => {
                if let Some(index) = report.detections.iter().position(matches) {
                    report.detections.remove(index);
                }
            }
            _ => {}
        }
    }

    pub fn mutate_settings(&mut self, cx: &mut Context<Self>, mutate: impl FnOnce(&mut AppSettings)) {
        mutate(&mut self.settings);
        if let Err(error) = self.settings_store.save(&self.settings) {
            let s = self.strings();
            let text = fmt(s.settings_save_failed, &[("error", &error.to_string())]);
            self.push_toast(text, ToastKind::Error, cx);
        }
        cx.notify();
    }

    pub fn set_language(&mut self, language: Language, cx: &mut Context<Self>) {
        self.mutate_settings(cx, |settings| settings.language = language);
        self.send_config(cx);
    }

    pub fn set_theme(&mut self, theme: ThemeMode, cx: &mut Context<Self>) {
        self.mutate_settings(cx, |settings| settings.theme = theme);
    }

    pub fn toggle_notifications(&mut self, cx: &mut Context<Self>) {
        self.mutate_settings(cx, |settings| settings.notifications = !settings.notifications);
    }

    pub fn toggle_realtime(&mut self, cx: &mut Context<Self>) {
        self.mutate_settings(cx, |settings| {
            settings.realtime_protection = !settings.realtime_protection
        });
        self.send_config(cx);
    }

    pub fn toggle_autostart(&mut self, cx: &mut Context<Self>) {
        self.mutate_settings(cx, |settings| settings.autostart = !settings.autostart);
        self.sync_autostart();
    }

    pub fn toggle_archives(&mut self, cx: &mut Context<Self>) {
        self.mutate_settings(cx, |settings| {
            settings.scan.scan_archives = !settings.scan.scan_archives
        });
        self.send_config(cx);
    }

    pub fn toggle_heuristic(&mut self, cx: &mut Context<Self>) {
        self.mutate_settings(cx, |settings| settings.scan.heuristic = !settings.scan.heuristic);
        self.send_config(cx);
    }

    pub fn toggle_symlinks(&mut self, cx: &mut Context<Self>) {
        self.mutate_settings(cx, |settings| {
            settings.scan.follow_symlinks = !settings.scan.follow_symlinks
        });
    }

    pub fn adjust_max_file_size(&mut self, direction: i32, cx: &mut Context<Self>) {
        const PRESETS: [u64; 7] = [10, 25, 50, 100, 250, 500, 1000];
        self.mutate_settings(cx, |settings| {
            let current = settings.scan.max_file_size_mb;
            let index = PRESETS
                .iter()
                .position(|value| *value == current)
                .unwrap_or_else(|| {
                    PRESETS
                        .iter()
                        .position(|value| *value >= current)
                        .unwrap_or(PRESETS.len() - 1)
                });
            let next = (index as i32 + direction).clamp(0, PRESETS.len() as i32 - 1) as usize;
            settings.scan.max_file_size_mb = PRESETS[next];
        });
        self.send_config(cx);
    }

    pub fn adjust_scan_threads(&mut self, direction: i32, cx: &mut Context<Self>) {
        let max = rustyclam_core::max_threads() as i32;
        self.mutate_settings(cx, |settings| {
            let next = (settings.scan_threads as i32 + direction).clamp(1, max);
            settings.scan_threads = next as u32;
        });
        self.send_config(cx);
    }

    pub fn adjust_realtime_threads(&mut self, direction: i32, cx: &mut Context<Self>) {
        let max = rustyclam_core::max_threads() as i32;
        self.mutate_settings(cx, |settings| {
            let next = (settings.realtime_threads as i32 + direction).clamp(1, max);
            settings.realtime_threads = next as u32;
        });
        self.send_config(cx);
    }

    pub fn remove_exclude(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.mutate_settings(cx, |settings| {
            settings.scan.exclude_paths.retain(|item| item != &path)
        });
    }

    pub fn reset_database_path(&mut self, cx: &mut Context<Self>) {
        if self.settings.database_path.is_some() {
            self.settings.database_path = None;
            if let Err(error) = self.settings_store.save(&self.settings) {
                let s = self.strings();
                let text = fmt(s.settings_save_failed, &[("error", &error.to_string())]);
                self.push_toast(text, ToastKind::Error, cx);
            }
            self.send_config(cx);
        }
        cx.notify();
    }

    pub fn open_picker(&mut self, purpose: PickerPurpose, cx: &mut Context<Self>) {
        let start = match purpose {
            PickerPurpose::ScanFolder | PickerPurpose::ScanFile => self
                .custom_paths
                .iter()
                .rev()
                .find_map(|path| {
                    if path.is_dir() {
                        Some(path.clone())
                    } else {
                        path.parent().map(Path::to_path_buf)
                    }
                })
                .unwrap_or_else(home_dir),
            PickerPurpose::ExcludeFolder => home_dir(),
            PickerPurpose::DatabaseFolder => {
                let current = self.database_path();
                if current.is_dir() { current } else { home_dir() }
            }
        };
        self.picker = Some(PickerState::open(purpose, start));
        cx.notify();
    }

    pub fn close_picker(&mut self, cx: &mut Context<Self>) {
        self.picker = None;
        cx.notify();
    }

    pub fn picker_navigate(&mut self, dir: PathBuf, cx: &mut Context<Self>) {
        if let Some(picker) = &mut self.picker {
            picker.navigate(dir);
            cx.notify();
        }
    }

    pub fn picker_go_up(&mut self, cx: &mut Context<Self>) {
        if let Some(picker) = &mut self.picker {
            picker.go_up();
            cx.notify();
        }
    }

    pub fn picker_go_home(&mut self, cx: &mut Context<Self>) {
        if let Some(picker) = &mut self.picker {
            picker.go_home();
            cx.notify();
        }
    }

    pub fn picker_select(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if let Some(picker) = &mut self.picker {
            picker.select(path);
            cx.notify();
        }
    }

    pub fn picker_confirm(&mut self, cx: &mut Context<Self>) {
        let Some(picker) = &self.picker else {
            return;
        };
        let purpose = picker.purpose;
        let Some(path) = picker.confirm_path() else {
            return;
        };
        self.picker = None;
        match purpose {
            PickerPurpose::ScanFolder | PickerPurpose::ScanFile => {
                if path.is_dir() || path.is_file() {
                    if !self.custom_paths.contains(&path) {
                        self.custom_paths.push(path);
                    }
                    self.scan_scope = ScanScope::Custom;
                }
            }
            PickerPurpose::ExcludeFolder => {
                let path = path.clone();
                self.mutate_settings(cx, |settings| {
                    if !settings.scan.exclude_paths.contains(&path) {
                        settings.scan.exclude_paths.push(path);
                    }
                });
            }
            PickerPurpose::DatabaseFolder => {
                self.settings.database_path = Some(path);
                if let Err(error) = self.settings_store.save(&self.settings) {
                    let s = self.strings();
                    let text = fmt(s.settings_save_failed, &[("error", &error.to_string())]);
                    self.push_toast(text, ToastKind::Error, cx);
                }
                self.send_config(cx);
            }
        }
        cx.notify();
    }

    pub fn quick_scan_paths(&self) -> Vec<PathBuf> {
        quick_scan_targets()
    }
}

pub fn event_kind_from_report(report: &ScanReport) -> EventKind {
    match report.status {
        ScanStatus::Clean => EventKind::ScanClean,
        ScanStatus::ThreatsFound => EventKind::ScanThreats {
            count: report.detections.len(),
        },
        ScanStatus::Cancelled => EventKind::ScanCancelled,
        ScanStatus::Failed => EventKind::ScanFailed,
    }
}

impl Render for RustyClamApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::views::render_root(self, window, cx)
    }
}
