//! OGG/Vorbis ve AAC/M4A desteği (`formats` özelliği).
//!
//! Fixture'lar ffmpeg ile üretilmiş 1 sn'lik 440 Hz tonlar.
#![cfg(feature = "formats")]

use std::path::{Path, PathBuf};
use std::time::Duration;

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

#[test]
fn ogg_and_m4a_decode_with_duration() {
    for name in ["tone.ogg", "tone.m4a"] {
        let info = pmusic_audio::probe(fixture(name)).unwrap_or_else(|err| panic!("{name}: {err}"));
        assert_eq!(info.sample_rate, 44_100, "{name}");
        assert_eq!(info.channels, 1, "{name}");
        // İlerleme çubuğu toplam süreye ihtiyaç duyar.
        assert!(info.duration.is_some(), "{name}: süre yok");
        let profile = pmusic_audio::profile_decode(fixture(name), 48_000).unwrap();
        let seconds = profile.audio.as_secs_f64();
        assert!((0.9..1.2).contains(&seconds), "{name}: {seconds}");
    }
}

#[test]
fn new_formats_are_scanned_and_tagged() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["tone.ogg", "tone.m4a", "tone.opus"] {
        std::fs::copy(fixture(name), dir.path().join(name)).unwrap();
    }
    let root = pmusic_core::scan(dir.path()).unwrap();
    let mut exts: Vec<&str> = root.tracks.iter().map(|track| track.ext.as_ref()).collect();
    exts.sort();
    assert_eq!(exts, [".m4a", ".ogg"], "Opus desteklenmez, taranmaz");

    for name in ["tone.ogg", "tone.m4a"] {
        let info = pmusic_core::meta::probe(dir.path().join(name)).expect(name);
        assert_eq!(info.meta.title, "Ton", "{name}");
        assert_eq!(info.meta.artist, "pmusic", "{name}");
        let duration = info.duration.unwrap_or_default();
        assert!(
            duration >= Duration::from_millis(900),
            "{name}: {duration:?}"
        );
    }
}

#[test]
fn opus_is_rejected_clearly() {
    let mut player = pmusic_audio::Player::new().unwrap();
    let err = player.play(fixture("tone.opus")).unwrap_err();
    assert!(err.to_string().contains(".opus"), "{err}");
}
