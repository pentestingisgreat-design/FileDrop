//! Application controller: startup, screen state, input handling and the TUI
//! event loop.

use std::io::{self, IsTerminal};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};
use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use crossterm::{execute, terminal};
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;
use tokio::sync::mpsc;
use tracing_appender::non_blocking::WorkerGuard;
use tracing_subscriber::EnvFilter;

use crate::config::Config;
use crate::error::{Error, Result};
use crate::network::{
    bind_ips, discovery, start_server_multi, tailscale, DiscoveryBoard, RunningServer,
    TailscaleState, TransferClient,
};
use crate::organizer::{execute, preview, Categorizer, JournalStore};
use crate::screens::{ConfirmKind, OrganizerScreen, SendScreen, SendStep, SortMode};
use crate::storage;
use crate::transfer::{
    new_handle, prepare_send, send_prepared, HistoryEntry, HistoryStore, SendOutcome, SendStatus,
    TransferStatus,
};
use crate::util;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Menu,
    Send,
    Receive,
    Organizer,
    History,
    Settings,
    About,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusKind {
    Info,
    Success,
    Error,
}

#[derive(Debug)]
pub struct SendReport {
    pub outcome: SendOutcome,
    pub peer: String,
    pub files: usize,
    pub bytes: u64,
    pub started: DateTime<Utc>,
}

#[derive(Debug)]
pub enum AppEvent {
    PairResult {
        device_id: String,
        result: std::result::Result<String, String>,
    },
    SendFinished(SendReport),
}

pub struct App {
    pub(crate) config: Config,
    pub(crate) config_path: PathBuf,
    pub(crate) screen: Screen,
    pub(crate) menu_index: usize,
    pub(crate) should_quit: bool,
    pub(crate) help_open: bool,
    pub(crate) help_scroll: usize,
    pub(crate) status: String,
    pub(crate) status_kind: StatusKind,
    status_until: Option<Instant>,
    pub(crate) device_name: String,
    pub(crate) device_id: String,
    /// Every address the receiver is reachable on, best first. Shared with the
    /// network monitor so the UI follows Wi-Fi/Ethernet changes.
    pub(crate) local_ips: Arc<Mutex<Vec<std::net::IpAddr>>>,
    pub(crate) server_error: Option<String>,
    pub(crate) fingerprint: Option<String>,
    pub(crate) receiver: Option<Arc<crate::network::server::ReceiverState>>,
    pub(crate) send: SendScreen,
    pub(crate) organizer: OrganizerScreen,
    pub(crate) history: HistoryStore,
    pub(crate) journal: JournalStore,
    pub(crate) receive_selected: usize,
    pub(crate) history_selected: usize,
    pub(crate) settings_selected: usize,
    pub(crate) board: Arc<DiscoveryBoard>,
    pub(crate) tailscale: TailscaleState,
    events_tx: mpsc::UnboundedSender<AppEvent>,
    events_rx: mpsc::UnboundedReceiver<AppEvent>,
    runtime: tokio::runtime::Runtime,
    pub(crate) server: Option<Arc<RunningServer>>,
    shutdown: Arc<AtomicBool>,
    _log_guard: Option<WorkerGuard>,
}

impl App {
    pub fn new(config_override: Option<PathBuf>) -> Result<Self> {
        let config_path = config_override.unwrap_or_else(Config::default_path);
        let config = Config::load_or_create(&config_path)?;
        let log_guard = init_logging(&config);
        config.ensure_runtime_dirs()?;

        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .worker_threads(2)
            .build()
            .map_err(|e| Error::other(format!("cannot start async runtime: {e}")))?;

        let device_id = storage::device_id()?;
        let device_name = util::hostname();
        let board = Arc::new(DiscoveryBoard::new(device_id.clone()));
        let shutdown = Arc::new(AtomicBool::new(false));
        let (events_tx, events_rx) = mpsc::unbounded_channel();

        let mut receiver = None;
        let mut server: Option<Arc<RunningServer>> = None;
        let mut fingerprint = None;
        let local_ips = Arc::new(Mutex::new(Vec::new()));
        let mut server_error = None;
        let tailscale_state = if config.tailscale_enabled {
            tailscale::detect()
        } else {
            TailscaleState::default()
        };

        {
            let _enter = runtime.enter();
            match bind_ips(
                config.network_interface.as_deref(),
                config.tailscale_enabled,
            ) {
                Ok(ips) => {
                    if let Ok(mut guard) = local_ips.lock() {
                        *guard = ips.clone();
                    }
                    match crate::network::load_or_create_identity(&storage::identity_dir()) {
                        Ok(identity) => {
                            fingerprint = Some(identity.fingerprint.clone());
                            match start_server_multi(
                                device_id.clone(),
                                device_name.clone(),
                                identity,
                                ips,
                                config.listen_port,
                                config.clone(),
                                storage::history_path(),
                            ) {
                                Ok(running) => {
                                    let state = running.state.clone();
                                    let reply = state.discovery_reply();
                                    let sd = shutdown.clone();
                                    let discovery_port = config.discovery_port;
                                    runtime.spawn(async move {
                                        if let Err(err) =
                                            discovery::run_responder(reply, discovery_port, sd)
                                                .await
                                        {
                                            tracing::warn!(error = %err, "discovery responder stopped");
                                        }
                                    });
                                    let running = Arc::new(running);
                                    spawn_network_monitor(
                                        &runtime,
                                        running.clone(),
                                        local_ips.clone(),
                                        config.network_interface.clone(),
                                        config.tailscale_enabled,
                                        shutdown.clone(),
                                    );
                                    receiver = Some(state);
                                    server = Some(running);
                                }
                                Err(err) => {
                                    server_error = Some(err.to_string());
                                    tracing::error!(error = %err, "receiver server failed to start");
                                }
                            }
                        }
                        Err(err) => {
                            server_error = Some(format!("TLS identity unavailable: {err}"));
                        }
                    }
                }
                Err(err) => {
                    server_error = Some(err.to_string());
                }
            }

            let board_task = board.clone();
            let sd = shutdown.clone();
            let discovery_port = config.discovery_port;
            runtime.spawn(async move {
                loop {
                    if sd.load(Ordering::Relaxed) {
                        break;
                    }
                    if let Err(err) =
                        discovery::run_scanner(board_task.clone(), discovery_port, sd.clone()).await
                    {
                        tracing::warn!(error = %err, "discovery scanner stopped; retrying");
                        tokio::time::sleep(Duration::from_secs(3)).await;
                    }
                }
            });

            if config.tailscale_enabled {
                let board_task = board.clone();
                let sd = shutdown.clone();
                let discovery_port = config.discovery_port;
                let manual = config.tailnet_peers.clone();
                runtime.spawn(async move {
                    loop {
                        if sd.load(Ordering::Relaxed) {
                            break;
                        }
                        if let Err(err) = discovery::run_tailnet_prober(
                            board_task.clone(),
                            discovery_port,
                            manual.clone(),
                            sd.clone(),
                        )
                        .await
                        {
                            tracing::warn!(error = %err, "tailnet discovery stopped; retrying");
                            tokio::time::sleep(Duration::from_secs(5)).await;
                        }
                    }
                });
            }
        }

        let history = HistoryStore::load(storage::history_path());
        let journal = JournalStore::load(storage::journal_path());
        let send = SendScreen::new(&config.downloads_dir);
        let status = match &server_error {
            Some(err) => format!("Receiver unavailable: {err}"),
            None => "Ready".to_string(),
        };
        let status_kind = if server_error.is_some() {
            StatusKind::Error
        } else {
            StatusKind::Info
        };
        Ok(Self {
            config_path,
            config,
            screen: Screen::Menu,
            menu_index: 0,
            should_quit: false,
            help_open: false,
            help_scroll: 0,
            status,
            status_kind,
            status_until: None,
            device_name,
            device_id,
            local_ips,
            server_error,
            fingerprint,
            receiver,
            send,
            organizer: OrganizerScreen::default(),
            history,
            journal,
            receive_selected: 0,
            history_selected: 0,
            settings_selected: 0,
            board,
            tailscale: tailscale_state,
            events_tx,
            events_rx,
            runtime,
            server,
            shutdown,
            _log_guard: log_guard,
        })
    }

    /// Best address other devices can reach this machine on.
    pub(crate) fn primary_ip(&self) -> Option<std::net::IpAddr> {
        self.local_ips
            .lock()
            .ok()
            .and_then(|guard| guard.first().copied())
    }

    pub fn run(mut self) -> Result<()> {
        if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
            return Err(Error::other(
                "mvFile requires an interactive terminal (stdin and stdout must be a TTY)",
            ));
        }
        terminal::enable_raw_mode()?;
        let mut stdout = io::stdout();
        execute!(
            stdout,
            terminal::EnterAlternateScreen,
            crossterm::cursor::Hide
        )?;
        let backend = CrosstermBackend::new(stdout);
        let mut terminal = Terminal::new(backend)?;
        terminal.clear()?;

        let original_hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let _ = terminal::disable_raw_mode();
            let _ = execute!(
                io::stdout(),
                terminal::LeaveAlternateScreen,
                crossterm::cursor::Show
            );
            original_hook(info);
        }));

        let result = self.event_loop(&mut terminal);

        terminal::disable_raw_mode()?;
        execute!(
            terminal.backend_mut(),
            terminal::LeaveAlternateScreen,
            crossterm::cursor::Show
        )?;
        terminal.show_cursor()?;
        if self.server.is_some() {
            self.quit();
        }
        result
    }

    fn event_loop(&mut self, terminal: &mut Terminal<CrosstermBackend<io::Stdout>>) -> Result<()> {
        while !self.should_quit {
            while let Ok(event) = self.events_rx.try_recv() {
                self.handle_event(event);
            }
            terminal.draw(|frame| crate::ui::render(frame, self))?;
            if event::poll(Duration::from_millis(80))? {
                if let Event::Key(key) = event::read()? {
                    if key.kind == KeyEventKind::Press {
                        self.handle_key(key);
                    }
                }
            }
            self.tick();
        }
        Ok(())
    }

    fn tick(&mut self) {
        if self.screen == Screen::Send && self.send.step == SendStep::Devices {
            self.send.sync_devices(self.board.snapshot());
        }
        if let Some(until) = self.status_until {
            if Instant::now() >= until {
                self.status.clear();
                self.status_until = None;
            }
        }
        let actionable = self.actionable_count();
        if self.receive_selected >= actionable {
            self.receive_selected = actionable.saturating_sub(1);
        }
    }

    fn actionable_count(&self) -> usize {
        self.receiver
            .as_ref()
            .map(|state| {
                state
                    .sessions_snapshot()
                    .iter()
                    .filter(|s| !s.status.is_terminal())
                    .count()
            })
            .unwrap_or(0)
    }

    fn set_status(&mut self, message: impl Into<String>, kind: StatusKind) {
        self.status = message.into();
        self.status_kind = kind;
        self.status_until = Some(Instant::now() + Duration::from_secs(6));
    }

    fn quit(&mut self) {
        self.should_quit = true;
        self.shutdown.store(true, Ordering::SeqCst);
        if let Some(cancel) = &self.send.cancel {
            cancel.store(true, Ordering::SeqCst);
        }
        if let Some(server) = &self.server {
            server.shutdown();
        }
    }

    fn handle_event(&mut self, event: AppEvent) {
        match event {
            AppEvent::PairResult { device_id, result } => {
                if self.send.step != SendStep::Pairing {
                    return;
                }
                let Some(device) = self.send.selected_device.clone() else {
                    return;
                };
                if device.id != device_id {
                    return;
                }
                match result {
                    Ok(token) => {
                        self.send.on_paired(device, token);
                        self.set_status("Paired. Choose files to send.", StatusKind::Success);
                    }
                    Err(message) => {
                        self.send.on_pair_failed(message.clone());
                        self.set_status(message, StatusKind::Error);
                    }
                }
            }
            AppEvent::SendFinished(report) => {
                let status = match report.outcome.status {
                    SendStatus::Completed => StatusKind::Success,
                    _ => StatusKind::Error,
                };
                if report.outcome.status != SendStatus::Completed {
                    if let Some(progress) = &self.send.progress {
                        let mut p = progress
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner());
                        if p.error.is_none() && report.outcome.status != SendStatus::Cancelled {
                            p.error = Some(report.outcome.message.clone());
                        }
                        p.finished = true;
                    }
                }
                self.set_status(report.outcome.message.clone(), status);
                let transfer_status = match report.outcome.status {
                    SendStatus::Completed => TransferStatus::Completed,
                    SendStatus::Cancelled => TransferStatus::Cancelled,
                    SendStatus::Rejected => TransferStatus::Rejected,
                    SendStatus::Failed => TransferStatus::Failed,
                };
                let mut entry = HistoryEntry::new(
                    crate::transfer::Direction::Sent,
                    report.peer,
                    report.files,
                    report.bytes,
                    transfer_status,
                    report.started,
                );
                if report.outcome.status == SendStatus::Failed {
                    entry = entry.with_error(report.outcome.message.clone());
                }
                if let Err(err) = self.history.add(entry) {
                    tracing::warn!(error = %err, "could not record sent transfer");
                }
                self.send.on_finished(report.outcome);
            }
        }
    }

    fn handle_key(&mut self, key: KeyEvent) {
        if key.modifiers.contains(KeyModifiers::CONTROL)
            && matches!(key.code, KeyCode::Char('c') | KeyCode::Char('C'))
        {
            self.quit();
            return;
        }
        if matches!(key.code, KeyCode::F(1)) || key.code == KeyCode::Char('?') {
            self.help_open = !self.help_open;
            self.help_scroll = 0;
            return;
        }
        if self.help_open {
            match key.code {
                KeyCode::Esc => self.help_open = false,
                KeyCode::Up | KeyCode::Char('k') => {
                    self.help_scroll = self.help_scroll.saturating_sub(1);
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    self.help_scroll = (self.help_scroll + 1).min(80);
                }
                KeyCode::PageUp => {
                    self.help_scroll = self.help_scroll.saturating_sub(10);
                }
                KeyCode::PageDown => {
                    self.help_scroll = (self.help_scroll + 10).min(80);
                }
                _ => {}
            }
            return;
        }
        match self.screen {
            Screen::Menu => self.handle_menu_key(key),
            Screen::Send => self.handle_send_key(key),
            Screen::Receive => self.handle_receive_key(key),
            Screen::Organizer => self.handle_organizer_key(key),
            Screen::History => self.handle_history_key(key),
            Screen::Settings => self.handle_settings_key(key),
            Screen::About => {
                if matches!(key.code, KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q')) {
                    self.screen = Screen::Menu;
                }
            }
        }
    }

    fn handle_menu_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Up | KeyCode::Char('k') => {
                self.menu_index = self.menu_index.saturating_sub(1);
            }
            KeyCode::Down | KeyCode::Char('j') => {
                if self.menu_index < 6 {
                    self.menu_index += 1;
                }
            }
            KeyCode::Char('q') | KeyCode::Char('Q') => self.quit(),
            KeyCode::Char(d @ '1'..='6') => {
                let index = d as usize - '1' as usize;
                self.menu_index = index;
                self.open_menu_item();
            }
            KeyCode::Enter => self.open_menu_item(),
            _ => {}
        }
    }

    fn open_menu_item(&mut self) {
        match self.menu_index {
            0 => {
                self.screen = Screen::Send;
                if self.send.step == SendStep::Devices {
                    self.send.sync_devices(self.board.snapshot());
                }
            }
            1 => {
                self.screen = Screen::Receive;
                self.receive_selected = 0;
            }
            2 => {
                self.screen = Screen::Organizer;
                let config = self.config.organizer.clone();
                self.organizer
                    .ensure_scanned(&self.config.downloads_dir, &config);
            }
            3 => {
                self.screen = Screen::History;
                self.history_selected = 0;
            }
            4 => {
                self.screen = Screen::Settings;
                self.settings_selected = 0;
            }
            5 => self.screen = Screen::About,
            6 => self.quit(),
            _ => {}
        }
    }

    fn handle_send_key(&mut self, key: KeyEvent) {
        match self.send.step {
            SendStep::Devices => match key.code {
                KeyCode::Esc => self.screen = Screen::Menu,
                KeyCode::Up | KeyCode::Char('k') => {
                    self.send.device_index = self.send.device_index.saturating_sub(1);
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    let last = self.send.devices.len().saturating_sub(1);
                    self.send.device_index = (self.send.device_index + 1).min(last);
                }
                KeyCode::Enter => self.choose_send_device(),
                _ => {}
            },
            SendStep::Pairing => match key.code {
                KeyCode::Esc => self.send.back_from_pairing(),
                KeyCode::Backspace => self.send.pop_code_char(),
                KeyCode::Enter => self.begin_pair(),
                KeyCode::Char(c) => self.send.push_code_char(c),
                _ => {}
            },
            SendStep::Files => match key.code {
                KeyCode::Esc => {
                    self.send.step = SendStep::Devices;
                    self.send.paired = None;
                }
                KeyCode::Up | KeyCode::Char('k') => self.send.browser.move_up(),
                KeyCode::Down | KeyCode::Char('j') => self.send.browser.move_down(),
                KeyCode::Enter => self.send.browser.enter(),
                KeyCode::Char(' ') => self.send.browser.toggle_selected(),
                KeyCode::Backspace | KeyCode::Left => self.send.browser.go_parent(),
                KeyCode::Char('a') => self.send.browser.mark_all_files(),
                KeyCode::Char('A') => self.send.browser.mark_current_dir(),
                KeyCode::Char('u') => self.send.browser.unmark_all(),
                KeyCode::Char('h') => self.send.browser.toggle_hidden(),
                KeyCode::Char('c') => self.continue_send(),
                _ => {}
            },
            SendStep::Confirm => match key.code {
                KeyCode::Esc => self.send.step = SendStep::Files,
                KeyCode::Enter => self.begin_send(),
                _ => {}
            },
            SendStep::Transfer => match key.code {
                KeyCode::Char('c') => {
                    self.send.request_cancel();
                    self.set_status("Cancelling transfer…", StatusKind::Info);
                }
                KeyCode::Esc => self.screen = Screen::Menu,
                _ => {}
            },
            SendStep::Done => match key.code {
                KeyCode::Esc => self.screen = Screen::Menu,
                KeyCode::Enter => {
                    self.send.reset();
                    self.send.sync_devices(self.board.snapshot());
                }
                _ => {}
            },
        }
    }

    fn choose_send_device(&mut self) {
        if !self.send.choose_device() {
            self.set_status(
                "No device discovered yet. Start mvFile on the other machine.",
                StatusKind::Info,
            );
        }
    }

    fn continue_send(&mut self) {
        if !self.send.prepare_confirm() {
            self.set_status(
                "Mark at least one file or folder first (Space / A).",
                StatusKind::Info,
            );
        }
    }

    fn begin_pair(&mut self) {
        if self.send.pairing_busy {
            return;
        }
        let Some((device, code)) = self.send.take_pair_request() else {
            return;
        };
        let client = match TransferClient::new(device.addr, &device.fingerprint) {
            Ok(client) => client,
            Err(err) => {
                self.send.on_pair_failed(err.to_string());
                return;
            }
        };
        let tx = self.events_tx.clone();
        let device_id = self.device_id.clone();
        let device_name = self.device_name.clone();
        let report_id = device.id.clone();
        self.set_status("Pairing securely…", StatusKind::Info);
        self.runtime.spawn(async move {
            let result = client
                .pair(&code, &device_id, &device_name)
                .await
                .map(|response| response.token)
                .map_err(|err| err.to_string());
            let _ = tx.send(AppEvent::PairResult {
                device_id: report_id,
                result,
            });
        });
    }

    fn begin_send(&mut self) {
        let Some((device, token, paths)) = self.send.take_send_request() else {
            self.set_status("Select at least one file to send.", StatusKind::Error);
            return;
        };
        let client = match TransferClient::new(device.addr, &device.fingerprint) {
            Ok(client) => client,
            Err(err) => {
                self.send.on_failed_before_start(err.to_string());
                self.set_status(err.to_string(), StatusKind::Error);
                return;
            }
        };
        let progress = new_handle(device.display_name());
        let cancel = Arc::new(AtomicBool::new(false));
        let started = Utc::now();
        self.send
            .on_transfer_started(progress.clone(), cancel.clone(), started);
        self.set_status("Preparing files and computing SHA-256…", StatusKind::Info);
        let tx = self.events_tx.clone();
        let device_name = self.device_name.clone();
        let peer = device.name.clone();
        self.runtime.spawn(async move {
            let prepared =
                tokio::task::spawn_blocking(move || prepare_send(&paths, &device_name)).await;
            let prepared = match prepared {
                Ok(Ok(prepared)) => prepared,
                Ok(Err(err)) => {
                    fail_progress(&progress, &err.to_string());
                    let _ = tx.send(AppEvent::SendFinished(SendReport {
                        outcome: SendOutcome {
                            status: SendStatus::Failed,
                            message: err.to_string(),
                        },
                        peer,
                        files: 0,
                        bytes: 0,
                        started,
                    }));
                    return;
                }
                Err(err) => {
                    fail_progress(&progress, &err.to_string());
                    let _ = tx.send(AppEvent::SendFinished(SendReport {
                        outcome: SendOutcome {
                            status: SendStatus::Failed,
                            message: format!("file preparation task failed: {err}"),
                        },
                        peer,
                        files: 0,
                        bytes: 0,
                        started,
                    }));
                    return;
                }
            };
            let files = prepared.manifest.files.len();
            let bytes = prepared.manifest.total_bytes;
            let outcome = send_prepared(&client, &token, &prepared, progress, cancel).await;
            let _ = tx.send(AppEvent::SendFinished(SendReport {
                outcome,
                peer,
                files,
                bytes,
                started,
            }));
        });
    }

    fn handle_receive_key(&mut self, key: KeyEvent) {
        let actionable: Vec<_> = self
            .receiver
            .as_ref()
            .map(|state| {
                state
                    .sessions_snapshot()
                    .into_iter()
                    .filter(|s| !s.status.is_terminal())
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        match key.code {
            KeyCode::Esc => self.screen = Screen::Menu,
            KeyCode::Up | KeyCode::Char('k') => {
                self.receive_selected = self.receive_selected.saturating_sub(1);
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.receive_selected =
                    (self.receive_selected + 1).min(actionable.len().saturating_sub(1));
            }
            KeyCode::Char('a') => {
                if let Some(state) = &self.receiver {
                    if let Some(session) = actionable.get(self.receive_selected) {
                        match state.approve(&session.id) {
                            Ok(()) => self.set_status(
                                format!("Approved transfer from {}", session.sender),
                                StatusKind::Success,
                            ),
                            Err(err) => self.set_status(err, StatusKind::Error),
                        }
                    }
                }
            }
            KeyCode::Char('x') => {
                if let Some(state) = &self.receiver {
                    if let Some(session) = actionable.get(self.receive_selected) {
                        match state.reject(&session.id) {
                            Ok(()) => {
                                self.set_status("Transfer rejected", StatusKind::Info);
                            }
                            Err(err) => self.set_status(err, StatusKind::Error),
                        }
                    }
                }
            }
            KeyCode::Char('c') => {
                if let Some(state) = &self.receiver {
                    if let Some(session) = actionable.get(self.receive_selected) {
                        match state.cancel(&session.id, None) {
                            Ok(()) => self.set_status("Transfer cancelled", StatusKind::Info),
                            Err(err) => self.set_status(err, StatusKind::Error),
                        }
                    }
                }
            }
            KeyCode::Char('n') => {
                if let Some(state) = &self.receiver {
                    state.rotate_pairing_code();
                    self.set_status("New pairing code generated", StatusKind::Success);
                }
            }
            KeyCode::Char('r') => {
                self.set_status("Session list refreshed", StatusKind::Info);
            }
            _ => {}
        }
    }

    fn handle_organizer_key(&mut self, key: KeyEvent) {
        if let Some(confirm) = self.organizer.confirm {
            match key.code {
                KeyCode::Esc => self.organizer.confirm = None,
                KeyCode::Enter => match confirm {
                    ConfirmKind::Execute => self.run_organizer_moves(),
                    ConfirmKind::Undo => self.run_organizer_undo(),
                },
                _ => {}
            }
            return;
        }
        match key.code {
            KeyCode::Esc => {
                if self.organizer.plan.is_some() {
                    self.organizer.plan = None;
                    self.organizer.message = None;
                } else {
                    self.screen = Screen::Menu;
                }
            }
            KeyCode::Up | KeyCode::Char('k') => self.organizer.move_up(),
            KeyCode::Down | KeyCode::Char('j') => self.organizer.move_down(),
            KeyCode::Char('s') => {
                let config = self.config.organizer.clone();
                self.organizer.rescan(&self.config.downloads_dir, &config);
                self.set_status("Downloads scanned (read-only)", StatusKind::Success);
            }
            KeyCode::Char('1') => self.organizer.set_sort(SortMode::Name),
            KeyCode::Char('2') => self.organizer.set_sort(SortMode::Size),
            KeyCode::Char('3') => self.organizer.set_sort(SortMode::Modified),
            KeyCode::Char('p') => self.preview_organizer(),
            KeyCode::Char('[') => {
                self.organizer.plan_scroll = self.organizer.plan_scroll.saturating_sub(8);
            }
            KeyCode::Char(']') => {
                if let Some(plan) = &self.organizer.plan {
                    let max = plan.moves.len().saturating_sub(1);
                    self.organizer.plan_scroll = (self.organizer.plan_scroll + 8).min(max);
                }
            }
            KeyCode::Char('x') => {
                if self.organizer.plan.is_none() {
                    self.preview_organizer();
                }
                if self.organizer.plan.is_some() {
                    if self.config.require_confirmation {
                        self.organizer.confirm = Some(ConfirmKind::Execute);
                    } else {
                        self.run_organizer_moves();
                    }
                }
            }
            KeyCode::Char('u') => {
                self.organizer.confirm = Some(ConfirmKind::Undo);
            }
            _ => {}
        }
    }

    fn preview_organizer(&mut self) {
        let Some(scan) = &self.organizer.scan else {
            self.set_status("Scan Downloads first with 's'", StatusKind::Error);
            return;
        };
        let categorizer = Categorizer::from_config(&self.config.organizer);
        match preview(
            &scan.files,
            &self.config.downloads_dir,
            &self.config.organizer,
            &categorizer,
        ) {
            Ok(plan) => {
                let count = plan.moves.len();
                let bytes = plan.total_bytes;
                self.organizer.plan_scroll = 0;
                self.organizer.plan = Some(plan);
                self.organizer.message = Some(format!(
                    "Preview: {count} file(s), {} — press x to move",
                    util::format_bytes(bytes)
                ));
                self.set_status(
                    "Organization preview ready (nothing moved)",
                    StatusKind::Info,
                );
            }
            Err(err) => self.set_status(err.to_string(), StatusKind::Error),
        }
    }

    fn run_organizer_moves(&mut self) {
        self.organizer.confirm = None;
        let Some(plan) = self.organizer.plan.clone() else {
            return;
        };
        match execute(&plan, &mut self.journal) {
            Ok(report) => {
                let message = format!(
                    "Moved {} file(s), {}{}",
                    report.moved,
                    util::format_bytes(report.bytes),
                    if report.failed.is_empty() {
                        String::new()
                    } else {
                        format!(" — {} failed", report.failed.len())
                    }
                );
                self.organizer.message = Some(message.clone());
                self.organizer.plan = None;
                let config = self.config.organizer.clone();
                self.organizer.rescan(&self.config.downloads_dir, &config);
                let kind = if report.failed.is_empty() {
                    StatusKind::Success
                } else {
                    StatusKind::Error
                };
                self.set_status(message, kind);
            }
            Err(err) => self.set_status(err.to_string(), StatusKind::Error),
        }
    }

    fn run_organizer_undo(&mut self) {
        self.organizer.confirm = None;
        match self.journal.undo_last_batch() {
            Ok(report) => {
                let message = if report.batch_id.is_none() {
                    "Nothing to undo".to_string()
                } else {
                    format!(
                        "Restored {} file(s){}",
                        report.restored,
                        if report.skipped.is_empty() {
                            String::new()
                        } else {
                            format!(", {} skipped", report.skipped.len())
                        }
                    )
                };
                self.organizer.message = Some(message.clone());
                let config = self.config.organizer.clone();
                self.organizer.rescan(&self.config.downloads_dir, &config);
                self.set_status(message, StatusKind::Success);
            }
            Err(err) => self.set_status(err.to_string(), StatusKind::Error),
        }
    }

    fn handle_history_key(&mut self, key: KeyEvent) {
        let len = self.history.recent(200).len();
        match key.code {
            KeyCode::Esc => self.screen = Screen::Menu,
            KeyCode::Up | KeyCode::Char('k') => {
                self.history_selected = self.history_selected.saturating_sub(1);
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.history_selected = (self.history_selected + 1).min(len.saturating_sub(1));
            }
            _ => {}
        }
    }

    fn handle_settings_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Esc => self.screen = Screen::Menu,
            KeyCode::Up | KeyCode::Char('k') | KeyCode::Down | KeyCode::Char('j') => {
                self.settings_selected = 0;
            }
            KeyCode::Char(' ') => {
                if self.settings_selected == 0 {
                    self.config.require_confirmation = !self.config.require_confirmation;
                    self.set_status(
                        "Confirmation preference changed — press s to save",
                        StatusKind::Info,
                    );
                }
            }
            KeyCode::Char('s') => match self.config.save(&self.config_path) {
                Ok(()) => self.set_status("Configuration saved", StatusKind::Success),
                Err(err) => self.set_status(err.to_string(), StatusKind::Error),
            },
            _ => {}
        }
    }
}

fn fail_progress(progress: &crate::transfer::ProgressHandle, message: &str) {
    let mut p = progress
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    p.phase = "failed".to_string();
    p.error = Some(message.to_string());
    p.finished = true;
}

/// Keep listeners in step with the machine's network.
///
/// Laptops change address when Wi-Fi reconnects, and a phone can appear on a
/// different adapter than the one that existed at startup. Every ten seconds
/// the usable LAN set is recomputed; new addresses get a listener, addresses
/// that disappeared are shut down, and the UI list follows. Tailscale addresses
/// are recomputed in the same pass, so starting or stopping the daemon is picked
/// up without a restart.
fn spawn_network_monitor(
    runtime: &tokio::runtime::Runtime,
    server: Arc<RunningServer>,
    shared: Arc<Mutex<Vec<std::net::IpAddr>>>,
    interface: Option<String>,
    include_tailscale: bool,
    shutdown: Arc<AtomicBool>,
) {
    runtime.spawn(async move {
        let mut current = shared.lock().map(|guard| guard.clone()).unwrap_or_default();
        loop {
            tokio::time::sleep(Duration::from_secs(10)).await;
            if shutdown.load(Ordering::Relaxed) {
                break;
            }
            let Ok(desired) = bind_ips(interface.as_deref(), include_tailscale) else {
                continue;
            };
            if desired == current {
                continue;
            }
            for ip in desired.iter().filter(|ip| !current.contains(ip)) {
                match server.listen_on(*ip, 0) {
                    Ok(addr) => tracing::info!(%addr, "listener added after network change"),
                    Err(err) => {
                        tracing::warn!(%ip, error = %err, "could not listen on a new address")
                    }
                }
            }
            for ip in current.iter().filter(|ip| !desired.contains(ip)) {
                if server.stop_listening_on(*ip) {
                    tracing::info!(%ip, "listener removed; address is no longer local");
                }
            }
            if let Ok(mut guard) = shared.lock() {
                *guard = desired.clone();
            }
            tracing::info!(addresses = ?desired, "local network addresses changed");
            current = desired;
        }
    });
}

fn init_logging(config: &Config) -> Option<WorkerGuard> {
    let level = match config.log_level.to_ascii_lowercase().as_str() {
        "error" => "error",
        "warn" => "warn",
        "debug" => "debug",
        "trace" => "trace",
        _ => "info",
    };
    let filter = EnvFilter::new(format!("mvfile={level},warn"));
    if config.log_to_file {
        let dir = storage::data_dir();
        if std::fs::create_dir_all(&dir).is_ok() {
            let appender = tracing_appender::rolling::never(&dir, "mvfile.log");
            let (writer, guard) = tracing_appender::non_blocking(appender);
            let _ = tracing_subscriber::fmt()
                .with_env_filter(filter)
                .with_writer(writer)
                .with_ansi(false)
                .try_init();
            return Some(guard);
        }
    }
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(io::sink)
        .with_ansi(false)
        .try_init();
    None
}

/// CLI entry point used by `main`.
pub fn run(config_path: Option<PathBuf>) -> Result<()> {
    let app = App::new(config_path)?;
    app.run()
}

/// Print version and usage text.
pub fn print_help() {
    println!(
        "mvFile {}\n\
         Cross-platform file transfer for Windows, Linux and Android\n\
         Direct LAN and Tailscale transfers, plus a Downloads organizer\n\n\
         USAGE:\n\
         \x20 mvfile [OPTIONS]\n\n\
         OPTIONS:\n\
         \x20 --config <PATH>   Use a specific configuration file\n\
         \x20 --check-config    Validate configuration and exit\n\
         \x20 --version, -V     Print version\n\
         \x20 --help, -h        Print this help\n\n\
         Press ? or F1 inside mvFile for the keyboard reference.",
        env!("CARGO_PKG_VERSION")
    );
}
