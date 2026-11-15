use std::process::Command;

fn main() {
    let version = std::env::var("PMUSIC_VERSION")
        .unwrap_or_else(|_| std::env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "dev".into()));
    let commit = std::env::var("PMUSIC_COMMIT").unwrap_or_else(|_| {
        let status = Command::new("git").args(["status", "--porcelain"]).output();
        let clean = status
            .as_ref()
            .is_ok_and(|output| output.status.success() && output.stdout.is_empty());
        if !clean {
            return "dirty".into();
        }
        Command::new("git")
            .args(["rev-parse", "--short", "HEAD"])
            .output()
            .ok()
            .filter(|output| output.status.success())
            .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_string())
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| "unknown".into())
    });
    println!("cargo:rustc-env=PMUSIC_VERSION={version}");
    println!("cargo:rustc-env=PMUSIC_COMMIT={commit}");
    println!("cargo:rerun-if-env-changed=PMUSIC_VERSION");
    println!("cargo:rerun-if-env-changed=PMUSIC_COMMIT");
    println!("cargo:rerun-if-changed=../../.git/HEAD");
    println!("cargo:rerun-if-changed=../../.git/index");
}
