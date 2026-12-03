# pmusic-rs yol haritası

Bu belge pmusic-rs'in bundan sonraki yönünü tanımlar. İki ana hedef var:

1. **Düşük donanımda rahat çalışan bir oynatıcı.** Eski bir dizüstünde, tek
   çekirdekli bir sunucuda, Raspberry Pi'de veya SSH üzerinden açıldığında da
   akıcı ve hafif kalmalı.
2. **Arayüzün baştan elden geçirilmesi.** Arayüz göze sade, klavyeyle hızlı
   kullanılır ve küçük terminallerde anlaşılır olmalı.

Kapsamı `kurallar.md` belirler: yerel müzik önce gelir, minimalizm korunur,
kullanıcı verisi güvendedir. Bu haritadaki her madde de o süzgeçten geçer.
Maddeler tamamlandıkça `news.md`'ye yazılır ve burada işaretlenir.

---

## Performans bütçesi

Performans hedefleri ölçülebilir olmalı. Aşağıdaki bütçe CI'da ve referans
düşük donanımda takip edilir. Sayıların hepsi release build içindir.

| Ölçüm | Bugün (2026-11-15) | Hedef |
|---|---:|---:|
| İlk TUI karesi (4k parça, sıcak önbellek) | 19,6 ms (PTY) · bench: 3,8 ms; 50k: 43 ms ✅ | ≤ 15 ms; 50k parçada ≤ 60 ms |
| İlk karede RSS | bench: 7,0 MiB (4k) ✅, 16,6 MiB (50k) ✅ (2026-12-03) | ≤ 10 MiB (4k), ≤ 25 MiB (50k) |
| Boşta CPU (oynatma yok) | %0,95 → **%0** (2026-12-02) ✅ | ~0: yalnız olay gelince uyanmalı |
| Çalarken CPU (MP3 320k, tek çekirdek) | sessiz WAV: %2,6 → %0,73; MP3 ölçülmedi | ≤ %3 (modern), ≤ %10 (referans düşük donanım) |
| Saniyedeki uyanma (oynatma sırasında) | ana döngü ~4, ses geri çağrısı 10 ✅; PipeWire data-loop ~94 (sunucu) | ≤ 2 ana döngü; ses tamponu Faz 1.3 |
| Stripped binary, varsayılan özellikler | 7,54 → 5,72 MB ✅ (2026-12-03) | ≤ 6 MB |
| Stripped binary, `--no-default-features` | 3,38 MB ❌ (2026-12-03) | ≤ 3 MB |
| 50k parçalık soğuk tarama | ölçülmedi | ≤ 2 sn (SSD), ilerleme görünür |

*Özelliksiz binary notu (2026-12-03):* kalan 3,38 MB'ın en büyük parçaları
künye okuyucu lofty (~500 KiB), standart kütüphane ve Symphonia çözücüleri.
3 MB için yerel oynatıcının bir parçasını (künye ya da katalog) çıkarmak
gerekir; bu, sade bir yerel oynatıcının işini bozacağı için yapılmadı.

**Referans düşük donanım:** 2 GB RAM, 2 çekirdekli eski x86_64 (ör. Atom veya
Celeron) ve Raspberry Pi 4 (aarch64). Önce ölçüm yapılır, sonra hedefler
gerekirse düzeltilir.

---

## Faz 0 — Sabit zemin: ilk sürüm ve ölçüm altyapısı

Önce bir referans noktası gerekiyor; ölçemediğimiz şeyi iyileştiremeyiz.

- [ ] `v0.1.0` tag'i atılır; `release.yml` ve Arch PKGBUILD uçtan uca
      doğrulanır. *Hazır (2026-12-02): release adımları yerelde
      denendi (damga, paket, SHA-256), PKGBUILD sözdizimi geçerli. Tag,
      sahibinin onayıyla atılacak.*
- [x] Yerel kurulum HEAD'e güncellenir. *(2026-12-03) `~/.local/bin/pmusic`
      → `73a160d`; önceki ikili `~/.local/share/pmusic-backups/` altında.*
- [x] **Ölçüm komutu:** `pmusic bench` (ya da `xtask bench`). Sentetik
      fixture'larla (1k, 10k, 50k parça) ilk kare, RSS, tarama ve metadata
      indeksleme süresini ölçüp JSON yazar.
- [x] **Boşta ve çalarken CPU ölçümü:** `tools/measure.py` — PTY içinde
      yalıtılmış koşu; `/proc/<pid>/task` ile CPU süresi, uyanma ve RSS.
      (2026-12-02)
- [x] **CI'da performans kapısı:** bench sonucu bütçenin %20'sinden fazla
      kötüleşirse uyarı verilir. Paylaşımlı CI makineleri gürültülü olduğu
      için kesin kapı yerel referans makinede uygulanır.
- [x] `aarch64-unknown-linux-gnu` derlemesi CI'a ve release'e eklendi
      (yerel ARM runner; çapraz derleme gerekmedi).

## Faz 1 — Performans: olay güdümlü çekirdek

Asıl kazanç burada. Bugünkü döngü her turda koşulsuz yeniden çiziyor ve
boştayken bile saniyede bir uyanıyor (`run.rs` → `event_loop`, `app.rs` →
`IDLE_TICK`/`PLAYING_TICK`).

### 1.1 Çizim ve olay döngüsü
- [x] **Kirli bayrak (dirty flag):** durum değişmedikçe `terminal.draw`
      çağrılmaz. Tuş, fare, boyut değişimi, worker mesajı ve saniyesi değişen
      ilerleme çubuğu çizimi tetikler.
- [x] **Tek kanallı olay döngüsü:** crossterm olayları, ses motoru
      bildirimleri (bitti/hata), dosya izleyici, probe/artwork ve indirme
      worker'ları tek bir `mpsc` kanalında birleşir. Sabit aralıklı tick
      yerine bir sonraki anlamlı ana kadar uyunur.
- [x] Boşta (oynatma yok, bildirim yok) **sıfır periyodik uyanma**.
- [x] **Tembel ses cihazı:** ilk çalmada açılır, 15 sn boşta kalınca kapanır;
      boştaki uyanmaların asıl kaynağı açık cihaz akışıydı (~117 /sn).
- [x] Dosya izleyici erişim olaylarını yok sayar; yeniden tarama debounce'lu
      (künye okuma ↔ tarama geri besleme döngüsü düzeltildi).
- [x] Görünür liste değişmedikçe künye indeksi yeniden taranmaz.
- [x] Oynatma sırasında ilerleme yalnız gösterilen saniye değişince
      güncellenir; `tick_interval` yerine `App::next_wake`.
- [x] Liste satırları yalnız görünür pencere için üretilir (sanallaştırma);
      50k parçada kaydırma O(görünür satır) olur. (2026-12-03)

### 1.2 Bellek ve veri düzeni
- [x] Kütüphane modeli kompaktlaştırılır: yollar tek bir arena/`Box<str>`
      havuzunda, parça başına sabit boyutlu kayıt; tekrarlanan sanatçı/albüm
      dizgileri bir kez saklanır (interning). *(2026-12-03) Asıl israf
      taranan ağacın her klasörde alt ağacıyla kopyalanmasıydı; ağaç artık
      kopyalanmadan düz listeye taşınıyor, uzantı parça başına ayrılmıyor.
      50k parçada RSS 28,6 → 16,6 MiB. Arena ve interning ölçüm sonrası
      gereksiz bulundu (künye yalnız görünür klasörler için tutuluyor).*
- [x] Metadata indeksi diske önbelleklenir
      (`~/.cache/pmusic/meta.bin`, mtime+boyut anahtarlı). İkinci açılışta
      etiketler dosyalardan tekrar okunmaz. *(2026-12-03) Tek dosya yerine
      klasör başına `~/.cache/pmusic/meta/<özet>.bin`: belleğe yalnız bakılan
      klasör girer. Silinen klasörlerin dosyaları açılışta temizlenir.*
- [x] Probe paralelliği çekirdek sayısına göre sınırlanır; düşük donanımda
      arka plan indeksi arayüzü ve sesi aç bırakmaz. Ses thread'i en yüksek
      önceliği alır, indeks thread'leri `nice`'lanır. *(2026-12-03) Sabit
      havuz (çekirdeklerin yarısı, 1–4), işçiler ve kapak işi `nice 10`. Ses
      thread'inin önceliğini yükseltmek yetki ister; onun yerine arka plan
      düşürüldü.*
- [x] Kapak görüntüleri boyut anahtarlı LRU önbellekte tutulur ve sınırlı
      bellek kullanır. *(2026-12-03) En çok 8 kayıt ve 1 MiB.*

### 1.3 Ses yolu
- [x] Çalarken CPU profillenir (`perf`, `cargo flamegraph`); çözücü ve
      resampler maliyeti ayrı ayrı ölçülür. *(2026-12-03) `pmusic bench
      --decode DOSYA` ve `tools/measure.py` thread bazında uyanma dökümü.
      48 kHz MP3: çözme %0,13, yeniden örnekleme %0,06 (tek çekirdek). Çalarken
      uyanmaların ~94/sn'si PipeWire'ın süreç içi `data-loop` thread'i (sunucu
      quantum'u, uygulamadan düşürülemez); pmusic'in kendi thread'leri ~14/sn.*
- [x] Gereksiz resample'dan kaçınılır: cihaz kaynak örnekleme hızını
      destekliyorsa doğrudan oradan açılır. *(2026-12-03) Hız değişince cihaz
      yeniden açılır; `ui.json` → `match_sample_rate`.*
- [x] Tampon boyutu ayarlanabilir olur (düşük donanımda takılmayı önlemek
      için daha büyük tampon). *(2026-12-03) `ui.json` → `audio_buffer_ms`
      (20–1000, varsayılan 100; önceki rodio varsayılanı 50).*

### 1.4 Binary ve bağımlılıklar
- [x] **Cargo özellik bayrakları (features):** `lua`, `online` (arama, store,
      iTunes kapak), `cover`, `watch`, `games`. Varsayılan paket hepsini
      içerir; `--no-default-features` yalnız yerel oynatıcıyı derler.
      *(2026-12-03) Kapalı özellik arayüzde kalır ama "bu derlemede yok"
      bildirimi verir. CI her bayrağı tek başına ve hiçbiri olmadan dener.*
- [x] Release profili: `lto = "fat"`, `codegen-units = 1`, `panic = "abort"`
      denenir; kazanç ölçülerek karar verilir. *(2026-12-03) Üçü de alındı:
      8,05 → 5,82 MB. `panic = "abort"` için terminali geri yükleyen panik
      kancası eklendi (önceden panikte terminal de bozuk kalıyordu).*
- [x] `chrono` gibi ağır bağımlılıkların gerçekten gerekip gerekmediği
      gözden geçirilir; `cargo bloat` raporu README'ye eklenir.
      *(2026-12-03) `tools/size_report.py` (nm tabanlı). chrono ~66 KiB ve
      dinleme istatistiklerinin yerel saat dilimli tarih biçimi için gerekli;
      kaldı. Soğuk yoldaki büyük crate'ler `opt-level = "s"` ile derleniyor.
      lofty'nin zlib özelliği kapatılamadı (lofty 0.25.5 o hâliyle
      derlenmiyor).*

## Faz 2 — Arayüzün baştan tasarımı

Hedef: göze sade, öğrenmesi kolay, klavyede hızlı ve 80×24'te bile tam
kullanılabilir bir arayüz. Tasarım Faz 1'in olay güdümlü çizim modeli üzerine
kurulur; görsel zenginlik performans bütçesini aşmamalı.

### 2.1 Tasarım ilkeleri
1. **İçerik önce:** çerçeve, başlık ve süs en aza iner; ekranın çoğu parça
   listesine kalır.
2. **Tek odak:** her an tek bir etkin bölüm vardır ve nerede olduğun açıkça
   bellidir.
3. **Kademeli ayrıntı:** dar terminalde yalnız gerekli olan görünür; genişlik
   arttıkça kolon ve paneller eklenir.
4. **Tutarlı klavye modeli:** gezinme (`j/k`, `g/G`, `/`), eylemler ve komut
   modu (`:`) her görünümde aynı anlamı taşır.
5. **Düşük renk desteği:** 16 renkli konsolda ve `NO_COLOR` ortamında da
   okunaklıdır; Unicode çizgi karakterleri olmadan ASCII moduna düşebilir.

### 2.2 Yapı
- [x] **Görünüm modeli:** Kütüphane (klasör/sanatçı/albüm), Kuyruk,
      Çalma listeleri, Arama, İstatistik. Sekme satırı ya da sayı tuşlarıyla
      (`1`–`5`) geçiş yapılır; bugünkü panel kalabalığı azalır.
      *Karar (2026-12-03): üç sekme — Kütüphane, Kuyruk, İstatistik. Çalma
      listeleri `:playlist`, arama `/` katmanı olarak kaldı.*
- [x] **Kalıcı mini oynatıcı çubuğu:** alt kısımda tek satır (dar ekranda)
      ya da iki satır; parça, ilerleme, ses ve tekrar durumunu gösterir.
- [x] **Bulanık arama (fuzzy finder):** her görünümde `/` ile açılır ve
      anlık filtreler; sonuçlar sanallaştırılmış listede gösterilir.
- [x] **Komut paleti:** `:` ile açılır; geçmiş, tamamlama ve satır içi
      yardım içerir (Go'daki `command`/`commandline` davranışıyla uyumlu).
- [x] **Bildirimler ve hatalar** tek bir durum satırında toplanır; hatalar
      çözüm önerisiyle gösterilir (kurallar madde 10).
- [x] Albüm/kapak paneli isteğe bağlı olur ve kapatılabilir; kapalıyken hiç
      kaynak harcamaz.

### 2.3 Tema ve erişilebilirlik
- [x] Tema dosyası (TOML ya da mevcut Lua teması); hazır açık, koyu ve
      16 renk temaları gelir. *Lua teması korundu; hazır temalar ve seçim
      `ui.json`'da.*
- [x] `NO_COLOR`, ASCII çerçeve ve yüksek kontrast modları eklenir.
- [x] Tüm kısayollar `?` ile açılan aranabilir bir yardım ekranında
      listelenir; kısayollar config'ten yeniden atanabilir.

### 2.4 Geçiş ve uyumluluk
- [x] Mevcut kısayollar korunur; değişen her kısayol için README ve
      `news.md`'de geçiş notu yazılır (kurallar madde 6).
- [x] Buffer tabanlı görsel testler (snapshot) 80×24, 100×30, 120×34 ve
      160×40 boyutlarında tutulur; her tasarım değişikliği bunları günceller.
- [x] Tasarım önce ASCII taslak ve önizleme görselleriyle onaylanır, sonra
      kodlanır. *Taslak yerine metin snapshot'ları tasarım kaydı oldu
      (`crates/pmusic-tui/src/snapshots/`).*

## Faz 3 — Parite açığını kapatmak

Faz 1'deki olay döngüsü bu maddelerin çoğunu doğal olarak çözer.

- [x] Store senkronu iptal edilebilir arka plan işine taşınır; ilerleme
      durum satırında görünür, `Esc` ile iptal edilir. (2026-12-03)
- [x] Store'dan tek varlık indirme (bugün tüm manifest iniyor). *(2026-12-03)
      Kurulu öğeler Go gibi ağsız açılıp kapanır.*
- [x] `:stats` filtre ve sıralama etkileşimleri Go sürümüyle eşitlenir.
      *(2026-12-03) Varsayılan kapsam bugün, harf duyarsız kapsam, Go başlık
      ve süre biçimi, `PgUp`/`PgDn`/`g`/`G`.*
- [x] Go'daki Lua eklentileri tek tek çalıştırılarak denenir. *(2026-12-03)
      7 eklenti, 3 tema ve örnek `init.lua`: `pmusic-lua/tests/go_plugins.rs`.*
- [x] Go `ui` testlerinin eksik kalanları taşınır; `PARITY-SCORE.md`
      yeniden puanlanır. *(2026-12-03) 87,7 → 93,35. Bulunan iki açık
      düzeltildi: kuyruk kayıt hatası bilgi iletisiyle eziliyordu; komut adları
      harf duyarlıydı ve yazım hatası önerisi yoktu.*

## Faz 4 — Gerçek kullanım ve Go'nun emekliye ayrılması

- [ ] Gerçek, büyük bir arşivle (binlerce parça) bir hafta günlük kullanım;
      ölçümler referans düşük donanımda da tekrarlanır.
- [ ] Sonuçlar yeterliyse `/usr/bin/pmusic` (Go) yerine Rust sürümü geçer;
      Go deposu salt okunur referans olarak kalır.
- [ ] `v1.0.0`: performans bütçesi tutuyor, yeni arayüz kararlı, parite
      ≥ %95.

## Faz 5 — Seçmeli iyileştirmeler

Yalnız yerel dinleme deneyimini doğrudan iyileştirenler ve performans
bütçesini bozmayanlar alınır.

- [x] OGG/Vorbis, Opus ve AAC (rodio/Symphonia özellikleri; yeni bağımlılık
      yok, ayrı feature bayrağı). *(2026-12-03) OGG/Vorbis ve AAC/M4A
      `formats` arkasında. Opus yapılamadı: Symphonia 0.5'te çözücü yok;
      açık hatayla reddediliyor (`pmusic-audio/tests/formats.rs`).*
- [x] MPRIS (D-Bus): masaüstü medya tuşları. `mpris` feature'ı arkasında,
      varsayılanda açık; sunucu derlemelerinde kapalı. *(2026-12-03) zbus 6;
      tek `pmusic-dbus` iş parçacığı, konum istekte hesaplanır. Boşta 0
      uyanma, çalarken ek uyanma yok (ölçüldü). Oturum veri yolunda uçtan uca
      test; gerçek ikili `playerctl` ile denendi.*
- [x] Boşluksuz (gapless) çalma ve ReplayGain. *(2026-12-03) Sıradaki parça
      bitişe 4 sn kala aynı akışa eklenir; kuyruk/tekrar sonradan değişirse
      doğru parçaya geçilir. ReplayGain parça/albüm/kapalı, tepe sınırlı;
      `ui.json` → `replay_gain`, `gapless`.*
- [x] Idle engelleme için D-Bus ScreenSaver API'si (`systemd-inhibit` alt
      süreci yerine). *(2026-12-03) MPRIS ile aynı bağlantı; hizmet yoksa
      `systemd-inhibit` yedeği.*

## Kapsam dışı

`kurallar.md` madde 1, 2 ve 14 gereği bunlar planlanmıyor: streaming
servisleri, hesap/bulut senkronu, ses görselleştirici, video, telemetri.

---

## Çalışma kuralları

- Her performans iddiası `pmusic bench` çıktısıyla desteklenir; README'deki
  tablo yalnız ölçümle güncellenir.
- Her faz kendi içinde küçük ve gönderilebilir commit'lere bölünür; her
  commit `cargo fmt`, `test`, `clippy -D warnings` ve release build'den
  geçer.
- Önerilen sıra: **Faz 0 → Faz 1.1 → Faz 2 → Faz 1.2–1.4 → Faz 3 → Faz 4.**
  Yeni arayüz, eski çizim modelinin üzerine değil olay güdümlü çekirdeğin
  üzerine kurulur; bu sayede aynı kod iki kez yazılmaz.
