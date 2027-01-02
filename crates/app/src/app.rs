use crate::format::file_name;
use crate::i18n::{Strings, format as fmt, strings};
use crate::picker::{PickerEntry, PickerPurpose, PickerState, home_dir, load_entries};
use crate::theme::Theme;
use crate::widgets::ToastKind;
use async_channel::{Sender, unbounded};
use chrono::{DateTime, Utc};
use gpui::{Context, Render, SharedString, Window, prelude::*};
use rustyclam_protocol::client as daemon_client;
use rustyclam_protocol::ipc::{Listener, Stream};
use rustyclam_protocol::paths::{AppPaths, default_database_path, quick_scan_targets};
use rustyclam_protocol::protocol::{
    EngineStatusWire, RealtimeEvent, Request, ServerMessage, SystemStatus,
};
use rustyclam_protocol::types::{
    ActiveScanInfo, AppSettings, Detection, EngineInfo, Language, QuarantineEntry, ScanConfig,
    ScanEvent, ScanReport, ScanStatus, ThemeMode, UpdateOutcome, UpdateProgress, UpdateStage,
    max_threads, new_scan_id,
};
use std::fs::File;
use std::io::{self, BufReader, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const STALE_DATABASE_AGE_SECS: u64 = 3 * 24 * 60 * 60;
const UPDATE_READ_TIMEOUT: Duration = Duration::from_secs(5 * 60);
const REQUEST_WRITE_TIMEOUT: Duration = Duration::from_secs(30);
const MIN_RECONNECT_BACKOFF: Duration = Duration::from_millis(200);
const MAX_RECONNECT_BACKOFF: Duration = Duration::from_secs(15);
const STABLE_CONNECTION: Duration = Duration::from_secs(10);

pub fn acquire_ui_lock(paths: &AppPaths) -> io::Result<File> {
    paths.ensure_dirs()?;
    let lock_path = paths.ui_lock_path();
    let mut options = std::fs::OpenOptions::new();
    options.read(true).write(true).create(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let file = options.open(&lock_path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&lock_path, std::fs::Permissions::from_mode(0o600));
    }
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(std::fs::TryLockError::WouldBlock) => Err(io::Error::new(
            io::ErrorKind::WouldBlock,
            "another RustyClam instance is already running",
        )),
        Err(std::fs::TryLockError::Error(error)) => Err(error),
    }
}

pub fn database_is_stale(system: &SystemStatus) -> bool {
    system
        .database_age_secs
        .is_some_and(|age| age > STALE_DATABASE_AGE_SECS)
}

fn daemon_binary() -> PathBuf {
    let name = format!("rustyclamd{}", std::env::consts::EXE_SUFFIX);
    if let Ok(current) = std::env::current_exe()
        && let Some(parent) = current.parent()
    {
        let candidate = parent.join(&name);
        if candidate.is_file() {
            return candidate;
        }
    }
    PathBuf::from(name)
}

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
    Home,
    Full,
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

impl ScanRunning {
    fn push_detection(&mut self, detection: Detection) {
        if !self.detections.iter().any(|existing| {
            existing.path == detection.path && existing.signature == detection.signature
        }) {
            self.detections.push(detection);
        }
    }
}

fn scan_runtime_from_info(info: &ActiveScanInfo) -> ScanRuntime {
    match info.total_files {
        Some(total) => {
            let mut run = ScanRunning {
                total,
                done: info.done,
                current: info.current.clone(),
                bytes: info.bytes,
                detections: Vec::new(),
                errors: info.errors,
                started_at: Instant::now(),
            };
            for detection in &info.detections {
                run.push_detection(detection.clone());
            }
            ScanRuntime::Running(run)
        }
        None => ScanRuntime::Preparing {
            targets: info.targets.clone(),
        },
    }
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
        matches!(
            self,
            ScanRuntime::Preparing { .. } | ScanRuntime::Running(_)
        )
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
    ScanCompletedWithErrors,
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
    Finished(Result<UpdateOutcome, String>),
}

enum DaemonInbound {
    Message(ServerMessage),
    Disconnected(String),
    SettingsOutcome {
        revision: u64,
        settings: AppSettings,
        result: Result<(), String>,
    },
}

struct SettingsSaveRequest {
    revision: u64,
    settings: AppSettings,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum UiSignal {
    Activate,
    QuickScan,
    Quit,
}

fn parse_ui_signal(command: &str) -> UiSignal {
    match command.trim() {
        "quit" => UiSignal::Quit,
        "scan-quick" => UiSignal::QuickScan,
        _ => UiSignal::Activate,
    }
}

fn read_ui_signal(mut stream: Stream) -> UiSignal {
    let mut buffer = [0u8; 64];
    let count = stream.read(&mut buffer).unwrap_or(0);
    let command = String::from_utf8_lossy(&buffer[..count]);
    parse_ui_signal(&command)
}

pub struct RustyClamApp {
    pub(crate) settings: AppSettings,
    pub(crate) system: SystemStatus,
    pub(crate) screen: Screen,
    pub(crate) engine: EngineState,
    pub(crate) quarantine_entries: Vec<QuarantineEntry>,
    pub(crate) history: Vec<ScanReport>,
    pub(crate) system_reports: Vec<ScanReport>,
    pub(crate) scan_scope: ScanScope,
    pub(crate) custom_paths: Vec<PathBuf>,
    custom_path_dirs: Vec<(PathBuf, bool)>,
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
    inbound_tx: Option<Sender<DaemonInbound>>,
    settings_tx: Option<Sender<SettingsSaveRequest>>,
    settings_confirmed: AppSettings,
    settings_revision: u64,
    settings_touched: bool,
    settings_loaded: bool,
    settings_saved_revision: Option<u64>,
    quick_scan_targets: Vec<PathBuf>,
    current_scan_id: Option<String>,
    scan_cancelling: bool,
    auto_scan_pending: bool,
    auto_scan_target: Option<PathBuf>,
    pending_quick_scan: bool,
    pub(crate) allow_close: Arc<AtomicBool>,
}

impl RustyClamApp {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let paths = AppPaths::discover()
            .unwrap_or_else(|| AppPaths::with_root(home_dir().join(".rustyclam")));
        let _ = paths.ensure_dirs();
        let socket_path = paths.socket_path();
        let daemon_program = daemon_binary();

        let mut app = RustyClamApp {
            settings: AppSettings::default(),
            system: SystemStatus::default(),
            screen: Screen::Overview,
            engine: EngineState::Loading { percent: None },
            quarantine_entries: Vec::new(),
            history: Vec::new(),
            system_reports: Vec::new(),
            scan_scope: ScanScope::Quick,
            custom_paths: Vec::new(),
            custom_path_dirs: Vec::new(),
            scan: ScanRuntime::Idle,
            update: UpdateState::Idle,
            events: Vec::new(),
            toasts: Vec::new(),
            next_toast_id: 1,
            confirm: None,
            picker: None,
            hovered: None,
            socket_path,
            daemon_program,
            inbound_tx: None,
            settings_tx: None,
            settings_confirmed: AppSettings::default(),
            settings_revision: 0,
            settings_touched: false,
            settings_loaded: false,
            settings_saved_revision: None,
            quick_scan_targets: quick_scan_targets(),
            current_scan_id: None,
            scan_cancelling: false,
            auto_scan_pending: std::env::var("RUSTYCLAM_AUTO_SCAN").ok().as_deref()
                == Some("quick"),
            auto_scan_target: std::env::var_os("RUSTYCLAM_AUTO_TARGET").map(PathBuf::from),
            pending_quick_scan: false,
            allow_close: Arc::new(AtomicBool::new(false)),
        };
        app.connect_to_daemon(cx);
        app.start_settings_worker();
        app.apply_debug_env(cx);
        app
    }

    fn start_settings_worker(&mut self) {
        let Some(outbound_tx) = self.inbound_tx.clone() else {
            return;
        };
        let socket = self.socket_path.clone();
        let (tx, rx) = unbounded::<SettingsSaveRequest>();
        self.settings_tx = Some(tx);
        std::thread::spawn(move || {
            while let Ok(mut request) = rx.recv_blocking() {
                while let Ok(next) = rx.try_recv() {
                    request = next;
                }
                let result = request_ack(
                    &socket,
                    &Request::SaveSettings {
                        settings: request.settings.clone(),
                    },
                );
                let _ = outbound_tx.try_send(DaemonInbound::SettingsOutcome {
                    revision: request.revision,
                    settings: request.settings,
                    result,
                });
            }
        });
    }

    pub fn start_single_instance(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        listener: Listener,
    ) {
        let (tx, rx) = unbounded::<UiSignal>();
        std::thread::spawn(move || {
            loop {
                let Ok(stream) = listener.accept() else {
                    continue;
                };
                let signal = read_ui_signal(stream);
                if tx.try_send(signal).is_err() {
                    break;
                }
            }
        });
        cx.spawn_in(window, async move |this, cx| {
            while let Ok(signal) = rx.recv().await {
                let _ = this.update_in(cx, |app, window, cx| match signal {
                    UiSignal::Quit => {
                        app.allow_close.store(true, Ordering::SeqCst);
                        cx.quit();
                    }
                    UiSignal::Activate | UiSignal::QuickScan => {
                        crate::platform::show_window(window, cx);
                        if matches!(signal, UiSignal::QuickScan) {
                            if app.engine_ready() && !app.is_scanning() {
                                app.start_quick_scan(cx);
                            } else if !app.engine_ready() {
                                app.pending_quick_scan = true;
                            }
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

    fn connect_to_daemon(&mut self, cx: &mut Context<Self>) {
        let socket_path = self.socket_path.clone();
        let program = self.daemon_program.clone();
        let (tx, rx) = unbounded::<DaemonInbound>();
        self.inbound_tx = Some(tx.clone());
        std::thread::spawn(move || {
            let mut announced_error = false;
            let mut backoff = MIN_RECONNECT_BACKOFF;
            loop {
                if let Err(error) = daemon_client::ensure_running(&socket_path, &program, None) {
                    if !announced_error {
                        announced_error = true;
                        if tx
                            .try_send(DaemonInbound::Disconnected(error.to_string()))
                            .is_err()
                        {
                            return;
                        }
                    }
                    std::thread::sleep(backoff);
                    backoff = next_backoff(backoff);
                    continue;
                }
                let stream = match daemon_client::connect(&socket_path) {
                    Ok(stream) => stream,
                    Err(_) => {
                        std::thread::sleep(backoff);
                        backoff = next_backoff(backoff);
                        continue;
                    }
                };
                let mut writer = match stream.try_clone() {
                    Ok(writer) => writer,
                    Err(_) => {
                        std::thread::sleep(backoff);
                        backoff = next_backoff(backoff);
                        continue;
                    }
                };
                if daemon_client::send_request(&mut writer, &Request::Subscribe).is_err() {
                    std::thread::sleep(backoff);
                    backoff = next_backoff(backoff);
                    continue;
                }
                let connected_at = Instant::now();
                let request_socket = socket_path.clone();
                let request_tx = tx.clone();
                std::thread::spawn(move || {
                    for request in [
                        Request::Status,
                        Request::GetSettings,
                        Request::HistoryList,
                        Request::SystemReports,
                        Request::QuarantineList,
                    ] {
                        if let Ok(message) = daemon_client::request_once(&request_socket, &request)
                            && request_tx
                                .try_send(DaemonInbound::Message(message))
                                .is_err()
                        {
                            break;
                        }
                    }
                });
                let mut reader = BufReader::new(stream);
                let disconnect_message = loop {
                    match daemon_client::read_message(&mut reader) {
                        Ok(Some(message)) => {
                            if tx.try_send(DaemonInbound::Message(message)).is_err() {
                                return;
                            }
                        }
                        Ok(None) => break String::from("daemon closed the connection"),
                        Err(error) => break error.to_string(),
                    }
                };
                if tx
                    .try_send(DaemonInbound::Disconnected(disconnect_message))
                    .is_err()
                {
                    return;
                }
                announced_error = true;
                if connected_at.elapsed() >= STABLE_CONNECTION {
                    backoff = MIN_RECONNECT_BACKOFF;
                }
                std::thread::sleep(backoff);
                backoff = next_backoff(backoff);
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

    fn apply_engine_status(&mut self, status: EngineStatusWire, cx: &mut Context<Self>) {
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
                    let is_dir = target.is_dir();
                    self.custom_paths = vec![target.clone()];
                    self.custom_path_dirs = vec![(target, is_dir)];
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

    fn handle_daemon_inbound(&mut self, inbound: DaemonInbound, cx: &mut Context<Self>) {
        match inbound {
            DaemonInbound::Message(ServerMessage::Engine { status }) => {
                self.apply_engine_status(status, cx);
            }
            DaemonInbound::Message(ServerMessage::Scan { event }) => {
                self.handle_scan_message(ScanMessage::Event(event), cx);
            }
            DaemonInbound::Message(ServerMessage::ScanState { scan }) => {
                self.apply_scan_state(scan);
            }
            DaemonInbound::Message(ServerMessage::Status { engine, system }) => {
                self.system = system;
                self.apply_engine_status(engine, cx);
            }
            DaemonInbound::Message(ServerMessage::Settings { settings }) => {
                let loaded_before = self.settings_loaded;
                apply_loaded_settings(
                    &mut self.settings,
                    &mut self.settings_confirmed,
                    self.settings_touched,
                    loaded_before,
                    self.settings_saved_revision.is_some(),
                    settings,
                );
                self.settings_loaded = true;
            }
            DaemonInbound::Message(ServerMessage::Error { message }) => {
                let s = self.strings();
                let text = fmt(s.daemon_error, &[("error", &message)]);
                self.push_toast(text, ToastKind::Error, cx);
            }
            DaemonInbound::Message(ServerMessage::History { reports }) => {
                if self.events.is_empty() {
                    self.events = reports
                        .iter()
                        .take(8)
                        .map(|report| EventItem {
                            at: report.finished_at,
                            kind: event_kind_from_report(report),
                        })
                        .collect();
                }
                self.history = reports;
            }
            DaemonInbound::Message(ServerMessage::QuarantineList { entries }) => {
                self.quarantine_entries = entries;
            }
            DaemonInbound::Message(ServerMessage::Reports { reports }) => {
                self.system_reports = reports;
            }
            DaemonInbound::Message(ServerMessage::Realtime { event }) => {
                let s = self.strings();
                match event {
                    RealtimeEvent::Quarantined {
                        file_name: name, ..
                    } => {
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
            DaemonInbound::SettingsOutcome {
                revision,
                settings,
                result,
            } => match result {
                Ok(()) => {
                    self.settings_confirmed = settings;
                    self.settings_saved_revision = Some(revision);
                }
                Err(error) => {
                    if revision == self.settings_revision {
                        self.settings = self.settings_confirmed.clone();
                        let s = self.strings();
                        let text = fmt(s.settings_save_failed, &[("error", &error)]);
                        self.push_toast(text, ToastKind::Error, cx);
                    }
                }
            },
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

    pub fn is_cancelling(&self) -> bool {
        self.scan_cancelling && self.scan.is_scanning()
    }

    pub fn is_updating(&self) -> bool {
        matches!(self.update, UpdateState::Running(_))
    }

    pub fn engine_ready(&self) -> bool {
        matches!(self.engine, EngineState::Ready(_))
    }

    pub fn loading_text(&self, s: &Strings) -> String {
        match &self.engine {
            EngineState::Loading {
                percent: Some(percent),
            } => {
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
        self.custom_path_dirs.retain(|(item, _)| item != path);
        cx.notify();
    }

    pub fn custom_path_is_dir(&self, path: &Path) -> bool {
        self.custom_path_dirs
            .iter()
            .find_map(|(item, is_dir)| (item == path).then_some(*is_dir))
            .unwrap_or(false)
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
            ScanScope::Quick => self.quick_scan_targets.clone(),
            ScanScope::Home => vec![home_dir()],
            ScanScope::Full => vec![PathBuf::from("/")],
            ScanScope::Custom => self.custom_paths.clone(),
        };
        if targets.is_empty() {
            let text = self.strings().scan_targets_invalid;
            self.push_toast(text, ToastKind::Error, cx);
            return;
        }
        let id = new_scan_id();
        let mut config = ScanConfig::from(&self.settings.scan);
        if self.scan_scope == ScanScope::Quick {
            config = config.with_quick_scan_excludes();
        } else if self.scan_scope == ScanScope::Full {
            config = config.with_full_scan_excludes();
        }
        self.current_scan_id = Some(id.clone());
        self.scan_cancelling = false;
        self.scan = ScanRuntime::Preparing {
            targets: targets.clone(),
        };
        cx.notify();

        let socket = self.socket_path.clone();
        let request_id = id.clone();
        let request = Request::Scan {
            id,
            targets,
            config,
        };
        let (tx, rx) = unbounded::<ScanMessage>();
        std::thread::spawn(move || {
            let message = match daemon_client::request_once(&socket, &request) {
                Ok(ServerMessage::Ack) => return,
                Ok(ServerMessage::Error { message }) => ScanMessage::Failed(message),
                Ok(other) => ScanMessage::Failed(unexpected_response(&other)),
                Err(error) => ScanMessage::Failed(format!("daemon unavailable: {error}")),
            };
            let _ = tx.try_send(message);
        });

        cx.spawn(async move |this, cx| {
            if let Ok(message) = rx.recv().await {
                let _ = this.update(cx, |app, cx| {
                    if app.current_scan_id.as_deref() == Some(request_id.as_str()) {
                        app.handle_scan_message(message, cx);
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }

    fn apply_scan_state(&mut self, scan: Option<ActiveScanInfo>) {
        match scan {
            Some(info) => {
                self.current_scan_id = Some(info.id.clone());
                self.scan_cancelling = false;
                self.scan = scan_runtime_from_info(&info);
            }
            None => {
                if self.scan.is_scanning() || self.current_scan_id.is_some() {
                    self.current_scan_id = None;
                    self.scan_cancelling = false;
                    self.scan = ScanRuntime::Idle;
                    self.refresh_history();
                }
            }
        }
    }

    fn handle_scan_message(&mut self, message: ScanMessage, cx: &mut Context<Self>) {
        match message {
            ScanMessage::Event(event) => match event {
                ScanEvent::Preparing { targets } => {
                    if matches!(self.scan, ScanRuntime::Preparing { .. }) {
                        self.scan = ScanRuntime::Preparing { targets };
                    }
                }
                ScanEvent::Started { total_files, .. } => {
                    if let ScanRuntime::Running(run) = &mut self.scan {
                        run.total = total_files;
                    } else {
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
                        run.push_detection(detection);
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
                self.scan_cancelling = false;
                let s = self.strings();
                let toast_text = fmt(s.scan_failed, &[("error", &message)]);
                self.scan = ScanRuntime::Failed(message);
                self.push_event(EventKind::ScanFailed, cx);
                self.push_toast(toast_text, ToastKind::Error, cx);
            }
        }
    }

    fn finish_scan(&mut self, report: ScanReport, cx: &mut Context<Self>) {
        self.history.retain(|item| item.id != report.id);
        self.history.insert(0, report.clone());
        self.events.insert(
            0,
            EventItem {
                at: report.finished_at,
                kind: event_kind_from_report(&report),
            },
        );
        self.events.truncate(60);
        self.current_scan_id = None;
        self.scan_cancelling = false;
        let status = report.status;
        let threats = report.detections.len();
        let files = report.files_scanned;
        let errors = report.errors;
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
            ScanStatus::CompletedWithErrors => {
                let body = fmt(
                    s.scan_done_completed_with_errors,
                    &[
                        ("files", &files.to_string()),
                        ("errors", &errors.to_string()),
                    ],
                );
                self.send_notification(body);
            }
            ScanStatus::Cancelled | ScanStatus::Failed => {}
        }
        self.refresh_history();
        cx.notify();
    }

    pub fn cancel_scan(&mut self, cx: &mut Context<Self>) {
        if self.scan_cancelling {
            return;
        }
        if let Some(id) = &self.current_scan_id {
            self.scan_cancelling = true;
            let socket = self.socket_path.clone();
            let id = id.clone();
            std::thread::spawn(move || {
                let _ = daemon_client::request_once_timeout(
                    &socket,
                    &Request::Cancel { id },
                    Duration::from_secs(5),
                );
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
            let _ = stream.set_read_timeout(Some(UPDATE_READ_TIMEOUT));
            let _ = stream.set_write_timeout(Some(REQUEST_WRITE_TIMEOUT));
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
                        let _ =
                            tx.try_send(UpdateMessage::Finished(Err(stream_error_text(&error))));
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
                self.request_daemon(Request::Status);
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
        std::thread::spawn(move || {
            #[cfg(target_os = "macos")]
            {
                static APPLICATION: std::sync::OnceLock<()> = std::sync::OnceLock::new();
                APPLICATION.get_or_init(|| {
                    let _ = notify_rust::set_application(rustyclam_protocol::notifications::APP_ID);
                });
            }
            let mut notification = notify_rust::Notification::new();
            notification
                .appname("RustyClam")
                .summary("RustyClam")
                .body(&body)
                .timeout(notify_rust::Timeout::Milliseconds(6000));
            #[cfg(target_os = "windows")]
            notification.app_id(rustyclam_protocol::notifications::APP_ID);
            let _ = notification.show();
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

    fn request_daemon(&self, request: Request) {
        let Some(tx) = self.inbound_tx.clone() else {
            return;
        };
        let socket = self.socket_path.clone();
        std::thread::spawn(move || {
            if let Ok(message) = daemon_client::request_once(&socket, &request) {
                let _ = tx.try_send(DaemonInbound::Message(message));
            }
        });
    }

    pub fn refresh_quarantine(&mut self) {
        self.request_daemon(Request::QuarantineList);
    }

    fn refresh_history(&mut self) {
        self.request_daemon(Request::HistoryList);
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
        match dialog.action {
            ConfirmAction::ClearHistory => {
                self.clear_history(cx);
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

    fn clear_history(&mut self, cx: &mut Context<Self>) {
        let socket = self.socket_path.clone();
        let (tx, rx) = unbounded::<Result<(), String>>();
        std::thread::spawn(move || {
            let result = request_ack(&socket, &Request::HistoryClear);
            let _ = tx.try_send(result);
        });
        cx.spawn(async move |this, cx| {
            if let Ok(result) = rx.recv().await {
                let _ = this.update(cx, |app, cx| {
                    let s = app.strings();
                    match result {
                        Ok(()) => {
                            app.history.clear();
                            app.push_toast(s.history_cleared_toast, ToastKind::Success, cx);
                        }
                        Err(error) => {
                            app.push_toast(error, ToastKind::Error, cx);
                        }
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn run_background_action(&mut self, action: BackgroundAction, cx: &mut Context<Self>) {
        let socket = self.socket_path.clone();
        let (tx, rx) = unbounded::<BackgroundOutcome>();
        std::thread::spawn(move || {
            let outcome = match action {
                BackgroundAction::Quarantine {
                    path,
                    signature,
                    file_name,
                } => {
                    let result = quarantine_add(&socket, &path, &signature);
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
                        let result = quarantine_add(&socket, &detection.path, &detection.signature);
                        results.push((detection.path, detection.signature, name, result));
                    }
                    BackgroundOutcome::QuarantineAll { results }
                }
                BackgroundAction::Restore { id, file_name } => {
                    let result = quarantine_restore(&socket, &id);
                    BackgroundOutcome::Restore { file_name, result }
                }
                BackgroundAction::Delete { id, file_name } => {
                    let result = quarantine_delete(&socket, &id);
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
                        self.refresh_history();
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
                if moved > 0 {
                    self.refresh_history();
                }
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
        let matches =
            |detection: &Detection| detection.path == path && detection.signature == signature;
        match &mut self.scan {
            ScanRuntime::Running(run) => {
                run.detections.retain(|detection| !matches(detection));
            }
            ScanRuntime::Finished(report) => {
                remove_detection_from_reports(std::slice::from_mut(report), path, signature);
            }
            _ => {}
        }
        remove_detection_from_reports(&mut self.history, path, signature);
    }

    pub fn mutate_settings(
        &mut self,
        cx: &mut Context<Self>,
        mutate: impl FnOnce(&mut AppSettings),
    ) {
        mutate(&mut self.settings);
        self.settings_touched = true;
        self.settings_revision = self.settings_revision.wrapping_add(1);
        let revision = self.settings_revision;
        let snapshot = self.settings.clone();
        let sent = self.settings_tx.as_ref().is_some_and(|tx| {
            tx.try_send(SettingsSaveRequest {
                revision,
                settings: snapshot,
            })
            .is_ok()
        });
        if !sent {
            self.settings = self.settings_confirmed.clone();
            let s = self.strings();
            let text = fmt(
                s.settings_save_failed,
                &[("error", "settings worker unavailable")],
            );
            self.push_toast(text, ToastKind::Error, cx);
        }
        cx.notify();
    }

    pub fn set_language(&mut self, language: Language, cx: &mut Context<Self>) {
        self.mutate_settings(cx, |settings| settings.language = language);
    }

    pub fn set_theme(&mut self, theme: ThemeMode, cx: &mut Context<Self>) {
        self.mutate_settings(cx, |settings| settings.theme = theme);
    }

    pub fn toggle_notifications(&mut self, cx: &mut Context<Self>) {
        self.mutate_settings(cx, |settings| {
            settings.notifications = !settings.notifications
        });
    }

    pub fn toggle_realtime(&mut self, cx: &mut Context<Self>) {
        self.mutate_settings(cx, |settings| {
            settings.realtime_protection = !settings.realtime_protection
        });
    }

    pub fn toggle_autostart(&mut self, cx: &mut Context<Self>) {
        self.mutate_settings(cx, |settings| settings.autostart = !settings.autostart);
    }

    pub fn toggle_auto_update(&mut self, cx: &mut Context<Self>) {
        self.mutate_settings(cx, |settings| settings.auto_update = !settings.auto_update);
    }

    pub fn toggle_archives(&mut self, cx: &mut Context<Self>) {
        self.mutate_settings(cx, |settings| {
            settings.scan.scan_archives = !settings.scan.scan_archives
        });
    }

    pub fn toggle_heuristic(&mut self, cx: &mut Context<Self>) {
        self.mutate_settings(cx, |settings| {
            settings.scan.heuristic = !settings.scan.heuristic
        });
    }

    pub fn toggle_symlinks(&mut self, cx: &mut Context<Self>) {
        self.mutate_settings(cx, |settings| {
            settings.scan.follow_symlinks = !settings.scan.follow_symlinks
        });
    }

    pub fn adjust_max_file_size(&mut self, direction: i32, cx: &mut Context<Self>) {
        const PRESETS: [u64; 9] = [10, 25, 50, 100, 250, 500, 1000, 2048, 4096];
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
    }

    pub fn adjust_scan_threads(&mut self, direction: i32, cx: &mut Context<Self>) {
        let max = max_threads() as i32;
        self.mutate_settings(cx, |settings| {
            let next = (settings.scan_threads as i32 + direction).clamp(1, max);
            settings.scan_threads = next as u32;
        });
    }

    pub fn adjust_realtime_threads(&mut self, direction: i32, cx: &mut Context<Self>) {
        let max = max_threads() as i32;
        self.mutate_settings(cx, |settings| {
            let next = (settings.realtime_threads as i32 + direction).clamp(1, max);
            settings.realtime_threads = next as u32;
        });
    }

    pub fn remove_exclude(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.mutate_settings(cx, |settings| {
            settings.scan.exclude_paths.retain(|item| item != &path)
        });
    }

    pub fn reset_database_path(&mut self, cx: &mut Context<Self>) {
        if self.settings.database_path.is_some() {
            self.mutate_settings(cx, |settings| settings.database_path = None);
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
                if current.is_dir() {
                    current
                } else {
                    home_dir()
                }
            }
        };
        self.picker = Some(PickerState::pending(purpose, start));
        self.start_picker_load(cx);
        cx.notify();
    }

    fn start_picker_load(&mut self, cx: &mut Context<Self>) {
        let Some(picker) = &mut self.picker else {
            return;
        };
        let load = picker.begin_reload();
        let load_dir = load.dir.clone();
        let (tx, rx) = unbounded::<Result<Vec<PickerEntry>, String>>();
        std::thread::spawn(move || {
            let result = load_entries(load.purpose, &load.dir);
            let _ = tx.try_send(result);
        });
        cx.spawn(async move |this, cx| {
            if let Ok(result) = rx.recv().await {
                let _ = this.update(cx, |app, cx| {
                    if let Some(picker) = &mut app.picker
                        && picker.current_dir == load_dir
                    {
                        picker.apply_reload(load.id, result);
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn close_picker(&mut self, cx: &mut Context<Self>) {
        self.picker = None;
        cx.notify();
    }

    pub fn picker_navigate(&mut self, dir: PathBuf, cx: &mut Context<Self>) {
        if let Some(picker) = &mut self.picker {
            picker.current_dir = dir;
            picker.selected_file = None;
            self.start_picker_load(cx);
            cx.notify();
        }
    }

    pub fn picker_go_up(&mut self, cx: &mut Context<Self>) {
        let parent = self
            .picker
            .as_ref()
            .and_then(|picker| picker.current_dir.parent().map(Path::to_path_buf));
        if let Some(parent) = parent
            && let Some(picker) = &mut self.picker
        {
            picker.current_dir = parent;
            picker.selected_file = None;
            self.start_picker_load(cx);
            cx.notify();
        }
    }

    pub fn picker_go_home(&mut self, cx: &mut Context<Self>) {
        if self.picker.is_some() {
            if let Some(picker) = &mut self.picker {
                picker.current_dir = home_dir();
                picker.selected_file = None;
            }
            self.start_picker_load(cx);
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
                        let is_dir = path.is_dir();
                        self.custom_paths.push(path.clone());
                        self.custom_path_dirs.push((path, is_dir));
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
                self.mutate_settings(cx, |settings| settings.database_path = Some(path));
            }
        }
        cx.notify();
    }

    pub fn quick_scan_paths(&self) -> Vec<PathBuf> {
        self.quick_scan_targets.clone()
    }

    pub fn home_scan_path(&self) -> PathBuf {
        home_dir()
    }
}

pub fn event_kind_from_report(report: &ScanReport) -> EventKind {
    match report.status {
        ScanStatus::Clean => EventKind::ScanClean,
        ScanStatus::ThreatsFound => EventKind::ScanThreats {
            count: report.detections.len(),
        },
        ScanStatus::CompletedWithErrors => EventKind::ScanCompletedWithErrors,
        ScanStatus::Cancelled => EventKind::ScanCancelled,
        ScanStatus::Failed => EventKind::ScanFailed,
    }
}

fn next_backoff(current: Duration) -> Duration {
    std::cmp::min(current * 2, MAX_RECONNECT_BACKOFF)
}

fn stream_error_text(error: &io::Error) -> String {
    if matches!(
        error.kind(),
        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
    ) {
        String::from("daemon response timed out")
    } else {
        error.to_string()
    }
}

fn apply_loaded_settings(
    settings: &mut AppSettings,
    confirmed: &mut AppSettings,
    touched: bool,
    loaded_before: bool,
    has_confirmed_save: bool,
    incoming: AppSettings,
) -> bool {
    if !touched {
        *settings = incoming.clone();
        *confirmed = incoming;
        true
    } else {
        if !loaded_before && !has_confirmed_save {
            *confirmed = incoming;
        }
        false
    }
}

fn remove_detection_from_reports(reports: &mut [ScanReport], path: &Path, signature: &str) {
    for report in reports {
        let before = report.detections.len();
        report
            .detections
            .retain(|detection| !(detection.path == path && detection.signature == signature));
        if report.detections.len() != before
            && report.status == ScanStatus::ThreatsFound
            && report.detections.is_empty()
        {
            report.status = ScanStatus::Clean;
        }
    }
}

fn request_parse<T>(
    socket: &Path,
    request: &Request,
    parse: fn(ServerMessage) -> Result<T, String>,
) -> Result<T, String> {
    daemon_client::request_once(socket, request)
        .map_err(|error| error.to_string())
        .and_then(parse)
}

fn request_ack(socket: &Path, request: &Request) -> Result<(), String> {
    request_parse(socket, request, parse_ack_response)
}

fn response_kind(response: &ServerMessage) -> &'static str {
    match response {
        ServerMessage::Engine { .. } => "engine",
        ServerMessage::Status { .. } => "status",
        ServerMessage::Scan { .. } => "scan",
        ServerMessage::ScanState { .. } => "scan_state",
        ServerMessage::UpdateProgress { .. } => "update_progress",
        ServerMessage::UpdateFinished { .. } => "update_finished",
        ServerMessage::Realtime { .. } => "realtime",
        ServerMessage::Settings { .. } => "settings",
        ServerMessage::QuarantineList { .. } => "quarantine_list",
        ServerMessage::QuarantineAdded { .. } => "quarantine_added",
        ServerMessage::QuarantineRestored { .. } => "quarantine_restored",
        ServerMessage::History { .. } => "history",
        ServerMessage::Reports { .. } => "reports",
        ServerMessage::Verdict { .. } => "verdict",
        ServerMessage::Ack => "ack",
        ServerMessage::Error { .. } => "error",
    }
}

fn unexpected_response(response: &ServerMessage) -> String {
    format!("unexpected daemon response: {}", response_kind(response))
}

fn parse_ack_response(response: ServerMessage) -> Result<(), String> {
    match response {
        ServerMessage::Ack => Ok(()),
        ServerMessage::Error { message } => Err(message),
        other => Err(unexpected_response(&other)),
    }
}

fn parse_quarantine_added_response(response: ServerMessage) -> Result<(), String> {
    match response {
        ServerMessage::QuarantineAdded { .. } => Ok(()),
        ServerMessage::Error { message } => Err(message),
        other => Err(unexpected_response(&other)),
    }
}

fn parse_quarantine_restored_response(response: ServerMessage) -> Result<PathBuf, String> {
    match response {
        ServerMessage::QuarantineRestored { path } => Ok(path),
        ServerMessage::Error { message } => Err(message),
        other => Err(unexpected_response(&other)),
    }
}

fn quarantine_add(socket: &Path, path: &Path, signature: &str) -> Result<(), String> {
    request_parse(
        socket,
        &Request::QuarantineAdd {
            path: path.to_path_buf(),
            signature: signature.to_string(),
        },
        parse_quarantine_added_response,
    )
}

fn quarantine_restore(socket: &Path, id: &str) -> Result<PathBuf, String> {
    request_parse(
        socket,
        &Request::QuarantineRestore { id: id.to_string() },
        parse_quarantine_restored_response,
    )
}

fn quarantine_delete(socket: &Path, id: &str) -> Result<(), String> {
    request_ack(socket, &Request::QuarantineDelete { id: id.to_string() })
}

impl Render for RustyClamApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::views::render_root(self, window, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    fn temp_root(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "rustyclam-app-{}-{}-{}",
            name,
            std::process::id(),
            rand::random::<u64>()
        ))
    }

    fn report_with(status: ScanStatus) -> ScanReport {
        ScanReport {
            id: String::from("scan-test"),
            started_at: Utc::now(),
            finished_at: Utc::now(),
            duration_ms: 10,
            targets: vec![PathBuf::from("/tmp")],
            files_scanned: 5,
            bytes_scanned: 100,
            detections: Vec::new(),
            errors: if status == ScanStatus::CompletedWithErrors {
                2
            } else {
                0
            },
            status,
            engine_version: String::from("1.0"),
            database_version: String::from("1"),
            signatures: 1,
        }
    }

    #[test]
    fn event_kind_maps_all_scan_statuses() {
        assert!(matches!(
            event_kind_from_report(&report_with(ScanStatus::Clean)),
            EventKind::ScanClean
        ));
        assert!(matches!(
            event_kind_from_report(&report_with(ScanStatus::ThreatsFound)),
            EventKind::ScanThreats { count: 0 }
        ));
        assert!(matches!(
            event_kind_from_report(&report_with(ScanStatus::CompletedWithErrors)),
            EventKind::ScanCompletedWithErrors
        ));
        assert!(matches!(
            event_kind_from_report(&report_with(ScanStatus::Cancelled)),
            EventKind::ScanCancelled
        ));
        assert!(matches!(
            event_kind_from_report(&report_with(ScanStatus::Failed)),
            EventKind::ScanFailed
        ));
    }

    #[test]
    fn scan_runtime_from_snapshot_restores_progress_and_detections() {
        let detection = Detection {
            path: PathBuf::from("/tmp/eicar.com"),
            signature: String::from("Eicar-Test-Signature"),
        };
        let info = ActiveScanInfo {
            id: String::from("scan-42"),
            targets: vec![PathBuf::from("/tmp")],
            total_files: Some(100),
            done: 40,
            bytes: 2048,
            current: PathBuf::from("/tmp/file"),
            detections: vec![detection.clone(), detection.clone()],
            errors: 2,
        };
        let runtime = scan_runtime_from_info(&info);
        match runtime {
            ScanRuntime::Running(run) => {
                assert_eq!(run.total, 100);
                assert_eq!(run.done, 40);
                assert_eq!(run.bytes, 2048);
                assert_eq!(run.current, PathBuf::from("/tmp/file"));
                assert_eq!(run.errors, 2);
                assert_eq!(run.detections.len(), 1);
                assert_eq!(run.detections[0], detection);
            }
            _ => panic!("expected running scan state"),
        }
        let preparing_info = ActiveScanInfo {
            total_files: None,
            ..info
        };
        assert!(matches!(
            scan_runtime_from_info(&preparing_info),
            ScanRuntime::Preparing { targets } if targets == vec![PathBuf::from("/tmp")]
        ));
    }

    #[test]
    fn ui_lock_is_exclusive_and_uses_private_permissions() {
        let root = temp_root("lock");
        let paths = AppPaths::with_root(root.clone());
        let first = acquire_ui_lock(&paths).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(paths.ui_lock_path())
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o600);
        }
        let second = acquire_ui_lock(&paths).unwrap_err();
        assert_eq!(second.kind(), io::ErrorKind::WouldBlock);
        drop(first);
        let third = acquire_ui_lock(&paths).unwrap();
        drop(third);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn database_staleness_checks_age_not_auto_update() {
        let mut system = SystemStatus {
            database_age_secs: Some(STALE_DATABASE_AGE_SECS),
            auto_update: true,
            ..SystemStatus::default()
        };
        assert!(!database_is_stale(&system));
        system.database_age_secs = Some(STALE_DATABASE_AGE_SECS + 1);
        assert!(database_is_stale(&system));
        system.auto_update = false;
        assert!(database_is_stale(&system));
        system.database_age_secs = Some(STALE_DATABASE_AGE_SECS);
        assert!(!database_is_stale(&system));
        system.database_age_secs = None;
        assert!(!database_is_stale(&system));
        system.auto_update = false;
        assert!(!database_is_stale(&system));
    }

    #[test]
    fn strict_response_parsers_reject_unexpected_messages() {
        assert_eq!(parse_ack_response(ServerMessage::Ack), Ok(()));
        assert_eq!(
            parse_ack_response(ServerMessage::Error {
                message: String::from("nope")
            }),
            Err(String::from("nope"))
        );
        assert!(
            parse_ack_response(ServerMessage::History {
                reports: Vec::new()
            })
            .is_err()
        );

        assert_eq!(
            parse_quarantine_added_response(ServerMessage::QuarantineAdded {
                entry: QuarantineEntry {
                    id: String::from("id"),
                    original_path: PathBuf::from("/tmp/x"),
                    file_name: String::from("x"),
                    signature: String::from("Sig"),
                    quarantined_at: Utc::now(),
                    size_bytes: 1,
                    sha256: String::from("hash"),
                    original_mode: None,
                    original_mtime: None,
                }
            }),
            Ok(())
        );
        assert!(parse_quarantine_added_response(ServerMessage::Ack).is_err());

        let restored = parse_quarantine_restored_response(ServerMessage::QuarantineRestored {
            path: PathBuf::from("/tmp/restored"),
        });
        assert_eq!(restored, Ok(PathBuf::from("/tmp/restored")));
        assert!(parse_quarantine_restored_response(ServerMessage::Ack).is_err());
        assert_eq!(
            parse_quarantine_restored_response(ServerMessage::Error {
                message: String::from("missing")
            }),
            Err(String::from("missing"))
        );
    }

    #[test]
    fn remove_detection_updates_history_and_verdict_status() {
        let path = PathBuf::from("/tmp/bad.bin");
        let other = PathBuf::from("/tmp/other.bin");
        let mut report = report_with(ScanStatus::ThreatsFound);
        report.detections = vec![
            Detection {
                path: path.clone(),
                signature: String::from("Sig.A"),
            },
            Detection {
                path: other.clone(),
                signature: String::from("Sig.B"),
            },
        ];
        let mut reports = vec![report.clone()];
        remove_detection_from_reports(&mut reports, &path, "Sig.A");
        assert_eq!(reports[0].detections.len(), 1);
        assert_eq!(reports[0].detections[0].path, other);
        assert_eq!(reports[0].status, ScanStatus::ThreatsFound);

        remove_detection_from_reports(&mut reports, &other, "Sig.B");
        assert!(reports[0].detections.is_empty());
        assert_eq!(reports[0].status, ScanStatus::Clean);

        remove_detection_from_reports(&mut reports, &other, "Sig.Missing");
        assert_eq!(report.detections.len(), 2);
    }

    #[test]
    fn loaded_settings_do_not_override_user_changes() {
        let mut settings = AppSettings {
            scan_threads: 7,
            ..AppSettings::default()
        };
        let mut confirmed = AppSettings::default();
        let incoming = AppSettings {
            scan_threads: 2,
            ..AppSettings::default()
        };

        let applied = apply_loaded_settings(
            &mut settings,
            &mut confirmed,
            true,
            false,
            false,
            incoming.clone(),
        );
        assert!(!applied);
        assert_eq!(settings.scan_threads, 7);
        assert_eq!(confirmed.scan_threads, 2);

        let saved = AppSettings {
            scan_threads: 5,
            ..AppSettings::default()
        };
        confirmed = saved.clone();
        let mut later = incoming.clone();
        later.scan_threads = 9;
        let applied = apply_loaded_settings(&mut settings, &mut confirmed, true, true, true, later);
        assert!(!applied);
        assert_eq!(settings.scan_threads, 7);
        assert_eq!(confirmed.scan_threads, 5);

        let mut untouched = AppSettings::default();
        let mut untouched_confirmed = AppSettings::default();
        let applied = apply_loaded_settings(
            &mut untouched,
            &mut untouched_confirmed,
            false,
            false,
            false,
            incoming.clone(),
        );
        assert!(applied);
        assert_eq!(untouched.scan_threads, 2);
        assert_eq!(untouched_confirmed.scan_threads, 2);
    }

    fn signal_roundtrip(command: &str) -> UiSignal {
        use std::io::Write;
        let root = temp_root("signal");
        std::fs::create_dir_all(&root).unwrap();
        let path = root.join("ui.sock");
        let listener = Listener::bind(&path).unwrap();
        let mut stream = Stream::connect(&path).unwrap();
        stream.write_all(command.as_bytes()).unwrap();
        stream.shutdown(std::net::Shutdown::Write).unwrap();
        let accepted = listener.accept().unwrap();
        let signal = read_ui_signal(accepted);
        drop(stream);
        let _ = std::fs::remove_dir_all(&root);
        signal
    }

    #[test]
    fn ui_signals_are_parsed_from_socket() {
        assert_eq!(signal_roundtrip("quit\n"), UiSignal::Quit);
        assert_eq!(signal_roundtrip("quit"), UiSignal::Quit);
        assert_eq!(signal_roundtrip("activate\n"), UiSignal::Activate);
        assert_eq!(signal_roundtrip("scan-quick\n"), UiSignal::QuickScan);
        assert_eq!(signal_roundtrip("unknown\n"), UiSignal::Activate);
    }

    #[test]
    fn stream_timeout_errors_are_formatted() {
        let timed_out = io::Error::new(io::ErrorKind::TimedOut, "raw timeout");
        assert_eq!(stream_error_text(&timed_out), "daemon response timed out");
        let would_block = io::Error::new(io::ErrorKind::WouldBlock, "raw block");
        assert_eq!(stream_error_text(&would_block), "daemon response timed out");
        let reset = io::Error::new(io::ErrorKind::ConnectionReset, "reset");
        assert_eq!(stream_error_text(&reset), "reset");
    }
}
