# God of War Collection — PlayStation® 4 Hub Launcher

**God of War Collection**, PlayStation 4 Dashboard (Orbis OS Dynamic Menu) arayüzünden esinlenerek tasarlanmış, efsanevi God of War serisindeki tüm oyunları tek bir çatı altında toplayan modern, hızlı ve konsol deneyimi sunan genel bir launcher'dır.

---

## 🎮 Dahil Edilen Oyunlar ve Platformlar

| Oyun Başlığı | Çıkış Yılı | Orijinal Platform | Hedef Motor / Emülatör |
| :--- | :---: | :---: | :--- |
| **God of War** | 2005 | PlayStation 2 | PCSX2 (`/usr/bin/pcsx2`) |
| **God of War II** | 2007 | PlayStation 2 | PCSX2 (`/usr/bin/pcsx2`) |
| **God of War: Chains of Olympus** | 2008 | PlayStation Portable | PPSSPP (`/usr/bin/ppsspp`) / RPCS3 |
| **God of War III Remastered** | 2010/2015 | PlayStation 4 / PC | **GOW3 PC Launcher** (`gow3-launcher`) |
| **God of War: Ghost of Sparta** | 2010 | PlayStation Portable | PPSSPP (`/usr/bin/ppsspp`) / RPCS3 |
| **God of War: Ascension** | 2013 | PlayStation 3 | RPCS3 (`/usr/bin/rpcs3`) |

---

## ✨ PS4 Dashboard Deneyimi ve Özellikleri

1. **Dinamik Arka Plan (Live Dynamic Background):**
   * Seçilen oyunun 1080p yüksek çözünürlüklü sinematik arka planı ekrana yansır.
   * PlayStation'a özgü yumuşak üst ve alt vignette (karartma) ve mavi ortam dalgası.
2. **PS4 Dinamik Oyun Şeridi (Carousel Shelf):**
   * Oyun kapakları yatay vitrin üzerinde akıcı şekilde kayar.
   * Seçili oyun **büyür (zoom)**, beyaz ve neon mavi PlayStation odak çerçevesiyle parlar.
   * Her kapağın üzerinde platform rozeti (`PS4`, `PS3`, `PS2`, `PSP`) bulunur.
3. **Üst Fonksiyon Çubuğu (Function Bar):**
   * PlayStation logosu & God of War Spartan arması.
   * Kratos dairesel profil avatarı, kullanıcı adı (`ScreamAngel`), çevrimiçi göstergesi.
   * Kupa özeti, canlı dijital saat ve ses aç/kapat kontrolleri.
4. **İkonik PS4 Eylem Butonları:**
   * **[ ✕ BAŞLAT ]**: Tek tuşla veya Enter ile seçili oyunu emülatörde tam ekran başlatır.
   * **[ ⬡ GOW3 GELİŞMİŞ LAUNCHER ]**: God of War 3 seçildiğinde, kullanıcının mevcut 6 sekmeli dev GOW3 Launcher'ını (Mod Manager, Shader Compiler, Tuner, Discord RPC) tek tıkla açar!
   * **[ △ AYARLAR / YAPILANDIR ]**: Oyunun ISO/ROM yolunu seçme, emülatör belirleme ve parametre düzenleme.
   * **[ ℹ HİKAYE ]**: Kratos'un o oyundaki destanını, intikam öyküsünü ve düşmanlarını anlatan özet paneli.
   * **[ 🏆 KUPALAR ]**: O oyuna özel PlayStation Platin, Altın, Gümüş kupaları ve başarım açıklamaları.
5. **Ses Motoru (PS4 System Sounds):**
   * Navigasyon klik sesi (`nav.wav`)
   * Onay ve açılış zili (`confirm.wav`)
   * Oyun başlatma efekti (`launch.wav`)
   * Arka planda God of War epik tema müziği desteği (Açılıp kapatılabilir).

---

## 🕹 Kontroller

| Eylem | Klavye Tuşları | Gamepad / PS Kolu |
| :--- | :---: | :---: |
| **Oyun Değiştir** | `←` / `→` veya `A` / `D` | D-Pad Sol / Sağ |
| **Oyunu Başlat** | `Enter` veya `Space` | `✕` (Cross / A) |
| **Ayarları Aç** | `S` veya `Tab` | `△` (Triangle / Y) |
| **Geri / Çıkış** | `Escape` | `◯` (Circle / B) |

---

## 🚀 Başlatma

Klasör içindeki `start.sh` komutu ile veya doğrudan binary ile çalıştırılabilir:

```bash
cd "/home/screamangel/İndirilenler/GOW3 Emu Linux/GOW-Genel-launcher"
./start.sh
```
