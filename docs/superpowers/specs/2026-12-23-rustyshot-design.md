# RustyShot tasarımı

**Amaç:** Windows'ta olabildiğince az RAM/CPU kullanan, çok hızlı ve kullanışlı bir screenshot programı.

## Hedefler
- Boşta %0 CPU ve birkaç MB RAM: tek süreç, tek iş parçacığı, `GetMessage` ile bekleme, zamanlayıcı yok.
- Kısayola basınca seçim ekranı anında açılır; fare hareketinde yalnızca değişen bölge çizilir.
- Kısayollar: `Print Screen` alan, `Ctrl+Print Screen` tam ekran, `Alt+Print Screen` aktif pencere.
- Seçim: sürükle ya da pencereye tıkla; piksel boyutu ve büyüteç; taşıma ve boyutlandırma.
- Çizim: kalem, fosforlu kalem, çizgi, ok, dikdörtgen, elips, üçgen, eşkenar dörtgen, yazı, mozaik
  bulanıklaştırma; dolgu, 8 renk, kalınlık, geri al/yinele; `Shift` ile kare/daire/45°.
- `Enter`/`Ctrl+C` kopyalar, `Ctrl+S` kaydeder, `Esc` iptal eder.
- Kayıt: `Resimler\RustyShot\RustyShot_YYYY-AA-GG_SS-DD-ss.png`; var olan dosyanın üzerine yazılmaz.
- Tepsi menüsü, ini ayar dosyası, "Windows ile başlat" (varsayılan kapalı).
- Kısayol doluysa kullanıcı uyarılır; Windows ayarı değiştirilmez.

## Kapsam dışı
Buluta yükleme, video, hesap, ağ bağlantısı, Windows dışı platformlar.

## Yaklaşımlar
1. **Saf Win32 + GDI+ (seçilen):** en düşük RAM, en hızlı açılış; arayüz elle çizilir.
2. egui/iced: kolay arayüz, ama GPU bağlamı onlarca MB ve daha yavaş açılış.
3. Tauri: en kolay arayüz, ama WebView2 süreçleri asıl amaca ters.

## Kararlar
- GDI+ yalnızca seçim ekranı açıkken yüklenir, kapanınca bırakılır.
- Arayüz Windows dili Türkçe ise Türkçe, değilse İngilizce.
- Tam ekran ve pencere yakalama varsayılan olarak hem kopyalar hem kaydeder (`quick_action`).
