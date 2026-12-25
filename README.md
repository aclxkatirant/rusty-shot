<div align="center">

<img src="assets/logo.svg" width="128" alt="RustyShot logosu: gövdesi kamera lensi olan bir yengeç">

# RustyShot

**Windows için küçücük ve çok hızlı ekran görüntüsü programı.**

[![Lisans: MIT](https://img.shields.io/badge/lisans-MIT-D9572B)](LICENSE)
![Windows 10 ve 11](https://img.shields.io/badge/Windows-10%20%7C%2011-2A1A14)
![Rust 2024](https://img.shields.io/badge/Rust-2024-2A1A14?logo=rust)

Türkçe · [English](README.en.md)

<img src="docs/images/edit.png" width="860" alt="Seçilen alanın üzerine ok, elips, yazı ve bulanıklaştırma eklenmiş; altta araç çubuğu">

</div>

`Print Screen`'e bas, alanı seç, üzerine çiz, `Enter` ile kopyala. RustyShot kalan zamanda
sistem tepsisinde bekler ve neredeyse hiç kaynak harcamaz.

## Ne kadar hafif?

| | |
|---|---|
| Program boyutu | **453 KB**, tek dosya, kurulum yok |
| Beklerken RAM | **2–4 MB** (özel bellek) |
| Beklerken CPU | **%0** |
| Kısayoldan seçim ekranına | **yaklaşık 50 ms** |
| Sürüklerken bir kare | **yaklaşık 0,5 ms** |
| Tam ekranı yakalayıp PNG kaydetme | **yaklaşık 35 ms** |

<sub>Tek bir Windows 11 bilgisayarda, 2560×1440 ekranda ölçüldü. Seçim ekranı açıkken RAM
kullanımı geçici olarak 55 MB civarına çıkar, kapanınca geri verilir.</sub>

## Neler yapar?

- **Alan ya da pencere seçer.** Sürükle veya bir pencereye tıkla. Büyüteç, pikseli ve renk kodunu gösterir.
- **Üzerine çizer.** Kalem, fosforlu kalem, çizgi, ok, dikdörtgen, elips, üçgen, eşkenar dörtgen ve yazı.
- **Bilgi gizler.** Bulanıklaştırma aracı seçtiğin yeri mozaikler. Parola gibi önemli bilgiler için içi dolu dikdörtgen daha güvenlidir.
- **Hatanı geri alır.** Sınırsız geri al ve yinele.
- **İnternete bağlanmaz.** Hesap yok, yükleme yok, takip yok.

<div align="center">
<img src="docs/images/select.png" width="860" alt="Fare altındaki pencere vurgulanmış, yanında büyüteç">
</div>

## Kurulum

**[rusty-shot.exe dosyasını indir](https://github.com/aclxkatirant/rusty-shot/releases/latest/download/rusty-shot.exe)** ve çalıştır. Kurulum gerekmez.

Program dijital olarak imzalı olmadığı için Windows ilk açılışta SmartScreen uyarısı gösterebilir.
İstersen [Rust](https://rustup.rs) ile kendin derleyebilirsin:

```powershell
git clone https://github.com/aclxkatirant/rusty-shot.git
cd rusty-shot
cargo build --release
.\target\release\rusty-shot.exe
```

`rusty-shot.exe` tek başına çalışır, istediğin klasöre taşıyabilirsin. İlk açılışta
Windows ile otomatik başlamak isteyip istemediğini sorar. Kararını sonra tepsi simgesine sağ tıklayıp
**Windows ile başlat**'tan değiştirebilirsin.

RustyShot saatin yanındaki gizli simgelerde (**^**) bekler. Hep görünsün istersen simgeyi oradan görev
çubuğuna sürükle.

## Kısayollar

| Her yerde | |
|---|---|
| `Print Screen` | Alan seç |
| `Ctrl` + `Print Screen` | Bütün ekranları kopyala ve kaydet |
| `Alt` + `Print Screen` | Aktif pencereyi kopyala ve kaydet |

| Seçim ekranında | |
|---|---|
| `Enter`, `Ctrl` + `C`, çift tık | Kopyala (çift tık: taşıma aracıyla) |
| `Ctrl` + `S` | Kaydet |
| `Esc` | İptal |
| Sağ tık | Bir adım geri |
| `Ctrl` + `A` | Bütün ekranı seç |
| Ok tuşları | Seçimi 1 piksel kaydır, `Shift` ile 10 |
| `Ctrl` + `Z`, `Ctrl` + `Y` | Geri al, yinele |

| Çizerken | |
|---|---|
| `1` `2` | Kalem, fosforlu kalem |
| `3` `4` | Çizgi, ok |
| `5` `6` `7` `8` | Dikdörtgen, elips, üçgen, eşkenar dörtgen |
| `9` `0` | Yazı, bulanıklaştır |
| `V` | Taşı ve boyutlandır |
| `F` | Şekillerin içini doldur |
| Fare tekerleği | Kalınlık ve yazı boyutu |
| `Shift` basılı | Kare, daire, 45° çizgi |

## Ayarlar

Tepsi menüsünden **Ayarları düzenle**'yi seç, dosyayı kaydet, sonra **Ayarları yenile**'ye bas.

```ini
hotkey_region = PrintScreen
hotkey_full = Ctrl+PrintScreen
hotkey_window = Alt+PrintScreen

# Boşsa Resimler\RustyShot
save_dir =

# Tam ekran ve pencere: both, copy, save
quick_action = both

notify = true
```

Dosya `%APPDATA%\RustyShot\config.ini` yolundadır. Taşınabilir kullanım için exe'nin yanına bir
`config.ini` koyman yeterli.

Komut satırından da çalışır: `rusty-shot.exe --region`, `--full`, `--window`, `--quit`.

<details>
<summary><b>Nasıl bu kadar hafif?</b></summary>

- Arayüz kütüphanesi yok. Her şey doğrudan Win32 ile çiziliyor; yalnızca `windows-sys` ve `png` kullanılıyor.
- Beklerken tek iş parçacığı var ve Windows'tan mesaj gelene kadar uyuyor. Zamanlayıcı yok.
- Fare hareket ettiğinde ekranın tamamı değil, yalnızca değişen bölge yeniden çiziliyor.
- Çizim için gereken GDI+ yalnızca seçim ekranı açıkken yükleniyor.

Windows 11, `Print Screen` tuşunu Ekran Alıntısı Aracı'na ayırır ve diğer programlara iletmez. RustyShot
bu durumda tuşu bir klavye kancasıyla yakalar. Kanca yalnızca `Print Screen`'e bakar, başka hiçbir tuşu
kaydetmez ve Windows ayarını değiştirmez. Kod: [`src/prtsc.rs`](src/prtsc.rs).

</details>

<details>
<summary><b>Geliştirme</b></summary>

```powershell
cargo test
cargo test --release bench -- --ignored --nocapture
```

Tasarım: [`docs/superpowers/specs`](docs/superpowers/specs). Kod haritası:

| Dosya | Görevi |
|---|---|
| `main.rs`, `tray.rs`, `prtsc.rs` | Tepsi, kısayollar, komutlar |
| `capture.rs`, `export.rs` | Ekranı okuma, pano ve PNG |
| `overlay.rs`, `toolbar.rs` | Seçim ekranı ve araç çubuğu |
| `shapes.rs`, `gdip.rs` | Şekiller ve GDI+ |

</details>

## Lisans

[MIT](LICENSE)
