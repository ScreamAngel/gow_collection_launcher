# God of War Collection — PlayStation® 4 Hub Launcher

**God of War Collection** is a universal launcher designed with inspiration from the PlayStation 4 Dashboard (Orbis OS Dynamic Menu) interface, offering a modern, fast, and console-like experience that brings together all the games in the legendary God of War series under one roof.

---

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




## ✨ PS4 Dashboard Experience and Features

1. **Live Dynamic Background:**
   * A 1080p high-resolution cinematic background from the selected game is displayed on the screen.
   * PlayStation-exclusive soft top and bottom vignettes and a blue ambient wave.
2. **PS4 Dynamic Game Carousel (Carousel Shelf):**
   * Game covers smoothly scroll across a horizontal display.
   * The selected game **zooms in** and shines with a white and neon blue PlayStation highlight frame.
   * Each cover features a platform badge (`PS4`, `PS3`, `PS2`, `PSP`).
3. **Top Function Bar:**
   * PlayStation logo & God of War Spartan crest.
   * Kratos circular profile avatar, username (`ScreamAngel`), online status indicator.
   * Trophy summary, live digital clock, and volume on/off controls.
4. **Iconic PS4 Action Buttons:**
   * **[ ✕ START ]**: Launches the selected game in full-screen mode in the emulator with a single press or by pressing Enter.
   * **[ ⬡ GOW3 ADVANCED LAUNCHER ]**: When God of War 3 is selected, opens the user’s current 6-tabbed GOW3 Launcher (Mod Manager, Shader Compiler, Tuner, Discord RPC) with a single click!
   * **[ △ SETTINGS / CONFIGURATION ]**: Select the game’s ISO/ROM path, choose an emulator, and adjust parameters.
   * **[ ℹ STORY ]**: A summary panel detailing Kratos’s epic journey, his quest for revenge, and his enemies in that game.
   * **[ 🏆 TROPHIES ]**: PlayStation Platinum, Gold, and Silver trophies specific to that game, along with achievement descriptions.


---

## 🕹 Controls

| Action | Keyboard Keys | Gamepad / PS Controller |
| :--- | :---: | :---: |
| **Switch Game** | `←` / `→` or `A` / `D` | D-Pad Left / Right |
| **Start Game** | `Enter` or `Space` | `✕` (Cross / A) |
| **Open Settings** | `S` or `Tab` | `△` (Triangle / Y) |
| **Back / Exit** | `Escape` | `◯` (Circle / B) |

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

