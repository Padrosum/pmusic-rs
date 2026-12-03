//! pmusic çekirdeği: yapılandırma, kalıcılık, kütüphane taraması ve etiket okuma.
//!
//! Go sürümündeki `internal/{config,persistence,fs,meta}` paketlerinin karşılığı.
//! Kalıcı dosya biçimleri (anahtar adları, izinler, atomik yazım) birebir korunur.

pub mod config;
pub mod library;
pub mod meta;
pub mod meta_cache;
pub mod persistence;

pub use config::{
    Config, app_dir, config_path, listening_path, load, load_queue, queue_path, save, save_queue,
};
pub use library::{Folder, Track, flat_folders, into_flat, scan};
pub use meta::{Meta, ReplayGain, TrackInfo};
pub use persistence::{PersistenceError, load_json, save_json, write_file_atomic};
