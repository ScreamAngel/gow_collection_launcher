# God of War Collection — PlayStation® 4 Hub Launcher

**God of War Collection**, PlayStation 4 Dashboard (Orbis OS Dynamic Menu) arayüzünden esinlenerek tasarlanmış, efsanevi God of War serisindeki tüm oyunları tek bir çatı altında toplayan modern, hızlı ve konsol deneyimi sunan genel bir launcher'dır.

---

   [![Platform](https://img.shields.io/badge/Platform-Windows%20%7C%20Linux-orange.svg)](https://kernel.org)                                                                        
   [![Launcher](https://img.shields.io/badge/Launcher-Rust%20%2F%20egui-blue.svg)](https://www.rust-lang.org)                                                                            
   [![Vulkan](https://img.shields.io/badge/Graphics-Vulkan%201.3-red.svg)](https://www.vulkan.org)   

## 🎮 Dahil Edilen Oyunlar ve Platformlar

| Oyun Başlığı | Çıkış Yılı | Orijinal Platform | Hedef Motor / Emülatör |
| :--- | :---: | :---: | :--- |
| **God of War** | 2005 | PlayStation 2 | PCSX2 |
| **God of War II** | 2007 | PlayStation 2 | PCSX2 |
| **God of War: Chains of Olympus** | 2008 | PlayStation Portable | PPSSPP |
| **God of War III Remastered** | 2010/2015 | PlayStation 4 / PC | [**GOW3 PC Launcher**](https://github.com/ScreamAngel/gow3_launcher/releases) |
| **God of War: Ghost of Sparta** | 2010 | PlayStation Portable | PPSSPP |
| **God of War: Ascension** | 2013 | PlayStation 3 | RPCS3 |

---

<img width="1919" height="1078" alt="image" src="https://github.com/user-attachments/assets/1863a53d-03fa-4e4f-acd9-c988e6519002" />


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


---

## 🕹 Kontroller

| Eylem | Klavye Tuşları | Gamepad / PS Kolu |
| :--- | :---: | :---: |
| **Oyun Değiştir** | `←` / `→` veya `A` / `D` | D-Pad Sol / Sağ |
| **Oyunu Başlat** | `Enter` veya `Space` | `✕` (Cross / A) |
| **Ayarları Aç** | `S` veya `Tab` | `△` (Triangle / Y) |
| **Geri / Çıkış** | `Escape` | `◯` (Circle / B) |

---

## 💻 Linux, Windows ve Dual-Boot Desteği

Launcher hem **Linux** (`./gow-hub`) hem de **Windows** (`gow-hub.exe`) üzerinde yerel olarak çalışır ve **Dual-Boot** sistemler için paylaşılan klasörden sorunsuz kullanım sunar:

* **Dual-Boot Akıllı Yapılandırma:** `gow_hub_config.json` içerisinde Linux (`games`) ve Windows (`games_windows`) oyun/emülatör yolları birbirinden ayrı saklanır. İşletim sistemi değiştirdiğinizde yollarınız silinmez; profiliniz, ses ayarlarınız, toplam oynama süreniz ve kupalarınız (`trophies_state.json`) her iki sistemde de ortak kalır.
* **Performans Modu (GameMode):** Linux'ta `gamemoderun` (Feral GameMode), Windows'ta dahili `HIGH_PRIORITY_CLASS` (Yüksek İşlem Önceliği) otomatik uygulanır.
* **Discord Rich Presence:** Linux'ta Unix Socket, Windows'ta Named Pipe (`\\.\pipe\discord-ipc-*`) üzerinden çalışır.

### Çalıştırma
* **Linux:** `./gow-hub`
* **Windows:** `gow-hub.exe` (doğrudan GUI olarak açılır, arka planda konsol penceresi açılmaz)

---

> **Disclaimer:** God of War is a registered trademark of Sony Interactive Entertainment LLC and Santa Monica Studio. This repository **does not contain any copyrighted game assets, ROMs, or binaries**. Users must supply their own legally obtained game files.

