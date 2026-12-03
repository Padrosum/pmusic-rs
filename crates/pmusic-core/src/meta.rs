//! Gömülü etiket okuma (ID3v2, Vorbis, RIFF INFO…).
//!
//! Go sürümündeki `internal/meta` paketinin karşılığı; `dhowden/tag` yerine
//! `lofty` kullanır. Okuma başarısız olursa boş `Meta` döner, çünkü çağıran
//! taraf dosya adına düşer.

use lofty::prelude::{Accessor, AudioFile, TaggedFileExt};
use std::path::Path;
use std::time::Duration;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Meta {
    pub title: String,
    pub artist: String,
    pub album: String,
}

/// Tek bir dosyadan okunan künye ve ses özellikleri.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TrackInfo {
    pub meta: Meta,
    pub duration: Option<Duration>,
    pub sample_rate: Option<u32>,
    pub bitrate: Option<u32>,
    pub bit_depth: Option<u8>,
    pub channels: Option<u8>,
}

/// ReplayGain etiketleri (dB ve doğrusal tepe değeri).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ReplayGain {
    pub track_gain: Option<f32>,
    pub track_peak: Option<f32>,
    pub album_gain: Option<f32>,
    pub album_peak: Option<f32>,
}

impl ReplayGain {
    /// Uygulanacak doğrusal çarpan. `album` istenip albüm değeri yoksa parça
    /// değerine, parça istenip yoksa albüm değerine düşülür. Tepe değeri
    /// bilinen dosyada çarpan kırpılmayı önleyecek kadar sınırlanır. Etiket
    /// yoksa `None` (ses değişmez).
    pub fn factor(&self, album: bool) -> Option<f32> {
        let track = self.track_gain.map(|gain| (gain, self.track_peak));
        let album_pair = self.album_gain.map(|gain| (gain, self.album_peak));
        let (gain, peak) = if album {
            album_pair.or(track)
        } else {
            track.or(album_pair)
        }?;
        let mut factor = 10f32.powf(gain / 20.0);
        if let Some(peak) = peak.filter(|peak| *peak > 0.0) {
            factor = factor.min(1.0 / peak);
        }
        factor.is_finite().then_some(factor)
    }
}

/// ReplayGain etiketlerini okur; dosya ya da etiket yoksa hepsi `None`.
pub fn replay_gain(path: impl AsRef<Path>) -> ReplayGain {
    use lofty::tag::ItemKey;
    let Ok(tagged) = lofty::read_from_path(path.as_ref()) else {
        return ReplayGain::default();
    };
    let mut gain = ReplayGain::default();
    for tag in tagged.tags() {
        let value = |key: ItemKey| tag.get_string(key).and_then(parse_gain_value);
        gain.track_gain = gain
            .track_gain
            .or_else(|| value(ItemKey::ReplayGainTrackGain));
        gain.track_peak = gain
            .track_peak
            .or_else(|| value(ItemKey::ReplayGainTrackPeak));
        gain.album_gain = gain
            .album_gain
            .or_else(|| value(ItemKey::ReplayGainAlbumGain));
        gain.album_peak = gain
            .album_peak
            .or_else(|| value(ItemKey::ReplayGainAlbumPeak));
    }
    gain
}

/// "-6.50 dB", "+3 dB", "0.988" biçimlerini okur.
fn parse_gain_value(text: &str) -> Option<f32> {
    let number = text
        .trim()
        .trim_end_matches(|c: char| c.is_alphabetic())
        .trim();
    number.parse::<f32>().ok().filter(|value| value.is_finite())
}

/// Etiketleri okur; herhangi bir hata ya da eksik alan boş dizeye düşer.
pub fn read(path: impl AsRef<Path>) -> Meta {
    try_read(path).unwrap_or_default()
}

/// Etiketleri okur; dosya okunamazsa `None`.
pub fn try_read(path: impl AsRef<Path>) -> Option<Meta> {
    let tagged = lofty::read_from_path(path.as_ref()).ok()?;
    let tag = tagged.primary_tag().or_else(|| tagged.first_tag())?;
    Some(meta_from_tag(tag))
}

/// Künye ve süre/ses bilgisini birlikte okur.
///
/// Etiketi olmayan ama çözülebilen dosyalar da `Some` döner; listede süre
/// göstermek için künye şart değildir. Dosya hiç okunamazsa `None`.
pub fn probe(path: impl AsRef<Path>) -> Option<TrackInfo> {
    let tagged = lofty::read_from_path(path.as_ref()).ok()?;
    let meta = tagged
        .primary_tag()
        .or_else(|| tagged.first_tag())
        .map(meta_from_tag)
        .unwrap_or_default();
    let properties = tagged.properties();

    Some(TrackInfo {
        meta,
        duration: Some(properties.duration()).filter(|value| !value.is_zero()),
        sample_rate: properties.sample_rate(),
        bitrate: properties
            .audio_bitrate()
            .or_else(|| properties.overall_bitrate()),
        bit_depth: properties.bit_depth(),
        channels: properties.channels(),
    })
}

fn meta_from_tag(tag: &lofty::tag::Tag) -> Meta {
    Meta {
        title: tag
            .title()
            .map(|value| value.into_owned())
            .unwrap_or_default(),
        artist: tag
            .artist()
            .map(|value| value.into_owned())
            .unwrap_or_default(),
        album: tag
            .album()
            .map(|value| value.into_owned())
            .unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lofty::config::WriteOptions;
    use lofty::tag::{Tag, TagExt, TagType};

    /// Sessiz bir WAV üretir: 8 kHz, mono, 16-bit, 16 örnek.
    fn write_silent_wav(path: &Path) {
        let sample_rate = 8_000u32;
        let samples = 16u32;
        let data_len = samples * 2;
        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&(36 + data_len).to_le_bytes());
        bytes.extend_from_slice(b"WAVEfmt ");
        bytes.extend_from_slice(&16u32.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes()); // PCM
        bytes.extend_from_slice(&1u16.to_le_bytes()); // mono
        bytes.extend_from_slice(&sample_rate.to_le_bytes());
        bytes.extend_from_slice(&(sample_rate * 2).to_le_bytes());
        bytes.extend_from_slice(&2u16.to_le_bytes());
        bytes.extend_from_slice(&16u16.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&data_len.to_le_bytes());
        bytes.resize(bytes.len() + data_len as usize, 0);
        std::fs::write(path, bytes).unwrap();
    }

    #[test]
    fn reads_embedded_tags() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("track.wav");
        write_silent_wav(&path);

        let mut tag = Tag::new(TagType::RiffInfo);
        tag.set_title("So What".to_string());
        tag.set_artist("Miles Davis".to_string());
        tag.set_album("Kind of Blue".to_string());
        tag.save_to_path(&path, WriteOptions::default()).unwrap();

        let meta = read(&path);
        assert_eq!(meta.title, "So What");
        assert_eq!(meta.artist, "Miles Davis");
        assert_eq!(meta.album, "Kind of Blue");
    }

    #[test]
    fn missing_file_and_untagged_file_fall_back_to_empty() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(read(dir.path().join("yok.mp3")), Meta::default());

        let path = dir.path().join("sessiz.wav");
        write_silent_wav(&path);
        assert_eq!(read(&path), Meta::default());
    }

    #[test]
    fn probe_reports_duration_without_tags() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sessiz.wav");
        write_silent_wav(&path);

        let info = probe(&path).expect("wav okunmalı");
        assert_eq!(info.meta, Meta::default());
        assert!(info.duration.is_some(), "süre okunmalı");
        assert_eq!(info.sample_rate, Some(8_000));
    }

    #[test]
    fn probe_keeps_tags_and_properties_together() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("track.wav");
        write_silent_wav(&path);
        let mut tag = Tag::new(TagType::RiffInfo);
        tag.set_artist("Miles Davis".to_string());
        tag.save_to_path(&path, WriteOptions::default()).unwrap();

        let info = probe(&path).expect("wav okunmalı");
        assert_eq!(info.meta.artist, "Miles Davis");
        assert!(info.duration.is_some());
        assert!(probe(dir.path().join("yok.mp3")).is_none());
    }

    #[test]
    fn replay_gain_factor_prefers_mode_and_respects_peak() {
        let gain = ReplayGain {
            track_gain: Some(-6.0),
            track_peak: Some(0.5),
            album_gain: Some(6.0),
            album_peak: Some(0.9),
        };
        let track = gain.factor(false).unwrap();
        assert!((track - 0.501).abs() < 0.01, "{track}");
        // +6 dB ≈ ×2, ama tepe 0.9 → en çok ×1.11.
        let album = gain.factor(true).unwrap();
        assert!((album - 1.0 / 0.9).abs() < 1e-4, "{album}");
        let only_album = ReplayGain {
            album_gain: Some(-3.0),
            ..ReplayGain::default()
        };
        assert!(
            only_album.factor(false).is_some(),
            "parça yoksa albüme düşer"
        );
        assert_eq!(ReplayGain::default().factor(false), None);
    }

    #[test]
    fn parses_gain_strings() {
        assert_eq!(parse_gain_value("-6.50 dB"), Some(-6.5));
        assert_eq!(parse_gain_value("+3.00 dB"), Some(3.0));
        assert_eq!(parse_gain_value("0.988"), Some(0.988));
        assert_eq!(parse_gain_value("loud"), None);
    }
}
