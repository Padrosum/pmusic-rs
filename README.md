# pmusic-rs

pmusic'in Rust portu. Kaynak proje: [`Padrosum/pmusic`](https://github.com/Padrosum/pmusic)
(Go, 12.8k satır). Amaç davranış paritesi: aynı kısayollar, aynı `:komutlar`,
aynı yapılandırma ve kuyruk dosyaları, aynı Lua eklenti API'si.

> **Durum: erken.** Çekirdek (yapılandırma, kalıcılık, kütüphane taraması,
> etiketler) ve ses çekirdeği hazır. TUI, komut sistemi ve Lua köprüsü
> taşınmadı. Parite listesi: [`PARITY.md`](PARITY.md).

## Derleme

```bash
cargo build --release
```

Ses çıktısı için ALSA geliştirme başlıkları gerekir (`alsa-lib`, `pkg-config`).
Çözücü olarak Symphonia gömülüdür; harici codec kurulumu gerekmez.

## Şu an çalışan komutlar

```bash
pmusic probe <dosya>    # süre / örnekleme hızı / kanal
pmusic play <dosya>     # dosyayı çalar, ilerlemeyi yazar
pmusic scan [dizin]     # kütüphaneyi tarar, klasör ve parça sayısını yazar
pmusic -v               # sürüm
```

Desteklenen biçimler şimdilik Go sürümüyle aynı: MP3, FLAC, WAV. `rodio` +
`symphonia` ile OGG/Opus/AAC eklemek tek satırlık özellik anahtarı işi; parite
bitince değerlendirilecek.

## Crate düzeni

| Crate | Sorumluluk | Go karşılığı |
|---|---|---|
| `pmusic-core` | config, persistence, library, meta | `internal/{config,persistence,fs,meta}` |
| `pmusic-audio` | cihaz, çözücü, oynatma denetimi | `internal/player` |
| `pmusic-cli` | `pmusic` ikilisi | `main.go` |

Sonraki crate'ler: `pmusic-catalog`, `pmusic-lua`, `pmusic-tui`, `pmusic-listen`,
`pmusic-search`.

## Korunan davranış sözleşmeleri

- `~/.config/pmusic/config.json`: `{"music_dir": "..."}`
- `~/.config/pmusic/queue.json`: `[{"Name":..,"Path":..,"Ext":..}]` (Go alan adları)
- Kalıcı dosyalar `0600`, oluşturulan dizinler `0700`, yazım atomik (geçici dosya → `fsync` → `rename`)
- Tarama: `.mp3`/`.flac`/`.wav`, gizli girdiler atlanır, ada göre sıralı, sembolik bağ döngüsü kırılır
- Sar: konum `[0, süre-1ms]` aralığına kırpılır
- Parça bitişi tek sefer bildirilir (`poll_finished`)

## Lisans

GPL-3.0-or-later. Ayrıntı: [`kurallar.md`](kurallar.md) ve [`news.md`](news.md).
