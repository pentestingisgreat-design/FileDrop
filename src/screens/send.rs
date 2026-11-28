//! State for the Send Files screen and its keyboard-driven file browser.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::SystemTime;

use chrono::{DateTime, Utc};

use crate::network::DiscoveredDevice;
use crate::transfer::{ProgressHandle, SendOutcome, SendStatus};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SendStep {
    Devices,
    Pairing,
    Files,
    Confirm,
    Transfer,
    Done,
}

#[derive(Debug, Clone)]
pub struct BrowserEntry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub is_symlink: bool,
    pub size: u64,
    pub modified: Option<SystemTime>,
}

#[derive(Debug)]
pub struct FileBrowser {
    pub cwd: PathBuf,
    pub entries: Vec<BrowserEntry>,
    pub selected: usize,
    pub marked: BTreeSet<PathBuf>,
    pub show_hidden: bool,
    pub error: Option<String>,
    pub marked_count: usize,
    pub marked_bytes: u64,
}

impl FileBrowser {
    pub fn new(start: impl AsRef<Path>) -> Self {
        let start = start.as_ref();
        let cwd = if start.is_dir() {
            start.to_path_buf()
        } else {
            dirs::home_dir().unwrap_or_else(|| PathBuf::from("."))
        };
        let mut browser = Self {
            cwd,
            entries: Vec::new(),
            selected: 0,
            marked: BTreeSet::new(),
            show_hidden: false,
            error: None,
            marked_count: 0,
            marked_bytes: 0,
        };
        browser.reload();
        browser
    }

    pub fn reload(&mut self) {
        self.entries.clear();
        self.error = None;
        let read = match fs::read_dir(&self.cwd) {
            Ok(read) => read,
            Err(err) => {
                self.error = Some(format!("Cannot read {}: {err}", self.cwd.display()));
                self.selected = 0;
                return;
            }
        };
        for entry in read.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if !self.show_hidden && name.starts_with('.') {
                continue;
            }
            let Ok(meta) = fs::symlink_metadata(&path) else {
                continue;
            };
            let is_symlink = meta.file_type().is_symlink();
            self.entries.push(BrowserEntry {
                name,
                path,
                is_dir: meta.is_dir(),
                is_symlink,
                size: if meta.is_file() { meta.len() } else { 0 },
                modified: meta.modified().ok(),
            });
        }
        self.entries.sort_by(|a, b| {
            b.is_dir
                .cmp(&a.is_dir)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        if self.selected >= self.entries.len() {
            self.selected = self.entries.len().saturating_sub(1);
        }
    }

    pub fn selected_entry(&self) -> Option<&BrowserEntry> {
        self.entries.get(self.selected)
    }

    pub fn move_up(&mut self) {
        if self.selected > 0 {
            self.selected -= 1;
        }
    }

    pub fn move_down(&mut self) {
        if self.selected + 1 < self.entries.len() {
            self.selected += 1;
        }
    }

    pub fn enter(&mut self) {
        let Some(entry) = self.selected_entry().cloned() else {
            return;
        };
        if entry.is_dir && !entry.is_symlink {
            self.cwd = entry.path;
            self.selected = 0;
            self.reload();
        } else if !entry.is_symlink {
            self.toggle_marked_path(entry.path);
        }
    }

    pub fn go_parent(&mut self) {
        if let Some(parent) = self.cwd.parent() {
            self.cwd = parent.to_path_buf();
            self.selected = 0;
            self.reload();
        }
    }

    pub fn toggle_selected(&mut self) {
        let Some(entry) = self.selected_entry().cloned() else {
            return;
        };
        if entry.is_symlink {
            return;
        }
        self.toggle_marked_path(entry.path);
    }

    fn toggle_marked_path(&mut self, path: PathBuf) {
        if self.marked.contains(&path) {
            self.marked.remove(&path);
        } else {
            self.marked.insert(path);
        }
        self.recompute_summary();
    }

    pub fn mark_current_dir(&mut self) {
        let path = self.cwd.clone();
        if self.marked.contains(&path) {
            return;
        }
        self.marked.insert(path);
        self.recompute_summary();
    }

    pub fn mark_all_files(&mut self) {
        for entry in &self.entries {
            if !entry.is_dir && !entry.is_symlink {
                self.marked.insert(entry.path.clone());
            }
        }
        self.recompute_summary();
    }

    pub fn toggle_hidden(&mut self) {
        self.show_hidden = !self.show_hidden;
        self.selected = 0;
        self.reload();
    }

    pub fn unmark_all(&mut self) {
        self.marked.clear();
        self.recompute_summary();
    }

    pub fn marked_paths(&self) -> Vec<PathBuf> {
        self.marked.iter().cloned().collect()
    }

    pub fn recompute_summary(&mut self) {
        let mut count = 0usize;
        let mut bytes = 0u64;
        for path in &self.marked {
            let (c, b) = measure(path, 0);
            count += c;
            bytes = bytes.saturating_add(b);
        }
        self.marked_count = count;
        self.marked_bytes = bytes;
    }
}

fn measure(path: &Path, depth: usize) -> (usize, u64) {
    if depth > 32 {
        return (0, 0);
    }
    let Ok(meta) = fs::symlink_metadata(path) else {
        return (0, 0);
    };
    if meta.file_type().is_symlink() {
        return (0, 0);
    }
    if meta.is_file() {
        return (1, meta.len());
    }
    if !meta.is_dir() {
        return (0, 0);
    }
    let mut count = 0;
    let mut bytes = 0u64;
    if let Ok(read) = fs::read_dir(path) {
        for entry in read.flatten() {
            let (c, b) = measure(&entry.path(), depth + 1);
            count += c;
            bytes = bytes.saturating_add(b);
        }
    }
    (count, bytes)
}

pub struct SendScreen {
    pub step: SendStep,
    pub devices: Vec<DiscoveredDevice>,
    pub device_index: usize,
    pub selected_device: Option<DiscoveredDevice>,
    pub code_input: String,
    pub pairing_busy: bool,
    pub pair_error: Option<String>,
    pub paired: Option<(DiscoveredDevice, String)>,
    pub browser: FileBrowser,
    pub progress: Option<ProgressHandle>,
    pub cancel: Option<Arc<AtomicBool>>,
    pub outcome: Option<SendOutcome>,
    pub started: Option<DateTime<Utc>>,
}

impl SendScreen {
    pub fn new(downloads: &Path) -> Self {
        Self {
            step: SendStep::Devices,
            devices: Vec::new(),
            device_index: 0,
            selected_device: None,
            code_input: String::new(),
            pairing_busy: false,
            pair_error: None,
            paired: None,
            browser: FileBrowser::new(downloads),
            progress: None,
            cancel: None,
            outcome: None,
            started: None,
        }
    }

    pub fn reset(&mut self) {
        self.step = SendStep::Devices;
        self.device_index = 0;
        self.selected_device = None;
        self.code_input.clear();
        self.pairing_busy = false;
        self.pair_error = None;
        self.paired = None;
        self.progress = None;
        self.cancel = None;
        self.outcome = None;
        self.started = None;
        self.browser.unmark_all();
        self.browser.reload();
    }

    pub fn sync_devices(&mut self, devices: Vec<DiscoveredDevice>) {
        if self.step == SendStep::Devices {
            self.devices = devices;
            if self.device_index >= self.devices.len() {
                self.device_index = self.devices.len().saturating_sub(1);
            }
        }
    }

    pub fn selected_discovered(&self) -> Option<&DiscoveredDevice> {
        self.devices.get(self.device_index)
    }

    pub fn choose_device(&mut self) -> bool {
        let Some(device) = self.selected_discovered().cloned() else {
            return false;
        };
        self.selected_device = Some(device);
        self.step = SendStep::Pairing;
        self.code_input.clear();
        self.pair_error = None;
        true
    }

    pub fn push_code_char(&mut self, c: char) {
        if c.is_ascii_alphanumeric() && self.code_input.len() < 6 {
            self.code_input.push(c.to_ascii_uppercase());
        }
    }

    pub fn pop_code_char(&mut self) {
        self.code_input.pop();
    }

    pub fn take_pair_request(&mut self) -> Option<(DiscoveredDevice, String)> {
        let device = self.selected_device.clone()?;
        if self.code_input.chars().count() < 6 {
            self.pair_error = Some("Enter the 6-character code shown on the receiver".into());
            return None;
        }
        self.pairing_busy = true;
        self.pair_error = None;
        Some((device, self.code_input.clone()))
    }

    pub fn on_pair_failed(&mut self, message: String) {
        self.pairing_busy = false;
        self.pair_error = Some(message);
    }

    pub fn on_paired(&mut self, device: DiscoveredDevice, token: String) {
        self.pairing_busy = false;
        self.paired = Some((device.clone(), token));
        self.selected_device = Some(device);
        self.step = SendStep::Files;
        self.browser.selected = 0;
    }

    pub fn back_from_pairing(&mut self) {
        self.step = SendStep::Devices;
        self.pairing_busy = false;
        self.pair_error = None;
        self.code_input.clear();
    }

    pub fn prepare_confirm(&mut self) -> bool {
        self.browser.recompute_summary();
        if self.browser.marked.is_empty() {
            return false;
        }
        self.step = SendStep::Confirm;
        true
    }

    pub fn take_send_request(&mut self) -> Option<(DiscoveredDevice, String, Vec<PathBuf>)> {
        let (device, token) = self.paired.clone()?;
        let paths = self.browser.marked_paths();
        if paths.is_empty() {
            return None;
        }
        self.step = SendStep::Transfer;
        self.outcome = None;
        Some((device, token, paths))
    }

    pub fn on_transfer_started(
        &mut self,
        progress: ProgressHandle,
        cancel: Arc<AtomicBool>,
        started: DateTime<Utc>,
    ) {
        self.progress = Some(progress);
        self.cancel = Some(cancel);
        self.started = Some(started);
        self.outcome = None;
    }

    pub fn request_cancel(&mut self) {
        if let Some(cancel) = &self.cancel {
            cancel.store(true, Ordering::SeqCst);
        }
        if let Some(progress) = &self.progress {
            let mut p = progress
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            p.phase = "cancelling".to_string();
        }
    }

    pub fn on_failed_before_start(&mut self, message: String) {
        self.outcome = Some(SendOutcome {
            status: SendStatus::Failed,
            message,
        });
        self.step = SendStep::Done;
    }

    pub fn on_finished(&mut self, outcome: SendOutcome) {
        self.outcome = Some(outcome);
        self.step = SendStep::Done;
        self.cancel = None;
    }

    pub fn outcome_status(&self) -> Option<SendStatus> {
        self.outcome.as_ref().map(|o| o.status)
    }
}
