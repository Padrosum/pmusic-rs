//! pmusic komut satırı.
//!
//! Şu an çekirdek komutlar var; TUI (`internal/ui` karşılığı) sonraki aşamada
//! eklenecek. Argüman düzeni Go sürümüyle uyumlu tutulur.

use std::path::Path;
use std::process::ExitCode;

use pmusic_core::{config, library};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(command) = args.first().map(String::as_str) else {
        eprintln!("pmusic: TUI henüz taşınmadı. Kullanılabilir: probe, scan, -v");
        return ExitCode::from(2);
    };

    match command {
        "-v" | "--version" | "version" => {
            println!("pmusic {} (rust)", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        "probe" => match args.get(1) {
            Some(path) => match pmusic_audio::probe(path) {
                Ok(info) => {
                    let duration = info
                        .duration
                        .map(|d| format!("{:.2}s", d.as_secs_f64()))
                        .unwrap_or_else(|| "bilinmiyor".to_string());
                    println!(
                        "{}: {duration}, {} Hz, {} kanal",
                        path, info.sample_rate, info.channels
                    );
                    ExitCode::SUCCESS
                }
                Err(err) => {
                    eprintln!("probe: {err}");
                    ExitCode::FAILURE
                }
            },
            None => {
                eprintln!("kullanım: pmusic probe <dosya>");
                ExitCode::from(2)
            }
        },
        "scan" => match scan_command(args.get(1)) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("scan: {err}");
                ExitCode::FAILURE
            }
        },
        "play" => match args.get(1) {
            Some(path) => match play_command(path) {
                Ok(()) => ExitCode::SUCCESS,
                Err(err) => {
                    eprintln!("play: {err}");
                    ExitCode::FAILURE
                }
            },
            None => {
                eprintln!("kullanım: pmusic play <dosya>");
                ExitCode::from(2)
            }
        },
        other => {
            eprintln!("pmusic: bilinmeyen komut {other:?}");
            ExitCode::from(2)
        }
    }
}

/// Bir dosyayı çalar ve ilerlemeyi terminale yazar (TUI'nin öncüsü).
fn play_command(path: &String) -> anyhow::Result<()> {
    let mut player = pmusic_audio::Player::new()?;
    player.play(path)?;

    println!("▶ {path}");
    let mut last = String::new();
    while !player.poll_finished() {
        let (_, elapsed, total) = player.progress();
        let line = format!("{elapsed:>5.1?} / {total:>5.1?}");
        if line != last {
            print!("\r{line}");
            use std::io::Write as _;
            std::io::stdout().flush().ok();
            last = line;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    println!("\rbitirildi                    ");
    Ok(())
}

fn scan_command(path: Option<&String>) -> anyhow::Result<()> {
    let root = match path {
        Some(path) => Path::new(path).to_path_buf(),
        None => {
            let config = config::load()?;
            anyhow::ensure!(
                !config.music_dir.is_empty(),
                "müzik dizini ayarlı değil; `pmusic scan <dizin>` kullan"
            );
            Path::new(&config.music_dir).to_path_buf()
        }
    };

    let folder = library::scan(&root)?;
    let folders = library::flat_folders(&folder);
    let tracks: usize = folders.iter().map(|folder| folder.tracks.len()).sum();
    println!("{} klasör, {tracks} parça", folders.len());
    for folder in folders.iter().take(10) {
        println!("  {} ({} parça)", folder.name, folder.tracks.len());
    }
    Ok(())
}
