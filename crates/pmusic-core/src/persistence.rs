//! Atomik dosya yazımı ve bozuk JSON'a karşı dayanıklı okuma.
//!
//! Go sürümündeki `internal/persistence` paketinin karşılığı. Davranış sözleşmesi:
//! - Eksik dosya hata değildir, `Ok(None)` döner.
//! - Bozuk ya da çoklu JSON değeri, yolu içeren bir hata üretir.
//! - Yazım önce aynı dizinde geçici dosyaya, sonra `rename` ile hedefe gider;
//!   yazım yarıda kalırsa eski dosya olduğu gibi kalır.
//! - Kalıcı dosyalar `0600`, oluşturulan dizinler `0700` izniyle yazılır.

use serde::Serialize;
use serde::de::DeserializeOwned;
use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use tempfile::NamedTempFile;

/// Kalıcı dosyalar için izin bitleri (`rw-------`).
pub const PRIVATE_FILE_MODE: u32 = 0o600;
/// Oluşturulan dizinler için izin bitleri (`rwx------`).
const PRIVATE_DIR_MODE: u32 = 0o700;

#[derive(Debug, thiserror::Error)]
pub enum PersistenceError {
    #[error("open {path}: {source}")]
    Open {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("decode {path}: {source}")]
    Decode {
        path: PathBuf,
        source: serde_json::Error,
    },
    #[error("encode {path}: {source}")]
    Encode {
        path: PathBuf,
        source: serde_json::Error,
    },
    #[error("create directory {path}: {source}")]
    Directory {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("write {path}: {source}")]
    Write {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("replace {path}: {source}")]
    Rename {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("invalid value in {path}: {reason}")]
    Invalid { path: PathBuf, reason: String },
}

/// JSON dosyasını okur. Dosya yoksa `Ok(None)`; bozuksa yol içeren hata.
pub fn load_json<T: DeserializeOwned>(path: &Path) -> Result<Option<T>, PersistenceError> {
    load_json_with(path, |_| Ok(()))
}

/// `load_json` ile aynı, ek olarak doğrulama kapanışı çalıştırır.
///
/// Doğrulama yalnızca başarılı bir çözümlemeden sonra çalışır; canlı durum
/// ancak bu fonksiyon `Ok` döndüğünde değiştirilmelidir.
pub fn load_json_with<T, F>(path: &Path, validate: F) -> Result<Option<T>, PersistenceError>
where
    T: DeserializeOwned,
    F: FnOnce(&T) -> Result<(), String>,
{
    let data = match fs::read(path) {
        Ok(data) => data,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(source) => {
            return Err(PersistenceError::Open {
                path: path.to_path_buf(),
                source,
            });
        }
    };

    // `from_slice` hem bozuk JSON'u hem de ilk değerden sonra gelen fazladan
    // veriyi reddeder; Go sürümündeki iki ayrı kontrolün karşılığı.
    let value: T = serde_json::from_slice(&data).map_err(|source| PersistenceError::Decode {
        path: path.to_path_buf(),
        source,
    })?;

    validate(&value).map_err(|reason| PersistenceError::Invalid {
        path: path.to_path_buf(),
        reason,
    })?;

    Ok(Some(value))
}

/// Değeri iki boşluk girintili JSON olarak atomik biçimde yazar.
pub fn save_json<T: Serialize>(path: &Path, value: &T) -> Result<(), PersistenceError> {
    let mut data = serde_json::to_vec_pretty(value).map_err(|source| PersistenceError::Encode {
        path: path.to_path_buf(),
        source,
    })?;
    data.push(b'\n');
    write_file_atomic(path, &data, PRIVATE_FILE_MODE)
}

/// Veriyi atomik olarak yazar: geçici dosya → `fsync` → `rename`.
pub fn write_file_atomic(path: &Path, data: &[u8], mode: u32) -> Result<(), PersistenceError> {
    write_file_atomic_with(path, data, mode, |_| Ok(()))
}

/// `write_file_atomic` ile aynı; testler için `rename` öncesi kanca sunar.
pub fn write_file_atomic_with<F>(
    path: &Path,
    data: &[u8],
    mode: u32,
    before_rename: F,
) -> Result<(), PersistenceError>
where
    F: FnOnce(&Path) -> Result<(), PersistenceError>,
{
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    if !dir.as_os_str().is_empty() && !dir.exists() {
        fs::create_dir_all(dir).map_err(|source| PersistenceError::Directory {
            path: dir.to_path_buf(),
            source,
        })?;
        fs::set_permissions(dir, fs::Permissions::from_mode(PRIVATE_DIR_MODE)).map_err(
            |source| PersistenceError::Directory {
                path: dir.to_path_buf(),
                source,
            },
        )?;
    }

    let mut tmp = NamedTempFile::new_in(dir).map_err(|source| PersistenceError::Write {
        path: path.to_path_buf(),
        source,
    })?;
    tmp.as_file()
        .set_permissions(fs::Permissions::from_mode(mode))
        .and_then(|()| tmp.write_all(data))
        .and_then(|()| tmp.as_file().sync_all())
        .map_err(|source| PersistenceError::Write {
            path: path.to_path_buf(),
            source,
        })?;

    before_rename(tmp.path())?;

    tmp.persist(path).map_err(|err| PersistenceError::Rename {
        path: path.to_path_buf(),
        source: err.error,
    })?;

    // `rename` hedefin eski izinlerini korumaz; istenen modu açıkça uygula.
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).map_err(|source| {
        PersistenceError::Write {
            path: path.to_path_buf(),
            source,
        }
    })?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    #[derive(Debug, Deserialize, PartialEq, Serialize)]
    struct TestData {
        value: String,
    }

    #[test]
    fn missing_file_is_not_corruption() {
        let dir = tempfile::tempdir().unwrap();
        let got: Option<TestData> = load_json(&dir.path().join("missing.json")).unwrap();
        assert!(got.is_none());
    }

    #[test]
    fn malformed_json_is_reported_with_path() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bad.json");
        fs::write(&path, br#"{"value":"#).unwrap();

        let err = load_json::<TestData>(&path).unwrap_err();
        let message = err.to_string();
        assert!(
            message.contains(path.to_str().unwrap()),
            "hata yolu içermeli: {message}"
        );
        assert!(matches!(err, PersistenceError::Decode { .. }));
    }

    #[test]
    fn trailing_json_value_is_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("two.json");
        fs::write(&path, br#"{"value":"a"} {"value":"b"}"#).unwrap();

        let err = load_json::<TestData>(&path).unwrap_err();
        assert!(matches!(err, PersistenceError::Decode { .. }));
    }

    #[test]
    fn validation_runs_after_decode() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        fs::write(&path, br#"{"value":""}"#).unwrap();

        let err = load_json_with::<TestData, _>(&path, |data| {
            if data.value.is_empty() {
                Err("value must not be empty".to_string())
            } else {
                Ok(())
            }
        })
        .unwrap_err();

        assert!(matches!(err, PersistenceError::Invalid { .. }));
    }

    #[test]
    fn permission_denied_is_reported() {
        let dir = tempfile::tempdir().unwrap();
        let locked = dir.path().join("locked");
        fs::create_dir(&locked).unwrap();
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o500)).unwrap();

        let result = save_json(&locked.join("state.json"), &TestData { value: "x".into() });
        // root ya da izinleri yok sayan dosya sistemlerinde yazım başarılı olabilir.
        if let Err(err) = result {
            assert!(matches!(err, PersistenceError::Write { .. }));
        }
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o700)).unwrap();
    }

    #[test]
    fn failed_rename_preserves_old_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        // Hedef bir dizin: `rename` başarısız olur, eski hedef bozulmamalı.
        fs::create_dir(&path).unwrap();

        let result = save_json(
            &path,
            &TestData {
                value: "new".into(),
            },
        );
        assert!(result.is_err());
        assert!(path.is_dir());
    }

    #[test]
    fn interrupted_write_does_not_replace_old_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        fs::write(&path, b"old data").unwrap();

        let result = write_file_atomic_with(&path, b"new data", PRIVATE_FILE_MODE, |_| {
            Err(PersistenceError::Invalid {
                path: path.clone(),
                reason: "simulated interrupted write".to_string(),
            })
        });

        assert!(result.is_err());
        assert_eq!(fs::read(&path).unwrap(), b"old data");
    }

    #[test]
    fn saved_file_is_private_and_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested").join("state.json");
        let value = TestData {
            value: "merhaba".to_string(),
        };

        save_json(&path, &value).unwrap();
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            PRIVATE_FILE_MODE
        );
        assert_eq!(load_json::<TestData>(&path).unwrap(), Some(value));

        let raw = fs::read_to_string(&path).unwrap();
        assert!(raw.ends_with('\n'), "dosya satır sonuyla bitmeli");
    }
}
