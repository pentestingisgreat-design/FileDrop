//! State for the Downloads Organizer screen.

use std::path::Path;
use std::time::SystemTime;

use crate::config::OrganizerConfig;
use crate::organizer::{scan, Categorizer, Plan, ScanResult, ScannedFile};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SortMode {
    #[default]
    Name,
    Size,
    Modified,
}

impl SortMode {
    pub fn label(self) -> &'static str {
        match self {
            SortMode::Name => "name",
            SortMode::Size => "size",
            SortMode::Modified => "modified",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfirmKind {
    Execute,
    Undo,
}

#[derive(Debug, Default)]
pub struct OrganizerScreen {
    pub scan: Option<ScanResult>,
    pub error: Option<String>,
    pub plan: Option<Plan>,
    pub selected: usize,
    pub plan_scroll: usize,
    pub sort: SortMode,
    pub confirm: Option<ConfirmKind>,
    pub message: Option<String>,
}

impl OrganizerScreen {
    pub fn rescan(&mut self, root: &Path, config: &OrganizerConfig) {
        let categorizer = Categorizer::from_config(config);
        match scan(root, config, &categorizer) {
            Ok(result) => {
                if self.selected >= result.files.len() {
                    self.selected = result.files.len().saturating_sub(1);
                }
                self.scan = Some(result);
                self.error = None;
            }
            Err(err) => {
                self.scan = None;
                self.error = Some(err.to_string());
            }
        }
        self.plan = None;
        self.confirm = None;
    }

    pub fn ensure_scanned(&mut self, root: &Path, config: &OrganizerConfig) {
        if self.scan.is_none() && self.error.is_none() {
            self.rescan(root, config);
        }
    }

    pub fn sorted(&self) -> Vec<&ScannedFile> {
        let Some(scan) = &self.scan else {
            return Vec::new();
        };
        let mut files: Vec<&ScannedFile> = scan.files.iter().collect();
        match self.sort {
            SortMode::Name => {
                files.sort_by_cached_key(|file| (file.name.to_lowercase(), file.name.clone()))
            }
            SortMode::Size => files.sort_by_key(|file| std::cmp::Reverse(file.size)),
            SortMode::Modified => files.sort_by_key(|file| {
                std::cmp::Reverse(file.modified.unwrap_or(SystemTime::UNIX_EPOCH))
            }),
        }
        files
    }

    pub fn selected_file(&self) -> Option<&ScannedFile> {
        self.sorted().get(self.selected).copied()
    }

    pub fn move_up(&mut self) {
        if self.selected > 0 {
            self.selected -= 1;
        }
    }

    pub fn move_down(&mut self) {
        let len = self.sorted().len();
        if self.selected + 1 < len {
            self.selected += 1;
        }
    }

    pub fn set_sort(&mut self, sort: SortMode) {
        self.sort = sort;
        self.selected = 0;
    }

    pub fn large_count(&self) -> usize {
        self.scan
            .as_ref()
            .map(|s| s.files.iter().filter(|f| f.is_large).count())
            .unwrap_or(0)
    }
}
