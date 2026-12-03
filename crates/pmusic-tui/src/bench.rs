//! `pmusic bench`: sentetik kütüphaneyle tekrarlanabilir ölçüm.
//!
//! Her boyut ayrı bir süreçte ölçülür (`pmusic bench --single N`); böylece
//! bir ölçümün belleği bir sonrakinin RSS değerine karışmaz. Ölçülenler:
//!
//! - `scan_ms`: kütüphane taraması (dosya adları), 5 koşunun medyanı
//! - `first_frame_ms`: tarama + `App` kurulumu + ilk kare (bellek içi terminal)
//! - `meta_ms`: tüm parçaların künyesini sırayla okumak (soğuk arka plan işi)
//! - `meta_cached_ms`: aynı iş, künye disk önbelleği dolu iken (ikinci açılış)
//! - `rss_kib` / `peak_rss_kib`: ilk kareden sonraki ve en yüksek bellek
//!
//! Parçalar küçük, geçerli WAV dosyalarıdır; disk kullanımı 50k parçada
//! birkaç MB'tır. Sonuçlar tek makinelik ve sıcak önbelleklidir: eğilim
//! izlemek içindir, makineler arası karşılaştırma için değil.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use serde::Serialize;

use crate::app::App;
use crate::render;

/// Klasör başına parça; Go ölçümleriyle aynı düzen.
const PER_FOLDER: usize = 200;
const SCAN_RUNS: usize = 5;

#[derive(Clone, Debug, Serialize, serde::Deserialize, PartialEq)]
pub struct BenchResult {
    pub tracks: usize,
    pub scan_ms: f64,
    pub first_frame_ms: f64,
    pub meta_ms: f64,
    #[serde(default)]
    pub meta_cached_ms: f64,
    pub rss_kib: u64,
    pub peak_rss_kib: u64,
}

/// Geçici kütüphane; düşünce diskten silinir.
struct Fixture {
    root: PathBuf,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn tiny_wav() -> Vec<u8> {
    let rate = 8_000u32;
    let samples = 64u32;
    let data_len = samples * 2;
    let mut bytes = Vec::with_capacity(44 + data_len as usize);
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + data_len).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&rate.to_le_bytes());
    bytes.extend_from_slice(&(rate * 2).to_le_bytes());
    bytes.extend_from_slice(&2u16.to_le_bytes());
    bytes.extend_from_slice(&16u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data_len.to_le_bytes());
    bytes.resize(bytes.len() + data_len as usize, 0);
    bytes
}

fn make_fixture(tracks: usize) -> anyhow::Result<Fixture> {
    let root = std::env::temp_dir().join(format!("pmusic-bench-{}-{}", std::process::id(), tracks));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root)?;
    let fixture = Fixture { root };
    let wav = tiny_wav();
    for index in 0..tracks {
        let folder = fixture
            .root
            .join(format!("Albüm {:04}", index / PER_FOLDER));
        if index % PER_FOLDER == 0 {
            fs::create_dir_all(&folder)?;
        }
        let mut file =
            fs::File::create(folder.join(format!("{:03} Parça {index}.wav", index % PER_FOLDER)))?;
        file.write_all(&wav)?;
    }
    Ok(fixture)
}

fn median(mut values: Vec<Duration>) -> Duration {
    values.sort();
    values[values.len() / 2]
}

fn ms(duration: Duration) -> f64 {
    (duration.as_secs_f64() * 1000.0 * 1000.0).round() / 1000.0
}

/// `/proc/self/status` içinden (şu anki, en yüksek) RSS; Linux dışında 0.
fn rss() -> (u64, u64) {
    let Ok(status) = fs::read_to_string("/proc/self/status") else {
        return (0, 0);
    };
    let field = |name: &str| {
        status
            .lines()
            .find(|line| line.starts_with(name))
            .and_then(|line| line.split_whitespace().nth(1))
            .and_then(|value| value.parse().ok())
            .unwrap_or(0)
    };
    (field("VmRSS:"), field("VmHWM:"))
}

fn all_paths(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else {
                out.push(path);
            }
        }
    }
    out
}

/// Tek boyutu bu süreçte ölçer.
pub fn run_single(tracks: usize, cols: u16, rows: u16) -> anyhow::Result<BenchResult> {
    let fixture = make_fixture(tracks)?;

    let mut scans = Vec::with_capacity(SCAN_RUNS);
    for _ in 0..SCAN_RUNS {
        let started = Instant::now();
        let root = pmusic_core::library::scan(&fixture.root)?;
        scans.push(started.elapsed());
        drop(root);
    }

    let started = Instant::now();
    let mut app = App::new_offline(&fixture.root)?;
    let mut terminal = Terminal::new(TestBackend::new(cols, rows))?;
    terminal.draw(|frame| render::draw(frame, &mut app))?;
    let first_frame = started.elapsed();
    let (rss_kib, _) = rss();

    let paths = all_paths(&fixture.root);
    let started = Instant::now();
    for path in &paths {
        std::hint::black_box(pmusic_core::meta::probe(path));
    }
    let meta = started.elapsed();

    // İkinci açılış: önbellek bir kez doldurulur, sonra ölçülür.
    let cache = Fixture {
        root: fixture.root.with_extension("meta-cache"),
    };
    let fill = |paths: Vec<PathBuf>| {
        pmusic_core::meta_cache::probe_many(paths, Some(&cache.root), |_, info| {
            std::hint::black_box(info);
            true
        })
    };
    fill(paths.clone());
    let started = Instant::now();
    fill(paths);
    let meta_cached = started.elapsed();
    let (_, peak_rss_kib) = rss();

    drop(app);
    Ok(BenchResult {
        tracks,
        scan_ms: ms(median(scans)),
        first_frame_ms: ms(first_frame),
        meta_ms: ms(meta),
        meta_cached_ms: ms(meta_cached),
        rss_kib,
        peak_rss_kib,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_bench_runs_and_cleans_up() {
        let result = run_single(20, 100, 30).unwrap();
        assert_eq!(result.tracks, 20);
        assert!(result.first_frame_ms > 0.0);
        let leftover =
            std::env::temp_dir().join(format!("pmusic-bench-{}-{}", std::process::id(), 20));
        assert!(!leftover.exists(), "geçici kütüphane silinmeli");
    }

    #[test]
    fn fixture_tracks_are_probeable() {
        let fixture = make_fixture(3).unwrap();
        let paths = all_paths(&fixture.root);
        assert_eq!(paths.len(), 3);
        assert!(pmusic_core::meta::probe(&paths[0]).is_some());
    }
}
