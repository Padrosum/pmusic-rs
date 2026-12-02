//! `genlang convert <library.gl> --json` alt süreci.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(5);
pub const MAX_JSON_BYTES: usize = 4 << 20;
pub const MAX_ERROR_BYTES: usize = 32 << 10;

/// GenLang kaynak dosyasını değişim JSON'una çeviren soyutlama.
pub trait Converter: Send + Sync {
    fn convert_json(&self, path: &Path) -> Result<Vec<u8>, ConvertError>;
}

impl<F> Converter for F
where
    F: Fn(&Path) -> Result<Vec<u8>, ConvertError> + Send + Sync,
{
    fn convert_json(&self, path: &Path) -> Result<Vec<u8>, ConvertError> {
        self(path)
    }
}

#[derive(Clone, Debug)]
pub struct CliConverter {
    pub binary: PathBuf,
    pub timeout: Duration,
    pub max_json: usize,
}

impl Default for CliConverter {
    fn default() -> Self {
        Self {
            binary: PathBuf::from("genlang"),
            timeout: DEFAULT_TIMEOUT,
            max_json: MAX_JSON_BYTES,
        }
    }
}

pub fn default_converter() -> CliConverter {
    CliConverter::default()
}

#[derive(Debug, thiserror::Error)]
pub enum ConvertError {
    #[error("genlang kurulu değil veya PATH içinde bulunamadı")]
    GenLangMissing,
    #[error("katalog dosyası yerel bir .gl dosyası olmalı")]
    NotGenLang,
    #[error("katalog yolu mutlak olmalı: {0}")]
    RelativePath(PathBuf),
    #[error("genlang başlatılamadı: {source}")]
    Spawn { source: std::io::Error },
    #[error("genlang durumu okunamadı: {source}")]
    Wait { source: std::io::Error },
    #[error("genlang çıktısı okunamadı: {source}")]
    ReadOutput { source: std::io::Error },
    #[error("genlang çıktı iş parçacığı çöktü")]
    OutputThread,
    #[error("genlang {timeout:?} sonra zaman aşımına uğradı")]
    Timeout { timeout: Duration },
    #[error("genlang: {0}")]
    GenLang(String),
    #[error("genlang convert başarısız oldu: {0}")]
    Failed(ExitStatus),
    #[error("genlang JSON çıktısı {max} bayt sınırını aştı")]
    JsonTooLarge { max: usize },
}

impl Converter for CliConverter {
    fn convert_json(&self, path: &Path) -> Result<Vec<u8>, ConvertError> {
        validate_gl_path(path)?;
        let binary = if self.binary.as_os_str().is_empty() {
            Path::new("genlang")
        } else {
            self.binary.as_path()
        };
        let timeout = if self.timeout.is_zero() {
            DEFAULT_TIMEOUT
        } else {
            self.timeout
        };
        let max_json = if self.max_json == 0 {
            MAX_JSON_BYTES
        } else {
            self.max_json
        };

        let mut command = Command::new(binary);
        command
            .arg("convert")
            .arg(path)
            .arg("--json")
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            command.process_group(0);
        }
        let mut child = command.spawn().map_err(|source| {
            if source.kind() == std::io::ErrorKind::NotFound {
                ConvertError::GenLangMissing
            } else {
                ConvertError::Spawn { source }
            }
        })?;

        let stdout = child.stdout.take().expect("piped stdout");
        let stderr = child.stderr.take().expect("piped stderr");
        let stdout_task = std::thread::spawn(move || read_capped(stdout, max_json));
        let stderr_task = std::thread::spawn(move || read_capped(stderr, MAX_ERROR_BYTES));

        // Çıktılar ayrı iş parçacıklarında tüketilir; büyük stdout/stderr alt
        // süreci boru tamponunda kilitleyemez.
        let wait_result = wait_with_timeout(&mut child, timeout);
        let stdout_result = stdout_task.join().map_err(|_| ConvertError::OutputThread)?;
        let stderr_result = stderr_task.join().map_err(|_| ConvertError::OutputThread)?;
        let stdout = stdout_result.map_err(|source| ConvertError::ReadOutput { source })?;
        let stderr = stderr_result.map_err(|source| ConvertError::ReadOutput { source })?;
        let (status, timed_out) = wait_result?;

        if timed_out {
            return Err(ConvertError::Timeout { timeout });
        }
        if !status.success() {
            let detail = genlang_error_detail(&String::from_utf8_lossy(&stderr.bytes));
            if !detail.is_empty() {
                return Err(ConvertError::GenLang(detail));
            }
            return Err(ConvertError::Failed(status));
        }
        // Go sürümüyle aynı sınır: tam `max` bayt da reddedilir.
        if stdout.total >= max_json as u64 {
            return Err(ConvertError::JsonTooLarge { max: max_json });
        }
        Ok(stdout.bytes)
    }
}

fn validate_gl_path(path: &Path) -> Result<(), ConvertError> {
    let text = path.to_string_lossy();
    if text.is_empty()
        || text.contains("://")
        || !path
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| extension.eq_ignore_ascii_case("gl"))
    {
        return Err(ConvertError::NotGenLang);
    }
    if !path.is_absolute() {
        return Err(ConvertError::RelativePath(path.to_path_buf()));
    }
    Ok(())
}

fn wait_with_timeout(
    child: &mut std::process::Child,
    timeout: Duration,
) -> Result<(ExitStatus, bool), ConvertError> {
    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok((status, false)),
            Ok(None) => {}
            Err(source) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(ConvertError::Wait { source });
            }
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            #[cfg(unix)]
            {
                // GenLang may launch subprocesses which inherit its pipes.
                // Kill only the process group created for this child.
                let pid = child.id() as i32;
                // SAFETY: negative pid addresses this isolated child group.
                unsafe {
                    libc::kill(-pid, libc::SIGKILL);
                }
            }
            let status = child
                .wait()
                .map_err(|source| ConvertError::Wait { source })?;
            return Ok((status, true));
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

struct Captured {
    bytes: Vec<u8>,
    total: u64,
}

fn read_capped(mut reader: impl Read, cap: usize) -> std::io::Result<Captured> {
    let mut bytes = Vec::with_capacity(cap.min(8192));
    let mut total = 0_u64;
    let mut buffer = [0_u8; 8192];
    loop {
        let count = reader.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        total += count as u64;
        let remaining = cap.saturating_sub(bytes.len());
        bytes.extend_from_slice(&buffer[..count.min(remaining)]);
    }
    Ok(Captured { bytes, total })
}

fn genlang_error_detail(stderr: &str) -> String {
    stderr
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('|'))
        .take(2)
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// Sahte binary'nin dizini ve süreç başlatma kilidi; test bitene kadar
    /// tutulur.
    #[cfg(unix)]
    struct FakeDir {
        _spawn: std::sync::MutexGuard<'static, ()>,
        _dir: tempfile::TempDir,
    }

    /// Yazılan betik başka bir test iş parçacığının `fork`'u sırasında hâlâ
    /// yazma için açıksa `exec` "Text file busy" (ETXTBSY) ile düşer. Sahte
    /// binary kullanan testler bu kilitle sırayla çalışır.
    #[cfg(unix)]
    static SPAWN_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[cfg(unix)]
    fn fake_binary(source: &str) -> (FakeDir, PathBuf) {
        use std::os::unix::fs::PermissionsExt;

        let spawn = SPAWN_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("fake genlang");
        fs::write(&path, source).unwrap();
        let mut permissions = fs::metadata(&path).unwrap().permissions();
        permissions.set_mode(0o700);
        fs::set_permissions(&path, permissions).unwrap();
        (
            FakeDir {
                _spawn: spawn,
                _dir: dir,
            },
            path,
        )
    }

    #[test]
    fn validates_local_absolute_gl_paths() {
        let converter = CliConverter::default();
        assert!(matches!(
            converter.convert_json(Path::new("https://example.test/library.gl")),
            Err(ConvertError::NotGenLang)
        ));
        assert!(matches!(
            converter.convert_json(Path::new("relative.gl")),
            Err(ConvertError::RelativePath(_))
        ));
        assert!(matches!(
            converter.convert_json(Path::new("/tmp/library.txt")),
            Err(ConvertError::NotGenLang)
        ));
    }

    #[test]
    fn missing_binary_has_specific_error() {
        let dir = tempfile::tempdir().unwrap();
        let converter = CliConverter {
            binary: dir.path().join("yok"),
            ..CliConverter::default()
        };
        assert!(matches!(
            converter.convert_json(Path::new("/tmp/library.gl")),
            Err(ConvertError::GenLangMissing)
        ));
    }

    #[cfg(unix)]
    #[test]
    fn runs_convert_with_json_flag_and_returns_stdout() {
        let (_dir, binary) = fake_binary(
            "#!/bin/sh\nprintf '%s\\n' \"$@\" > \"$0.args\"\nprintf '%s' '{\"types\":[],\"sets\":[],\"entities\":[],\"memberships\":[]}'\n",
        );
        let converter = CliConverter {
            binary: binary.clone(),
            ..CliConverter::default()
        };
        let data = converter
            .convert_json(Path::new("/tmp/library.GL"))
            .unwrap();
        assert_eq!(data[0], b'{');
        let args = fs::read_to_string(format!("{}.args", binary.display())).unwrap();
        assert_eq!(args, "convert\n/tmp/library.GL\n--json\n");
    }

    #[cfg(unix)]
    #[test]
    fn reports_stderr_reason() {
        let (_dir, failing) = fake_binary(
            "#!/bin/sh\nprintf '%s\\n' '/tmp/library.gl:3:1: ayrıştırma hatası:' 'özellik adı bekleniyor' '3 | yol = 1' >&2\nexit 1\n",
        );
        let error = CliConverter {
            binary: failing,
            ..CliConverter::default()
        }
        .convert_json(Path::new("/tmp/library.gl"))
        .unwrap_err();
        assert_eq!(
            error.to_string(),
            "genlang: /tmp/library.gl:3:1: ayrıştırma hatası: özellik adı bekleniyor"
        );
    }

    #[cfg(unix)]
    #[test]
    fn enforces_output_limit() {
        let (_dir, large) = fake_binary("#!/bin/sh\nprintf '1234567890123456'\n");
        let error = CliConverter {
            binary: large,
            max_json: 16,
            ..CliConverter::default()
        }
        .convert_json(Path::new("/tmp/library.gl"))
        .unwrap_err();
        assert!(matches!(error, ConvertError::JsonTooLarge { max: 16 }));
    }

    #[cfg(unix)]
    #[test]
    fn kills_process_on_timeout() {
        let (_dir, slow) = fake_binary("#!/bin/sh\nsleep 2\n");
        let started = Instant::now();
        let error = CliConverter {
            binary: slow,
            timeout: Duration::from_millis(30),
            ..CliConverter::default()
        }
        .convert_json(Path::new("/tmp/library.gl"))
        .unwrap_err();
        assert!(matches!(error, ConvertError::Timeout { .. }));
        assert!(started.elapsed() < Duration::from_secs(1));
    }

    #[test]
    fn extracts_two_useful_stderr_lines() {
        let detail = genlang_error_detail(
            "/tmp/library.gl:33:5: parse error:\nexpected property name\n33 | yol = 1\n",
        );
        assert_eq!(
            detail,
            "/tmp/library.gl:33:5: parse error: expected property name"
        );
    }
}
