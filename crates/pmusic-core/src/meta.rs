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
}
