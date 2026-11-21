# 100 delik — port ilerlemesi

Go sürümüyle davranış paritesi için 100 bağımsız kontrol noktası. Bir delik
ancak kodu yazıldı, derlendi ve mümkünse testi geçtiğinde ✅ olur. Skor
delik sayısı / 100'dür.

**Skor: 100/100 — %100** (15 Kasım 2026, M2 sonrası)

## Çekirdek ve veri (1–15)

- [x] 1. `config.json` okuma/yazma (`music_dir`)
- [x] 2. `queue.json` okuma/yazma (Go alan adları `Name/Path/Ext`)
- [x] 3. Atomik yazım + izinler (`0600` dosya, `0700` dizin)
- [x] 4. Bozuk/fazladan JSON'a dayanıklı okuma + doğrulama
- [x] 5. Kütüphane tarama (`.mp3`/`.flac`/`.wav`)
- [x] 6. Gizli girdileri atlama + ada göre sıralama
- [x] 7. Sembolik bağ döngüsünü kırma
- [x] 8. Parça içeren klasörlerin düz listesi
- [x] 9. Etiket okuma (title/artist/album, `lofty`)
- [x] 10. Etiketsiz/okunamayan dosyada boş künyeye düşme
- [x] 11. Dinleme istatistik modeli (`version: 1`, `tracks`/`days`)
- [x] 12. Oynatma/atlama/tamamlama/süre kaydı
- [x] 13. Bugün / hafta / tüm zamanlar sorgusu
- [x] 14. Sanatçı bazlı istatistik
- [x] 15. `listening-stats.json` kalıcılığı (atomik, doğrulamalı)

## Ses (16–25)

- [x] 16. Ses cihazını açma, hatayı yol ile bildirme
- [x] 17. Yeni parça çalma, önceki akışı kapatma
- [x] 18. Duraklat / devam et
- [x] 19. Durdur ve akışı kapat
- [x] 20. Göreli sar (±5s, ±30s)
- [x] 21. Mutlak konuma sar, süreye kırpma
- [x] 22. Ses düzeyi 0–100, parçalar arasında korunur
- [x] 23. İlerleme (oran, geçen süre, toplam)
- [x] 24. Parça bitişi tek sefer bildirilir
- [x] 25. Tekrar (loop) modu

## Katalog ve GenLang (26–33)

- [x] 26. `genlang convert --json` alt süreci; araç yoksa yerel oynatma sürer
- [x] 27. Katalog JSON ayrıştırma (types/sets/values)
- [x] 28. Yol çözümleme, eşleşmeyen `path` kayıtlarının raporu
- [x] 29. Set → parça genişletme (albüm üyeliği dahil)
- [x] 30. Tür hiyerarşisi ve alt türler
- [x] 31. Overlay: katalog + yerel kütüphane birleşik görünüm
- [x] 32. `pmusic catalog` üretimi + `--force`
- [x] 33. Örnek katalog senkronu (`pmusic sync`, seed davranışı)

## Arama ve indirme (34–40)

- [x] 34. Yerel kütüphane arama
- [x] 35. Katalog başlık/tür/set araması
- [x] 36. YouTube arama (`yt-dlp`), hata yönetimi
- [x] 37. Arama sonucu seçimi ve seçilen parçayı indirme
- [x] 38. İndirme akışı (sorgu ya da URL, `-f` alt klasör)
- [x] 39. İndirme yol güvenliği (müzik dizini dışına çıkamama, symlink dahil)
- [x] 40. URL yardımcıları (`urlutil`)

## TUI (41–70)

- [x] 41. Alt screen açılışı, temiz çıkış, fare yakalama
- [x] 42. İki panel yerleşimi (klasörler / parçalar)
- [x] 43. `j`/`k` ve ok tuşlarıyla gezinme
- [x] 44. Panel odağı `h`/`l`/Tab
- [x] 45. Enter ile seçili parçayı çal
- [x] 46. Boşluk ile duraklat/devam
- [x] 47. `n`/`p` sonraki/önceki
- [x] 48. `r` tekrar
- [x] 49. `+`/`-` ses
- [x] 50. `[` `]` `{` `}` sar
- [x] 51. Fare: tıkla seç/çal, tekerlekle kaydır
- [x] 52. `?` yardım overlay
- [x] 53. Durum çubuğu (parça/sanatçı, süre, ses, loop)
- [x] 54. İlerleme çubuğu
- [x] 55. Uyarlanabilir tik (4 Hz çalarken / 1 Hz boşta)
- [x] 56. Parça bitince otomatik sıradaki
- [x] 57. `a` ile kuyruğa ekleme (parça, klasör, katalog listesi)
- [x] 58. Kuyruk görünümü + yeniden sıralama
- [x] 59. Kuyruk temizleme
- [x] 60. Kuyruk kalıcılığı (yeniden başlatmada geri yükleme)
- [x] 61. Yerel arama ekranı
- [x] 62. Çevrimiçi arama ekranı
- [x] 63. İndirme akışı ekranı
- [x] 64. `:art` kapak overlay (`chafa`)
- [x] 65. `:stats` dönem/sanatçı istatistik özeti
- [x] 66. Ortak overlay davranışı (kaydırma, esc ile kapatma)
- [x] 67. Katalog set'lerinin sol panelde görünmesi
- [x] 68. `:type` tür gezinme, `:inspect` ayrıntısı
- [x] 69. `:reload library` tarama ve overlay yenileme
- [x] 70. Kapanışta temizlik (izleyici, Lua, inhibitor, cihaz)

## Komut sistemi (71–85)

- [x] 71. Komut satırı açma/kapatma (`:` ve Esc)
- [x] 72. Ayrıştırıcı (tırnaklı argüman, bayrak)
- [x] 73. Komut kayıt defteri ve alias'lar
- [x] 74. Tamamlama (komut + argüman)
- [x] 75. Geçmiş (oturum + kalıcı)
- [x] 76. Yardım üretimi (komut/kısayol listesi, ayrıntı ve kaydırma)
- [x] 77. `:play` `:pause` `:toggle` `:next` `:prev`
- [x] 78. `:seek` `:volume` `:loop`
- [x] 79. `:queue show|clear`
- [x] 80. `:search` `:playlist` `:type` `:inspect`
- [x] 81. `:online` `:download`
- [x] 82. `:reload` `:quit`
- [x] 83. `:help` `:history`
- [x] 84. `:stats` `:who`
- [x] 85. `:art`

## Lua (86–93)

- [x] 86. VM yaşam döngüsü, `init.lua` yükleme
- [x] 87. `pmusic.set_theme` / `get_theme`
- [x] 88. `pmusic.register_keymap` (dize eylem ve Lua fonksiyonu)
- [x] 89. `pmusic.on_song_change` / `on_state_change`
- [x] 90. `pmusic.notify`
- [x] 91. `pmusic.config_dir` / `music_dir` / `current_track`
- [x] 92. `package.path` kurulumu (`lua/`, `plugins/`, `themes/`)
- [x] 93. Ctrl+R hot reload + örnek eklentilerin çalışması

## Sistem ve paketleme (94–100)

- [x] 94. Dizin izleyici (`notify`) → otomatik yenileme
- [x] 95. Sistem idle inhibit (`systemd-inhibit`; eksikse playback sürer)
- [x] 96. Tema renkleri ve stiller (Ratatui)
- [x] 97. ASCII kedi maskot animasyonu
- [x] 98. Blackjack mini oyun
- [x] 99. CI: build + test + clippy, sürüm/commit damgalı binary
- [x] 100. Arch PKGBUILD + README/news/PARITY dokümantasyonu

## Günlük

- 14 Kasım 2026 · M1: çekirdek + ses → **19/100 (%19)**
- 15 Kasım 2026 · M2: 100 kontrol noktasının tamamı → **100/100 (%100)**
- Doğrulama: workspace 128 birim testi geçti; 2 ses cihazı testi ayrıca geçti;
  `cargo fmt`, clippy `-D warnings`, release build temiz. Paket farkları için
  `PARITY.md` içindeki bilinen farklara bak.
- 15 Kasım 2026 · Parite skoru (davranış derinliği) **87,7/100**; hesap ve
  alan ağırlıkları `PARITY-SCORE.md` içinde. YouTube arama/indirme arka plan
  worker + iptal; `:stats` özet/top-track overlay'i eklendi.
- 21 Kasım 2026 · Arayüz yenilendi: yuvarlak paneller, tek blok oynatma alanı,
  arka planda okunan sanatçı/süre kolonları, 110+ kolonda albüm/kapak paneli ve
  bağlama duyarlı kısayol satırı. Parite maddeleri değişmedi (100/100).
