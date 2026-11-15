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
        return run_default();
    };

    match command {
        "-v" | "--version" | "version" => {
            println!(
                "pmusic {} (commit {})",
                env!("PMUSIC_VERSION"),
                env!("PMUSIC_COMMIT")
            );
            ExitCode::SUCCESS
        }
        "-s" | "--sync" | "sync" | "-c" | "--catalog" | "catalog" => {
            if matches!(command, "-s" | "--sync" | "sync") {
                return sync_command();
            }
            catalog_command(&args[1..])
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
            // Bilinmeyen komut değil, müzik dizini: Go sürümüyle aynı davranış.
            match pmusic_tui::run(other) {
                Ok(()) => ExitCode::SUCCESS,
                Err(err) => {
                    eprintln!("pmusic: {err:#}");
                    ExitCode::FAILURE
                }
            }
        }
    }
}

/// Argümansız çalıştırma: yapılandırmadaki müzik dizinini açar.
fn run_default() -> ExitCode {
    match config::load() {
        Ok(config) if !config.music_dir.is_empty() => match pmusic_tui::run(&config.music_dir) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("pmusic: {err:#}");
                ExitCode::FAILURE
            }
        },
        Ok(_) => setup_and_run(),
        Err(err) => {
            eprintln!("config: {err}");
            ExitCode::FAILURE
        }
    }
}

fn setup_and_run() -> ExitCode {
    use std::io::{self, Write};
    print!("Müzik dizininin yolu: ");
    if io::stdout().flush().is_err() {
        return ExitCode::FAILURE;
    }
    let mut path = String::new();
    if io::stdin().read_line(&mut path).is_err() {
        return ExitCode::FAILURE;
    }
    let path = path.trim();
    if path.is_empty() {
        return ExitCode::from(2);
    }
    let dir = Path::new(path);
    if !dir.is_dir() {
        eprintln!("pmusic: {path:?} bir dizin değil");
        return ExitCode::from(2);
    }
    let config = pmusic_core::Config {
        music_dir: path.to_string(),
    };
    if let Err(err) = pmusic_core::save(&config) {
        eprintln!("config: {err}");
        return ExitCode::FAILURE;
    }
    match pmusic_tui::run(path) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("pmusic: {err:#}");
            ExitCode::FAILURE
        }
    }
}

fn catalog_command(args: &[String]) -> ExitCode {
    let mut options = pmusic_catalog::WriteOptions::default();
    for arg in args {
        match arg.as_str() {
            "-h" | "--help" | "help" => {
                println!(
                    "Usage: pmusic catalog [music-dir] [--force]\nWrites a GenLang library.gl to the pmusic config directory."
                );
                return ExitCode::SUCCESS;
            }
            "-f" | "--force" => options.force = true,
            value if value.starts_with('-') => {
                eprintln!("pmusic: unknown flag {value:?} (try pmusic catalog --help)");
                return ExitCode::from(2);
            }
            value => {
                if !options.music_dir.as_os_str().is_empty() {
                    eprintln!("pmusic: unexpected extra argument {value:?}");
                    return ExitCode::from(2);
                }
                options.music_dir = Path::new(value).to_path_buf();
            }
        }
    }
    if options.music_dir.as_os_str().is_empty() {
        match config::load() {
            Ok(cfg) if !cfg.music_dir.is_empty() => {
                options.music_dir = Path::new(&cfg.music_dir).to_path_buf()
            }
            _ => {
                eprintln!("pmusic: no music directory; run pmusic once or pass a path");
                return ExitCode::from(2);
            }
        }
    }
    println!("Scanning {} …", options.music_dir.display());
    match pmusic_catalog::write_from_scan(options) {
        Ok(stats) => {
            println!(
                "Wrote {} tracks, {} albums to {}",
                stats.tracks,
                stats.albums,
                stats.dest.display()
            );
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("catalog: {err}");
            ExitCode::FAILURE
        }
    }
}

fn sync_command() -> ExitCode {
    let Some(config_dir) = config::app_dir() else {
        eprintln!("pmusic: config directory unavailable");
        return ExitCode::FAILURE;
    };
    match pmusic_catalog::store::sync(&config_dir) {
        Ok(report) => {
            println!("Installed {} files", report.installed.len());
            if report.skipped_existing_catalog {
                println!("Existing library.gl left unchanged");
            }
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("store sync: {err}");
            ExitCode::FAILURE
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
