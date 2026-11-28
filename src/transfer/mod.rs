//! Transfer data structures, integrity checks and history.

pub mod history;
pub mod manifest;
pub mod progress;
pub mod sender;

pub use history::{Direction, HistoryEntry, HistoryStore, TransferStatus};
pub use manifest::{
    build_manifest, digests_match, is_valid_digest, prepare_send, sha256_file, FileEntry, Manifest,
    PreparedSend,
};
pub use progress::{new_handle, ProgressHandle, TransferProgress};
pub use sender::{send_prepared, SendOutcome, SendStatus};
