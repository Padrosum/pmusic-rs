//! Dinleme istatistiklerinin kalıcı modeli ve sorguları.
//!
//! Go sürümündeki `internal/listening` paketinin karşılığıdır. JSON alan
//! adları, iki saniyelik dinleme kelepçesi, gün bazlı özetler ve atomik kayıt
//! davranışı korunur.

mod store;

pub use store::{
    Data, DayStats, Summary, Timestamp, Track, TrackStats, VERSION, default_path, load,
};
pub use store::{ListenError, Store};
