//! Downloads organizer: scan, classify, preview, move, journal and undo.

pub mod categorize;
pub mod execute;
pub mod journal;
pub mod plan;
pub mod scan;

pub use categorize::Categorizer;
pub use execute::{execute, ExecutionReport};
pub use journal::{JournalEntry, JournalStore, UndoReport};
pub use plan::{preview, CategorySummary, Plan, PlannedMove};
pub use scan::{scan, ScanResult, ScannedFile};
