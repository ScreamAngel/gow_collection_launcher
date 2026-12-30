# God of War Collection — PlayStation® 4 Hub Launcher (`v0.6`)

**God of War Collection** is a universal launcher designed with inspiration from the PlayStation 4 Dashboard (Orbis OS Dynamic Menu) interface, offering a modern, fast, and console-like experience that brings together all the games in the legendary God of War series under one roof.

---

   [![Version](https://img.shields.io/badge/Version-v0.6.0-00a8ff.svg)](https://github.com/ScreamAngel/gow_collection_launcher/releases)
   [![Platform](https://img.shields.io/badge/Platform-Windows%20%7C%20Linux-orange.svg)](https://kernel.org)
   [![Launcher](https://img.shields.io/badge/Launcher-Rust%20%2F%20egui-blue.svg)](https://www.rust-lang.org)
   [![Vulkan](https://img.shields.io/badge/Graphics-Vulkan%201.3-red.svg)](https://www.vulkan.org)


   

   
   
   <img width="720" height="405" alt="demo_optimize" src="https://github.com/user-attachments/assets/6a6411b0-bd50-4b1c-8d83-c3bdf84be473" />

   ---

   <img width="720" height="405" alt="demo" src="https://github.com/user-attachments/assets/4528f1e5-070b-4723-ad44-02a2e7096629" />



## 🎮 Included Games and Platforms

| Game Title | Release Year | Original Platform | Target Engine / Emulator |
| :--- | :---: | :---: | :--- |
| **God of War** | 2005 | PlayStation 2 | [**PCSX2**](https://pcsx2.net/) |
| **God of War II** | 2007 | PlayStation 2 | [**PCSX2**](https://pcsx2.net/) |
| **God of War: Chains of Olympus** | 2008 | PlayStation Portable | [**PPSSPP**](https://www.ppsspp.org/) |
| **God of War III Remastered** | 2010/2015 | PlayStation 4 / PC | [**GOW3 PC Launcher**](https://github.com/ScreamAngel/gow3_launcher/releases) |
| **God of War: Ghost of Sparta** | 2010 | PlayStation Portable | [**PPSSPP**](https://www.ppsspp.org/) |
| **God of War: Ascension** | 2013 | PlayStation 3 | [**RPCS3**](https://rpcs3.net/) |

---

<img width="1919" height="1078" alt="image" src="https://github.com/user-attachments/assets/1863a53d-03fa-4e4f-acd9-c988e6519002" />




## ✨ PS4 Dashboard Experience and Features (`v0.6`)

1. **PS4-Style Startup Sequence, First-Time Setup Wizard & Guided Tour:**
   * **Cold-Boot Sequence & Reboot Animation:** Optional PlayStation cold-boot intro (`SCREAMANGEL` brand splash, open-source/MIT & copyright notice, black-to-blue wave transition, and startup chime), plus a full **2-Step Factory Reset** featuring a 5-sweep tapered PS light-bar reboot animation.
   * **4-Step Initial Setup Wizard & 1:1 Avatar Cropper:** Clean first-run setup for username, non-distorting **1:1 Square / Circular Avatar Region Selector Pop-up**, theme preset, display mode/Hz, and basic system toggles—followed by a skippable Guided Home Tour.
   * **Background & Theme Studio + 16:9 Image Crop Pop-up:** Customize colors, toggle wave & PS-symbol effects separately for System and Requirements backgrounds, or upload custom wallpaper images with an interactive 16:9 pan/zoom region selector and live preview via mouse, keyboard, and gamepad.
2. **Dynamic `2×3` Game Library Grid, Sorting, Filtering & Launch Transitions:**
   * **Clean Home Shelf:** Only ready/configured games appear on the main carousel; the **Library (`Kütüphane`)** card remains at the end of the shelf and opens with a PS4-style shrink/pop glow & shockwave transition.
   * **`2×3` Library Hub:** Features staggered card entrance animations, custom sort order synchronization (**Release Year / Story Order / Last Played**), live filtering (**All / Installed / Missing**), **Bulk Folder Scan**, and a card-launch animation transitioning into each game's Setup Modal.
   * **Strict Per-Game Validation & In-RAM Game Music:** Prevents mismatched ISOs/folders per slot and extracts & normalizes each game's original menu music directly in RAM without creating copyrightable files on disk.
3. **Smart Game Crash Analyzer, Save/Shader ZIP Backup & System Utility Cards:**
   * **Crash Diagnosis Pop-ups:** Continuously captures child process output (`stdout`/`stderr`) without deadlocking and automatically displays actionable troubleshooting pop-ups on unexpected crashes (missing `.so`/`.dll` libraries, Vulkan/GPU failures, missing BIOS/Firmware, unreadable ISO/`PARAM.SFO`, OOM, or fatal signals).
   * **Pure-Rust Save & Shader Backup:** Export and import saves, shader caches, and launcher configurations into clean `.zip` archives (`Top Hub -> Profil & Sistem`).
   * **System Cards & Top Bar:** *Check for Updates*, *BIOS & Firmware Hub* (PCSX2 BIOS + PS3 PUP firmware installer / Virtual VSH), *Launcher Settings*, *Requirements Hub*, real-time Trophy Showcase, and Auto/PS/Xbox/Keyboard prompt switching.
4. **Full Split-View Game Hub (Per-Game Integration):**
   * **PCSX2 (`GOW 1 & 2`):** Internal resolution, renderer, aspect ratio, FXAA, widescreen patches, Memory Card slot manager, and HD texture packs.
   * **PPSSPP (`Chains of Olympus & Ghost of Sparta`):** Rendering resolution, Vulkan/OpenGL, key remapping (`controls.ini`), and HD texture packs.
   * **God of War III Remastered (`PS4`):** Resolution, target FPS, frame pacing, async readbacks, save & shader importer, live trophy toasts, and mod manager.
   * **God of War: Ascension (`PS3`):** `PARAM.SFO` inspection, persistent RPCS3 directory linking, `config_*.yml` & `patch_config.yml` tuning (60 FPS, MLAA), and official Sony Update XML / `.pkg` installer.

---

## 🕹 Controls

| Action | Keyboard Keys | Gamepad / PS / Xbox Controller |
| :--- | :---: | :--- |
| **Switch Card** | `←` / `→` or `A` / `D` | D-Pad / Analog Left / Right |
| **Launch / Confirm** | `Enter` or `Space` | `✕` / `A` |
| **Open Game / Settings Hub** | `↓` or `S` | D-Pad / Analog Down |
| **Open Top Profile Drawer** | `↑` or `W` | D-Pad / Analog Up |
| **Sort Games** | On-screen Button / `Tab` | `□` / `X` (Secondary) |
| **Back / Exit Prompt** | `Escape` | `◯` / `B` |

---

## 💻 Support for Linux, Windows, and Dual-Boot

The launcher runs locally on both **Linux** (`./gow-hub`) and **Windows** (`gow-hub.exe`) and offers seamless use from a shared folder for **dual-boot** systems:

* **Dual-Boot Smart Configuration:** Game and emulator paths for Linux (`games`) and Windows (`games_windows`) are stored separately within `gow_hub_config.json`. When you switch operating systems, your paths are not deleted; your profile, audio settings, total playtime, and trophies (`trophies_state.json`) remain shared across both systems.
* **Performance Mode (GameMode):** `gamemoderun` (Feral GameMode) is automatically applied on Linux, and the built-in `HIGH_PRIORITY_CLASS` (High Process Priority) is applied on Windows.
* **Discord Rich Presence:** Runs via a Unix socket on Linux and a named pipe (`\\.\pipe\discord-ipc-*`) on Windows.

### Running the Program
* **Linux:** `./gow-hub`
* **Windows:** `gow-hub.exe`

---

> **Disclaimer:** God of War is a registered trademark of Sony Interactive Entertainment LLC and Santa Monica Studio. This repository **does not contain any copyrighted game assets, ROMs, or binaries**. Users must supply their own legally obtained game files.

