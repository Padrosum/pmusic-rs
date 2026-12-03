//! GenLang katalogları ve örnek katalog mağazası.
//!
//! Go sürümündeki `internal/catalog` ve `internal/store/catalog.go` dosyalarının
//! karşılığıdır. Katalog, yerel dosya ağacını değiştirmeden parçalara tür, albüm
//! ve set bilgisi bindirir. `genlang` isteğe bağlıdır; bulunamadığında yerel
//! kütüphane kullanımı hata olmadan katalogsuz sürer.

pub mod convert;
pub mod document;
pub mod generate;
pub mod load;
pub mod overlay;
pub mod path;
pub mod resolve;
pub mod store;
mod value;

pub use convert::{CliConverter, ConvertError, Converter, default_converter};
pub use document::{Document, Entity, Membership, Set, Type, parse_json};
pub use generate::{Stats, WriteOptions, render, write_from_scan, write_from_scan_with};
pub use load::{LoadError, load};
pub use overlay::{EntityInfo, Overlay, Playlist, UnresolvedPath};
pub use path::{FILE_NAME, Options, PathError, find_path};
pub use resolve::build;
pub use store::{
    Manifest, ManifestFile, StoreError, SyncReport, install_item, item_path, sync, sync_manifest,
};
