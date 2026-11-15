//! Systemd idle inhibition during active playback.
//!
//! Go uses the freedesktop ScreenSaver D-Bus interface. On systemd desktops,
//! this invokes `systemd-inhibit` as a small RAII child process; it exits on
//! pause, stop, or shutdown. If unavailable, playback remains unaffected.

use std::path::PathBuf;
use std::process::{Child, Command, Stdio};

#[derive(Debug, thiserror::Error)]
pub enum InhibitError {
    #[error("systemd-inhibit is not installed")]
    Missing,
    #[error("could not start systemd-inhibit: {0}")]
    Spawn(#[from] std::io::Error),
}

#[derive(Default)]
pub struct Inhibitor {
    binary: Option<PathBuf>,
    child: Option<Child>,
}

impl Inhibitor {
    pub fn new() -> Self {
        Self::default()
    }

    /// Test seam and manual override for the executable path.
    pub fn with_binary(binary: impl Into<PathBuf>) -> Self {
        Self {
            binary: Some(binary.into()),
            child: None,
        }
    }

    pub fn inhibit(&mut self) -> Result<(), InhibitError> {
        if let Some(child) = self.child.as_mut() {
            if child.try_wait()?.is_none() {
                return Ok(());
            }
            self.child = None;
        }
        let binary = self
            .binary
            .clone()
            .or_else(|| find_binary("systemd-inhibit"))
            .ok_or(InhibitError::Missing)?;
        let child = Command::new(binary)
            .args([
                "--what=idle",
                "--why=pmusic audio playback",
                "--mode=block",
                "sleep",
                "infinity",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        self.child = Some(child);
        Ok(())
    }

    pub fn uninhibit(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    pub fn active(&mut self) -> bool {
        self.child
            .as_mut()
            .is_some_and(|child| matches!(child.try_wait(), Ok(None)))
    }
}

impl Drop for Inhibitor {
    fn drop(&mut self) {
        self.uninhibit();
    }
}

fn find_binary(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join(name))
        .find(|file| file.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn starts_and_stops_inhibit_child() {
        let dir = tempfile::tempdir().unwrap();
        let fake = dir.path().join("inhibit");
        std::fs::write(&fake, "#!/bin/sh\nexec sleep 60\n").unwrap();
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o700)).unwrap();
        let mut inhibitor = Inhibitor::with_binary(fake);
        inhibitor.inhibit().unwrap();
        assert!(inhibitor.active());
        inhibitor.inhibit().unwrap();
        inhibitor.uninhibit();
        assert!(!inhibitor.active());
    }
}
