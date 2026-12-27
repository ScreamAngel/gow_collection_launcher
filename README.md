# God of War Collection — PlayStation® 4 Hub Launcher (`v0.5`)

**God of War Collection** is a universal launcher designed with inspiration from the PlayStation 4 Dashboard (Orbis OS Dynamic Menu) interface, offering a modern, fast, and console-like experience that brings together all the games in the legendary God of War series under one roof.

---

   [![Version](https://img.shields.io/badge/Version-v0.5.0-00a8ff.svg)](https://github.com/ScreamAngel/gow_collection_launcher/releases)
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




## ✨ PS4 Dashboard Experience and Features (`v0.5`)

1. **PS4-Style Startup Sequence & Live Dynamic Background:**
   * Optional PlayStation cold-boot intro sequence (`SCREAMANGEL` brand reveal, open-source/MIT & copyright notice, smooth black-to-blue wave transition, and crystalline startup chime). Can be toggled off anytime in **Launcher Settings**.
   * Smooth, GPU UV-interpolated dynamic backgrounds with per-game 1080p wallpapers, procedural PS4 silk ribbons, and floating PlayStation symbols.
   * **Background & Theme Studio + 16:9 Image Crop Pop-up:** Customize colors, toggle wave & PS-symbol effects separately for System and Requirements backgrounds, or upload custom wallpaper images with an interactive 16:9 pan/zoom region selector and live preview — controllable via mouse, keyboard, and gamepad.
2. **PS4 Dynamic Carousel & System Utility Cards:**
   * **System Cards:** *Check for Updates*, *BIOS & Firmware Hub* (PCSX2 BIOS + PS3 PUP firmware installer / Virtual VSH), *Launcher Settings* (display mode, monitor-locked Hz selector, audio, sort order, controller prompts, startup intro, and theme customization), and *Requirements Hub* (smart emulator/engine detection, custom binary selector, and shader packages).
   * **Sorting & Game Launch Choreography:** Sort games by **Release Year**, **Story Order**, or **Last Played**. Launching a game triggers a PS4-style shrink/pop glow animation, clean wallpaper hold, and a slide-in Force Close button.
   * **Strict Per-Game Validation & In-RAM Game Music:** Prevents mismatched ISOs/folders per slot and extracts & normalizes each game's original menu music directly in RAM without creating copyrightable files on disk.
3. **Top Function Bar & Profile Drawer:**
   * PlayStation logo, custom/Kratos circular avatar, real-time Trophy Showcase, live clock, and active input indicator (Auto / PlayStation / Xbox / Keyboard).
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

