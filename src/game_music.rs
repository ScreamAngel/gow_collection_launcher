//! Zero-disk, RAM-only in-game menu music extractor & decoder (PPSSPP / RPCS3 style).
//!
//! Reads menu/theme audio directly from the user's own local game dumps (ISO or extracted folder)
//! and decodes it purely into RAM (`Arc<Vec<u8>>` WAV) without ever writing any copyrighted
//! audio files (`.ogg`, `.wav`, `.mp3`, etc.) to disk.
//!
//! Supported sources:
//! - **PSP** (`.iso` or folder): `/PSP_GAME/SND0.AT3` (ATRAC3+ via ffmpeg pipe)
//! - **PS3** (folder or `.iso`): `/PS3_GAME/SND0.AT3` (ATRAC3+ via ffmpeg pipe)
//! - **PS4** (`CUSA01715` folder): `/sce_sys/snd0.at9` (ATRAC9 via ffmpeg pipe)
//! - **PS2** (`.iso`): `GODOFWAR.T0C` / `GODOFWAR.TOC` + `PART1.P4K` / `PART1.PAK`
//!   (`VAGp` / ` KPV` Sony PS2 ADPCM decoded natively in pure Rust — no ffmpeg needed!)

use crate::game::Platform;
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;

/// Maximum decoded audio duration kept in RAM per game (seconds) to keep memory footprint bounded.
const MAX_DURATION_SECS: u32 = 120;

/// Result message sent back from background extraction threads.
pub struct MusicDecodeResult {
    pub game_id: String,
    pub cache_key: String,
    pub wav_bytes: Option<Arc<Vec<u8>>>,
}

/// Manages asynchronous, RAM-only extraction and caching of per-game themes.
pub struct GameMusicLoader {
    /// Maps `cache_key` (`"{game_id}|{resolved_path}"`) -> decoded WAV bytes in RAM (`None` = unavailable).
    cache: HashMap<String, Option<Arc<Vec<u8>>>>,
    /// Tracks cache keys currently being extracted on background threads.
    pending: HashSet<String>,
    tx: Sender<MusicDecodeResult>,
    rx: Receiver<MusicDecodeResult>,
    #[allow(dead_code)]
    ffmpeg_bootstrapping: Arc<AtomicBool>,
    ffmpeg_ready_signal: Arc<AtomicBool>,
}

impl GameMusicLoader {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            cache: HashMap::new(),
            pending: HashSet::new(),
            tx,
            rx,
            ffmpeg_bootstrapping: Arc::new(AtomicBool::new(false)),
            ffmpeg_ready_signal: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Resolves the concrete source path (ISO or game directory) used for audio extraction.
    pub fn resolve_source_path(
        game_id: &str,
        platform: Platform,
        game_path_str: &str,
        gow3_game_dir: Option<&Path>,
        base_dir: &Path,
    ) -> Option<PathBuf> {
        // PS4 (God of War III Remastered): locate CUSA01715 directory containing sce_sys/snd0.at9
        if platform == Platform::PS4 || game_id == "gow3" {
            if let Some(dir) = gow3_game_dir {
                if !dir.as_os_str().is_empty() && find_ps4_snd0(dir).is_some() {
                    return Some(dir.to_path_buf());
                }
            }

            if !game_path_str.trim().is_empty() {
                let p = PathBuf::from(game_path_str.trim());
                if find_ps4_snd0(&p).is_some() {
                    return Some(p);
                }
                if p.is_file() {
                    if let Some(parent) = p.parent() {
                        if find_ps4_snd0(parent).is_some() {
                            return Some(parent.to_path_buf());
                        }
                        // game_path may point to gow3-launcher(.exe): inspect launcher_config.json next to it
                        if let Some(cfg_dir) = read_gow3_game_dir_from_launcher_dir(parent) {
                            if find_ps4_snd0(&cfg_dir).is_some() {
                                return Some(cfg_dir);
                            }
                        }
                        let sibling_cusa = parent.join("CUSA01715");
                        if find_ps4_snd0(&sibling_cusa).is_some() {
                            return Some(sibling_cusa);
                        }
                        let linux_sub = parent.join("gow3-linux");
                        if let Some(cfg_dir) = read_gow3_game_dir_from_launcher_dir(&linux_sub) {
                            if find_ps4_snd0(&cfg_dir).is_some() {
                                return Some(cfg_dir);
                            }
                        }
                    }
                }
            }

            // Fallback: check local & sibling CUSA01715 directories next to GOW Hub
            for cusa_cand in [
                base_dir.join("CUSA01715"),
                base_dir.join("games/CUSA01715"),
                base_dir.join("gow3-linux/CUSA01715"),
            ] {
                if find_ps4_snd0(&cusa_cand).is_some() {
                    return Some(cusa_cand);
                }
            }
            if let Some(parent) = base_dir.parent() {
                for sub in ["CUSA01715", "gow3-linux/CUSA01715"] {
                    let cusa = parent.join(sub);
                    if find_ps4_snd0(&cusa).is_some() {
                        return Some(cusa);
                    }
                }
            }
            if let Some(cfg_dir) = read_gow3_game_dir_from_launcher_dir(base_dir) {
                if find_ps4_snd0(&cfg_dir).is_some() {
                    return Some(cfg_dir);
                }
            }
            return None;
        }

        // PS2, PSP, PS3: use configured game_path if it exists on disk
        let trimmed = game_path_str.trim();
        if trimmed.is_empty() {
            return None;
        }
        let p = PathBuf::from(trimmed);
        if p.exists() {
            Some(p)
        } else {
            None
        }
    }

    /// Computes a stable cache key for a game and its resolved path.
    pub fn make_cache_key(game_id: &str, source_path: &Path) -> String {
        format!("{}|{}", game_id, source_path.to_string_lossy())
    }

    /// Looks up cached WAV bytes in RAM; if missing, spawns a background thread to extract & decode.
    ///
    /// Returns:
    /// - `Some(Some(bytes))` -> Ready immediately in RAM
    /// - `Some(None)` -> Already checked and no extractable audio found
    /// - `None` -> Extraction started (or already running) in background; poll via `poll_completed()`
    pub fn get_or_request(
        &mut self,
        game_id: &str,
        platform: Platform,
        source_path: &Path,
        base_dir: &Path,
    ) -> Option<Option<Arc<Vec<u8>>>> {
        let key = Self::make_cache_key(game_id, source_path);
        if let Some(cached) = self.cache.get(&key) {
            return Some(cached.clone());
        }
        if self.pending.contains(&key) {
            return None;
        }

        self.pending.insert(key.clone());
        #[cfg(windows)]
        if platform != Platform::PS2 && find_ffmpeg_binary(base_dir).is_none() {
            self.ensure_windows_ffmpeg_async(base_dir);
        }

        let tx = self.tx.clone();
        let gid = game_id.to_string();
        let src = source_path.to_path_buf();
        let base = base_dir.to_path_buf();
        let key_clone = key.clone();

        std::thread::spawn(move || {
            let wav = extract_and_decode_in_memory(&gid, platform, &src, &base).map(Arc::new);
            let _ = tx.send(MusicDecodeResult {
                game_id: gid,
                cache_key: key_clone,
                wav_bytes: wav,
            });
        });

        None
    }

    #[cfg(windows)]
    fn ensure_windows_ffmpeg_async(&self, base_dir: &Path) {
        if self.ffmpeg_bootstrapping.swap(true, Ordering::SeqCst) {
            return;
        }
        let base = base_dir.to_path_buf();
        let ready_sig = self.ffmpeg_ready_signal.clone();
        let boot_flag = self.ffmpeg_bootstrapping.clone();
        std::thread::spawn(move || {
            let ff_dir = base.join(".runtime/ffmpeg");
            let temp_zip = ff_dir.join("ffmpeg_dl.zip");
            let temp_ex = ff_dir.join("extract");
            let _ = fs::create_dir_all(&temp_ex);

            let url = "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win64-gpl.zip";
            crate::log_info!("[GameMusic] Windows için taşınabilir ffmpeg.exe indiriliyor (ATRAC3+/ATRAC9 desteği)...");

            let Some(zip_str) = temp_zip.to_str() else {
                boot_flag.store(false, Ordering::SeqCst);
                let _ = fs::remove_dir_all(&temp_ex);
                return;
            };
            let Some(ex_str) = temp_ex.to_str() else {
                boot_flag.store(false, Ordering::SeqCst);
                let _ = fs::remove_dir_all(&temp_ex);
                return;
            };

            let mut curl_cmd = Command::new("curl");
            crate::platform::hide_console_window(&mut curl_cmd);
            let ok = curl_cmd
                .args(["-fsSL", "--connect-timeout", "25", url, "-o", zip_str])
                .status()
                .map(|s| s.success())
                .unwrap_or(false);

            let mut installed = false;
            if ok && temp_zip.is_file() {
                let mut tar_cmd = Command::new("tar");
                crate::platform::hide_console_window(&mut tar_cmd);
                let _ = tar_cmd
                    .args(["-xf", zip_str, "-C", ex_str])
                    .status();

                if let Some(found_ff) = find_file_recursive(&temp_ex, "ffmpeg.exe") {
                    let final_bin = ff_dir.join("ffmpeg.exe");
                    if fs::copy(&found_ff, &final_bin).is_ok() {
                        crate::log_info!("[GameMusic] Windows ffmpeg.exe başarıyla kuruldu: {}", final_bin.display());
                        ready_sig.store(true, Ordering::SeqCst);
                        installed = true;
                    }
                }
            }
            if !installed {
                // Allow retry later if download/extract/copy failed
                boot_flag.store(false, Ordering::SeqCst);
            }

            let _ = fs::remove_file(&temp_zip);
            let _ = fs::remove_dir_all(&temp_ex);
        });
    }

    /// Removes any cached entries for `game_id` (e.g. when the user changes a game's ISO/folder path).
    pub fn invalidate_game(&mut self, game_id: &str) {
        let prefix = format!("{}|", game_id);
        self.cache.retain(|k, _| !k.starts_with(&prefix));
        self.pending.retain(|k| !k.starts_with(&prefix));
    }

    /// Purges failed (`None`) cache entries once portable `ffmpeg.exe` finishes installing and returns `true`.
    pub fn poll_ffmpeg_ready(&mut self) -> bool {
        if self.ffmpeg_ready_signal.swap(false, Ordering::SeqCst) {
            self.cache.retain(|_, v| v.is_some());
            return true;
        }
        false
    }

    /// Drains finished background decodes into the in-memory cache and returns them.
    pub fn poll_completed(&mut self) -> Vec<MusicDecodeResult> {
        let mut results = Vec::new();
        while let Ok(res) = self.rx.try_recv() {
            self.pending.remove(&res.cache_key);
            self.cache.insert(res.cache_key.clone(), res.wav_bytes.clone());
            results.push(res);
        }
        results
    }
}

/// Reads `game_dir` from a GOW3 `launcher_config.json` in `dir`, if present.
fn read_gow3_game_dir_from_launcher_dir(dir: &Path) -> Option<PathBuf> {
    let cfg_path = dir.join("launcher_config.json");
    let text = fs::read_to_string(cfg_path).ok()?;
    let val: serde_json::Value = serde_json::from_str(&text).ok()?;
    let gdir = val.get("game_dir")?.as_str()?.trim();
    if gdir.is_empty() {
        return None;
    }
    let p = PathBuf::from(gdir);
    if p.exists() { Some(p) } else { None }
}

/// Case-insensitive lookup for `sce_sys/snd0.at9` under a PS4 game directory.
fn find_ps4_snd0(dir: &Path) -> Option<PathBuf> {
    if !dir.is_dir() {
        return None;
    }
    let direct = dir.join("sce_sys").join("snd0.at9");
    if direct.is_file() {
        return Some(direct);
    }
    let sce_sys = find_child_ci(dir, "sce_sys")?;
    find_child_ci(&sce_sys, "snd0.at9").filter(|p| p.is_file())
}

/// Case-insensitive lookup for `PS3_GAME/SND0.AT3` from a PS3 game folder or `EBOOT.BIN`.
fn find_ps3_snd0_dir(path: &Path) -> Option<PathBuf> {
    let mut cur = if path.is_file() {
        path.parent()?.to_path_buf()
    } else {
        path.to_path_buf()
    };

    for _ in 0..4 {
        if let Some(snd) = find_child_ci(&cur, "SND0.AT3").filter(|p| p.is_file()) {
            return Some(snd);
        }
        if let Some(ps3_game) = find_child_ci(&cur, "PS3_GAME").filter(|p| p.is_dir()) {
            if let Some(snd) = find_child_ci(&ps3_game, "SND0.AT3").filter(|p| p.is_file()) {
                return Some(snd);
            }
        }
        cur = match cur.parent() {
            Some(p) => p.to_path_buf(),
            None => break,
        };
    }
    // Check 1 folder deeper if parent container folder was selected
    if path.is_dir() {
        if let Ok(entries) = fs::read_dir(path) {
            for entry in entries.flatten() {
                let sub = entry.path();
                if sub.is_dir() {
                    if let Some(ps3_game) = find_child_ci(&sub, "PS3_GAME").filter(|p| p.is_dir()) {
                        if let Some(snd) = find_child_ci(&ps3_game, "SND0.AT3").filter(|p| p.is_file()) {
                            return Some(snd);
                        }
                    }
                }
            }
        }
    }
    None
}

#[allow(dead_code)]
fn find_file_recursive(dir: &Path, filename: &str) -> Option<PathBuf> {
    let mut stack = vec![dir.to_path_buf()];
    while let Some(cur) = stack.pop() {
        if let Ok(entries) = fs::read_dir(cur) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_dir() {
                    stack.push(p);
                } else if p
                    .file_name()
                    .and_then(|n| n.to_str())
                    .map(|n| n.eq_ignore_ascii_case(filename))
                    .unwrap_or(false)
                {
                    return Some(p);
                }
            }
        }
    }
    None
}

/// Case-insensitive lookup for `PSP_GAME/SND0.AT3` in an unpacked PSP folder.
fn find_psp_snd0_dir(path: &Path) -> Option<PathBuf> {
    if !path.is_dir() {
        return None;
    }
    if let Some(snd) = find_child_ci(path, "SND0.AT3").filter(|p| p.is_file()) {
        return Some(snd);
    }
    let psp_game = find_child_ci(path, "PSP_GAME").filter(|p| p.is_dir())?;
    find_child_ci(&psp_game, "SND0.AT3").filter(|p| p.is_file())
}

fn find_child_ci(dir: &Path, target_name: &str) -> Option<PathBuf> {
    let entries = fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        if entry
            .file_name()
            .to_string_lossy()
            .eq_ignore_ascii_case(target_name)
        {
            return Some(entry.path());
        }
    }
    None
}

/// Main extraction & decoding pipeline. Returns complete in-memory WAV bytes (`Vec<u8>`).
pub fn extract_and_decode_in_memory(
    game_id: &str,
    platform: Platform,
    source_path: &Path,
    base_dir: &Path,
) -> Option<Vec<u8>> {
    match platform {
        Platform::PSP => {
            let is_disc_img = source_path.is_file()
                && source_path
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.eq_ignore_ascii_case("iso") || e.eq_ignore_ascii_case("cso"))
                    .unwrap_or(false);
            let raw = if is_disc_img {
                crate::scanner::read_disc_image_file(source_path, &["PSP_GAME", "SND0.AT3"])
                    .or_else(|| read_iso9660_file(source_path, &["PSP_GAME", "SND0.AT3"]))?
            } else {
                let p = find_psp_snd0_dir(source_path)
                    .or_else(|| source_path.parent().and_then(find_psp_snd0_dir))
                    .or_else(|| source_path.parent().and_then(|p| p.parent()).and_then(find_psp_snd0_dir))?;
                fs::read(p).ok()?
            };
            let wav = decode_via_ffmpeg_pipe(&raw, base_dir)?;
            crate::log_info!(
                "[GameMusic] {} (PSP) SND0.AT3 bellekte çözüldü ({} KB WAV).",
                game_id,
                wav.len() / 1024
            );
            Some(wav)
        }
        Platform::PS3 => {
            let raw = if source_path.is_file()
                && source_path
                    .extension()
                    .map(|e| e.eq_ignore_ascii_case("iso"))
                    .unwrap_or(false)
            {
                crate::scanner::read_disc_image_file(source_path, &["PS3_GAME", "SND0.AT3"])
                    .or_else(|| read_iso9660_file(source_path, &["PS3_GAME", "SND0.AT3"]))?
            } else {
                let p = find_ps3_snd0_dir(source_path)?;
                fs::read(p).ok()?
            };
            let wav = decode_via_ffmpeg_pipe(&raw, base_dir)?;
            crate::log_info!(
                "[GameMusic] {} (PS3) SND0.AT3 bellekte çözüldü ({} KB WAV).",
                game_id,
                wav.len() / 1024
            );
            Some(wav)
        }
        Platform::PS4 => {
            let p = find_ps4_snd0(source_path)?;
            let raw = fs::read(p).ok()?;
            let wav = decode_via_ffmpeg_pipe(&raw, base_dir)?;
            crate::log_info!(
                "[GameMusic] {} (PS4) snd0.at9 bellekte çözüldü ({} KB WAV).",
                game_id,
                wav.len() / 1024
            );
            Some(wav)
        }
        Platform::PS2 => {
            if !source_path.is_file() {
                return None;
            }
            let raw = extract_ps2_gow_theme_raw(game_id, source_path)?;
            // Decode Sony PS2 VAGp / KPV natively in pure Rust (zero external tools required!)
            if let Some(wav) = decode_ps2_adpcm_to_wav(&raw) {
                crate::log_info!(
                    "[GameMusic] {} (PS2) tema müziği saf Rust ile bellekte çözüldü ({} KB WAV).",
                    game_id,
                    wav.len() / 1024
                );
                return Some(wav);
            }
            // Fallback to ffmpeg pipe if header variant wasn't handled natively
            let wav = decode_via_ffmpeg_pipe(&raw, base_dir)?;
            crate::log_info!(
                "[GameMusic] {} (PS2) tema müziği ffmpeg ile bellekte çözüldü ({} KB WAV).",
                game_id,
                wav.len() / 1024
            );
            Some(wav)
        }
    }
}

// ============================================================================
// ISO9660 PURE-RUST READER
// ============================================================================

/// Locates a file inside an ISO9660 disc image and returns `(lba_sector, byte_size)`.
fn find_iso9660_entry(f: &mut File, path_parts: &[&str]) -> Option<(u64, u64)> {
    // Primary Volume Descriptor is at sector 16 (offset 32768)
    f.seek(SeekFrom::Start(16 * 2048)).ok()?;
    let mut pvd = [0u8; 2048];
    f.read_exact(&mut pvd).ok()?;

    // Verify PVD signature: type == 1 && "CD001"
    if pvd[0] != 1 || &pvd[1..6] != b"CD001" {
        return None;
    }

    // Root directory record sits at bytes 156..190
    let mut cur_lba = u32::from_le_bytes(pvd[158..162].try_into().ok()?) as u64;
    let mut cur_size = u32::from_le_bytes(pvd[166..170].try_into().ok()?) as u64;

    for part in path_parts {
        if cur_size == 0 || cur_size > 16 * 1024 * 1024 {
            return None;
        }
        f.seek(SeekFrom::Start(cur_lba * 2048)).ok()?;
        let mut dir_data = vec![0u8; cur_size as usize];
        f.read_exact(&mut dir_data).ok()?;

        let mut pos = 0usize;
        let mut matched: Option<(u64, u64)> = None;

        while pos < dir_data.len() {
            let rec_len = dir_data[pos] as usize;
            if rec_len == 0 {
                // Advance to next 2048-byte sector boundary
                let next_sec = ((pos / 2048) + 1) * 2048;
                if next_sec >= dir_data.len() {
                    break;
                }
                pos = next_sec;
                continue;
            }
            if pos + rec_len > dir_data.len() || rec_len < 34 {
                break;
            }

            let rec = &dir_data[pos..pos + rec_len];
            let ext_lba = u32::from_le_bytes(rec[2..6].try_into().ok()?) as u64;
            let ext_len = u32::from_le_bytes(rec[10..14].try_into().ok()?) as u64;
            let name_len = rec[32] as usize;

            if 33 + name_len <= rec.len() && name_len > 0 {
                let raw_name = &rec[33..33 + name_len];
                if raw_name != [0] && raw_name != [1] {
                    let name_str = String::from_utf8_lossy(raw_name);
                    let clean_name = name_str.split(';').next().unwrap_or(&name_str);
                    if clean_name.eq_ignore_ascii_case(part) {
                        matched = Some((ext_lba, ext_len));
                        break;
                    }
                }
            }
            pos += rec_len;
        }

        let (next_lba, next_size) = matched?;
        cur_lba = next_lba;
        cur_size = next_size;
    }

    Some((cur_lba, cur_size))
}

fn read_iso9660_file(iso_path: &Path, path_parts: &[&str]) -> Option<Vec<u8>> {
    let mut f = File::open(iso_path).ok()?;
    let (lba, size) = find_iso9660_entry(&mut f, path_parts)?;
    if size == 0 || size > 32 * 1024 * 1024 {
        return None;
    }
    f.seek(SeekFrom::Start(lba * 2048)).ok()?;
    let mut buf = vec![0u8; size as usize];
    f.read_exact(&mut buf).ok()?;
    Some(buf)
}

// ============================================================================
// PS2 GOD OF WAR I & II TOC / PAK EXTRACTOR
// ============================================================================

fn extract_ps2_gow_theme_raw(game_id: &str, iso_path: &Path) -> Option<Vec<u8>> {
    let mut f = File::open(iso_path).ok()?;

    // Try God of War I layout first (`GODOFWAR.T0C` + `PART1.P4K`)
    if game_id == "gow1" || find_iso9660_entry(&mut f, &["GODOFWAR.T0C"]).is_some() {
        if let (Some((toc_lba, toc_size)), Some((pak_lba, _))) = (
            find_iso9660_entry(&mut f, &["GODOFWAR.T0C"])
                .or_else(|| find_iso9660_entry(&mut f, &["GODOFWAR.TOC"])),
            find_iso9660_entry(&mut f, &["PART1.P4K"])
                .or_else(|| find_iso9660_entry(&mut f, &["PART1.PAK"])),
        ) {
            if let Some(bytes) = read_gow1_toc_track(&mut f, toc_lba, toc_size, pak_lba) {
                return Some(bytes);
            }
        }
    }

    // Try God of War II layout (`GODOFWAR.TOC` + `PART1.PAK`)
    if let (Some((toc_lba, toc_size)), Some((pak_lba, _))) = (
        find_iso9660_entry(&mut f, &["GODOFWAR.TOC"]),
        find_iso9660_entry(&mut f, &["PART1.PAK"]),
    ) {
        if let Some(bytes) = read_gow2_toc_track(&mut f, toc_lba, toc_size, pak_lba) {
            return Some(bytes);
        }
    }

    None
}

/// God of War I (`GODOFWAR.T0C`): 24-byte entries (`name[12]`, `part: u32`, `size: u32`, `sector: u32`).
fn read_gow1_toc_track(f: &mut File, toc_lba: u64, toc_size: u64, pak_lba: u64) -> Option<Vec<u8>> {
    if toc_size < 24 || toc_size > 2 * 1024 * 1024 {
        return None;
    }
    f.seek(SeekFrom::Start(toc_lba * 2048)).ok()?;
    let mut toc = vec![0u8; toc_size as usize];
    f.read_exact(&mut toc).ok()?;

    // Priority: main menu theme first, then end credits orchestral theme
    let candidates = ["TIT1E1_2.VPK", "CREDITS1.VPK"];
    for target in candidates {
        let mut off = 0usize;
        while off + 24 <= toc.len() {
            let entry = &toc[off..off + 24];
            let name_end = entry[..12].iter().position(|&b| b == 0).unwrap_or(12);
            let name = std::str::from_utf8(&entry[..name_end]).unwrap_or("");
            if name.eq_ignore_ascii_case(target) {
                let part = u32::from_le_bytes(entry[12..16].try_into().ok()?);
                let size = u32::from_le_bytes(entry[16..20].try_into().ok()?) as usize;
                let sector = u32::from_le_bytes(entry[20..24].try_into().ok()?) as u64;
                if part == 0 && size > 64 && size <= 16 * 1024 * 1024 {
                    f.seek(SeekFrom::Start((pak_lba + sector) * 2048)).ok()?;
                    let mut buf = vec![0u8; size];
                    if f.read_exact(&mut buf).is_ok() {
                        if buf.starts_with(b"VAGp") || buf.starts_with(b" KPV") {
                            return Some(buf);
                        }
                    }
                }
            }
            off += 24;
        }
    }
    None
}

/// God of War II (`GODOFWAR.TOC`): `u32 count`, then `count * 36` entries (`name[24]`, `size: u32`,
/// `copies: u32`, `sector_index: u32`), followed by a `u32` sector offset table.
fn read_gow2_toc_track(f: &mut File, toc_lba: u64, toc_size: u64, pak_lba: u64) -> Option<Vec<u8>> {
    if toc_size < 40 || toc_size > 2 * 1024 * 1024 {
        return None;
    }
    f.seek(SeekFrom::Start(toc_lba * 2048)).ok()?;
    let mut toc = vec![0u8; toc_size as usize];
    f.read_exact(&mut toc).ok()?;

    let num_entries = u32::from_le_bytes(toc[0..4].try_into().ok()?) as usize;
    let sec_table_off = 4usize.checked_add(num_entries.checked_mul(36)?)?;
    if sec_table_off >= toc.len() {
        return None;
    }

    // Priority: Official Main Menu theme (`HD1001Q.VPK` referenced by `R_SHELLA.WAD / ESC_goshellmusic`),
    // fallback to Rhodes main theme (`RH1001C.VPK`).
    let candidates = ["HD1001Q.VPK", "RH1001C.VPK"];
    for target in candidates {
        for i in 0..num_entries {
            let off = 4 + i * 36;
            let entry = &toc[off..off + 36];
            let name_end = entry[..24].iter().position(|&b| b == 0).unwrap_or(24);
            let name = std::str::from_utf8(&entry[..name_end]).unwrap_or("");
            if name.eq_ignore_ascii_case(target) {
                let size = u32::from_le_bytes(entry[24..28].try_into().ok()?) as usize;
                let idx = u32::from_le_bytes(entry[32..36].try_into().ok()?) as usize;
                let sec_pos = sec_table_off + idx * 4;
                if sec_pos + 4 <= toc.len() && size > 64 && size <= 16 * 1024 * 1024 {
                    let raw_val = u32::from_le_bytes(toc[sec_pos..sec_pos + 4].try_into().ok()?);
                    // Only read Layer-0 (PART1.PAK) sectors (below DVD9 layer-1 bit)
                    if (raw_val & 0xFF80_0000) == 0 {
                        let sector = raw_val as u64;
                        f.seek(SeekFrom::Start((pak_lba + sector) * 2048)).ok()?;
                        let mut buf = vec![0u8; size];
                        if f.read_exact(&mut buf).is_ok() {
                            if buf.starts_with(b" KPV") || buf.starts_with(b"VAGp") {
                                return Some(buf);
                            }
                        }
                    }
                }
            }
        }
    }
    None
}

// ============================================================================
// PURE-RUST SONY PS2 ADPCM DECODER (`VAGp` & ` KPV`)
// ============================================================================

const PSX_F0: [i32; 5] = [0, 60, 115, 98, 122];
const PSX_F1: [i32; 5] = [0, 0, -52, -55, -60];

fn decode_psx_adpcm_block(block: &[u8; 16], s1: &mut i32, s2: &mut i32, out: &mut Vec<i16>) {
    let raw_shift = block[0] & 0x0F;
    let shift = if raw_shift > 12 { 9 } else { raw_shift as i32 };
    let predict = ((block[0] >> 4) & 0x0F) as usize;
    let f0 = PSX_F0.get(predict).copied().unwrap_or(0);
    let f1 = PSX_F1.get(predict).copied().unwrap_or(0);

    for &byte in &block[2..16] {
        let lo = ((byte & 0x0F) as i32) << 12;
        let hi = ((byte >> 4) as i32) << 12;
        for raw_nib in [lo, hi] {
            let signed = ((raw_nib as i16) as i32) >> shift;
            let predicted = (*s1 * f0 + *s2 * f1 + 32) >> 6;
            let sample = (signed + predicted).clamp(i16::MIN as i32, i16::MAX as i32);
            *s2 = *s1;
            *s1 = sample;
            out.push(sample as i16);
        }
    }
}

/// Decodes Sony PS2 `VAGp` (mono) or ` KPV` (interleaved stereo VPK) directly to WAV bytes in RAM.
pub fn decode_ps2_adpcm_to_wav(raw: &[u8]) -> Option<Vec<u8>> {
    if raw.len() < 48 {
        return None;
    }

    if raw.starts_with(b"VAGp") {
        let data_size = u32::from_be_bytes(raw[12..16].try_into().ok()?) as usize;
        let sample_rate = u32::from_be_bytes(raw[16..20].try_into().ok()?);
        if sample_rate < 8000 || sample_rate > 96000 {
            return None;
        }
        let max_samples = (sample_rate * MAX_DURATION_SECS) as usize;
        let end = (48 + data_size).min(raw.len());
        let mut s1 = 0i32;
        let mut s2 = 0i32;
        let mut mono = Vec::with_capacity(((end - 48) / 16) * 28);

        let mut pos = 48usize;
        while pos + 16 <= end && mono.len() < max_samples {
            let block: &[u8; 16] = raw[pos..pos + 16].try_into().ok()?;
            let flags = block[1];
            decode_psx_adpcm_block(block, &mut s1, &mut s2, &mut mono);
            pos += 16;
            if flags == 7 {
                break;
            }
        }
        if mono.is_empty() {
            return None;
        }
        // Duplicate mono -> stereo PCM so playback volume/balance matches stereo themes
        let mut pcm = Vec::with_capacity(mono.len() * 4);
        for s in mono {
            let b = s.to_le_bytes();
            pcm.extend_from_slice(&b);
            pcm.extend_from_slice(&b);
        }
        return Some(wrap_pcm_as_wav(&pcm, sample_rate, 2));
    }

    if raw.starts_with(b" KPV") {
        let data_offset = u32::from_le_bytes(raw[8..12].try_into().ok()?) as usize;
        // Header offset 0x0C is total `block_align` across ALL channels (e.g. 0x2000 for 2ch -> 0x1000 per channel!)
        let block_align = u32::from_le_bytes(raw[12..16].try_into().ok()?) as usize;
        let sample_rate = u32::from_le_bytes(raw[16..20].try_into().ok()?);
        let channels = u32::from_le_bytes(raw[20..24].try_into().ok()?) as usize;
        if sample_rate < 8000
            || sample_rate > 96000
            || channels == 0
            || channels > 2
            || block_align < 16 * channels
            || block_align % (16 * channels) != 0
            || data_offset >= raw.len()
        {
            return None;
        }

        let per_ch_interleave = block_align / channels;
        let max_frames = (sample_rate * MAX_DURATION_SECS) as usize;
        let mut s1 = [0i32; 2];
        let mut s2 = [0i32; 2];
        let mut ch_buf = [Vec::new(), Vec::new()];
        let mut pcm = Vec::new();
        let mut total_frames = 0usize;

        let mut pos = data_offset;
        while pos + block_align <= raw.len() && total_frames < max_frames {
            for ch in 0..channels {
                ch_buf[ch].clear();
                let ch_start = pos + ch * per_ch_interleave;
                let mut bpos = 0usize;
                while bpos + 16 <= per_ch_interleave {
                    let block: &[u8; 16] =
                        raw[ch_start + bpos..ch_start + bpos + 16].try_into().ok()?;
                    decode_psx_adpcm_block(block, &mut s1[ch], &mut s2[ch], &mut ch_buf[ch]);
                    bpos += 16;
                }
            }

            let frames_in_chunk = ch_buf[0].len();
            for i in 0..frames_in_chunk {
                if total_frames >= max_frames {
                    break;
                }
                let l = ch_buf[0][i];
                let r = if channels == 2 { ch_buf[1][i] } else { l };
                pcm.extend_from_slice(&l.to_le_bytes());
                pcm.extend_from_slice(&r.to_le_bytes());
                total_frames += 1;
            }
            pos += block_align;
        }

        if pcm.is_empty() {
            return None;
        }
        return Some(wrap_pcm_as_wav(&pcm, sample_rate, 2));
    }

    None
}

// ============================================================================
// CROSS-PLATFORM IN-MEMORY FFMPEG PIPE DECODER (ATRAC3+ & ATRAC9)
// ============================================================================

/// Locates `ffmpeg` (Linux) or `ffmpeg.exe` (Windows) across standard paths and PATH.
pub fn find_ffmpeg_binary(base_dir: &Path) -> Option<PathBuf> {
    let bin_name = if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" };

    // 1. Bundled / local runtime candidates
    let mut candidates = vec![
        base_dir.join(bin_name),
        base_dir.join("bin").join(bin_name),
        base_dir.join(".runtime").join("ffmpeg").join(bin_name),
        base_dir.join(".runtime").join(bin_name),
    ];

    if let Some(parent) = base_dir.parent() {
        candidates.push(parent.join("bin").join(bin_name));
    }

    #[cfg(windows)]
    {
        candidates.push(PathBuf::from(r"C:\ffmpeg\bin\ffmpeg.exe"));
        candidates.push(PathBuf::from(r"C:\Program Files\ffmpeg\bin\ffmpeg.exe"));
        candidates.push(PathBuf::from(r"C:\ProgramData\chocolatey\bin\ffmpeg.exe"));
        if let Some(local) = crate::platform::local_data_root_dir() {
            candidates.push(local.join(r"Microsoft\WinGet\Links\ffmpeg.exe"));
        }
        if let Some(home) = crate::platform::user_home_dir() {
            candidates.push(home.join(r"scoop\shims\ffmpeg.exe"));
        }
    }

    #[cfg(not(windows))]
    {
        candidates.push(PathBuf::from("/usr/bin/ffmpeg"));
        candidates.push(PathBuf::from("/usr/local/bin/ffmpeg"));
    }

    for c in candidates {
        if c.is_file() {
            return Some(c);
        }
    }

    // 2. Fallback: search system PATH
    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let full = dir.join(bin_name);
            if full.is_file() {
                return Some(full);
            }
        }
    }

    None
}

/// Decodes arbitrary Sony audio bytes (AT3 / AT9 / VPK) completely in RAM via `ffmpeg` stdin->stdout pipe.
/// Zero temporary files are ever created on disk.
fn decode_via_ffmpeg_pipe(raw_input: &[u8], base_dir: &Path) -> Option<Vec<u8>> {
    let ffmpeg_bin = find_ffmpeg_binary(base_dir)?;

    let mut cmd = Command::new(&ffmpeg_bin);
    crate::platform::hide_console_window(&mut cmd);
    cmd.args([
        "-v",
        "error",
        "-i",
        "pipe:0",
        "-t",
        &MAX_DURATION_SECS.to_string(),
        "-ar",
        "44100",
        "-ac",
        "2",
        "-f",
        "s16le",
        "pipe:1",
    ])
    .stdin(Stdio::piped())
    .stdout(Stdio::piped())
    .stderr(Stdio::null());

    let mut child = cmd.spawn().ok()?;
    let mut stdin = child.stdin.take()?;

    // Feed input bytes on a separate thread to prevent pipe buffer deadlocks on large files
    let input_owned = raw_input.to_vec();
    let writer_handle = std::thread::spawn(move || {
        let _ = stdin.write_all(&input_owned);
        drop(stdin);
    });

    let mut pcm_bytes = Vec::new();
    if let Some(mut stdout) = child.stdout.take() {
        let _ = stdout.read_to_end(&mut pcm_bytes);
    }

    let _ = writer_handle.join();
    let status = child.wait().ok()?;

    if !status.success() || pcm_bytes.len() < 4096 {
        return None;
    }

    Some(wrap_pcm_as_wav(&pcm_bytes, 44100, 2))
}

/// Normalizes 16-bit LE PCM audio in RAM toward `-13.5 dBFS` RMS with peak limiting (`-0.5 dBFS`)
/// so quiet PS3/PS4 XMB tracks (like GOW3 `snd0.at9` at -25 dB) match PS2/PSP tracks seamlessly
/// without ever clipping.
fn normalize_pcm_s16le(pcm: &[u8]) -> Vec<u8> {
    let sample_count = pcm.len() / 2;
    if sample_count == 0 {
        return pcm.to_vec();
    }

    let mut peak: i32 = 0;
    let mut sum_sq: f64 = 0.0;
    for chunk in pcm.chunks_exact(2) {
        let s = i16::from_le_bytes([chunk[0], chunk[1]]) as i32;
        let abs_s = s.abs();
        if abs_s > peak {
            peak = abs_s;
        }
        sum_sq += (s as f64) * (s as f64);
    }

    if peak < 8 {
        return pcm.to_vec();
    }

    let rms = (sum_sq / sample_count as f64).sqrt();
    if rms < 1.0 {
        return pcm.to_vec();
    }

    // Target -13.5 dBFS RMS (~0.211 full scale), capped so peaks stay <= -0.5 dBFS (0.94 full scale)
    let target_rms = 0.211 * 32768.0;
    let desired_gain = (target_rms / rms).clamp(0.45, 4.5);
    let max_safe_gain = (0.94 * 32767.0) / (peak as f64);
    let gain = desired_gain.min(max_safe_gain);

    if (gain - 1.0).abs() < 0.04 {
        return pcm.to_vec();
    }

    let mut out = Vec::with_capacity(pcm.len());
    for chunk in pcm.chunks_exact(2) {
        let s = i16::from_le_bytes([chunk[0], chunk[1]]) as f64;
        let scaled = (s * gain).round().clamp(i16::MIN as f64, i16::MAX as f64) as i16;
        out.extend_from_slice(&scaled.to_le_bytes());
    }
    out
}

/// Wraps raw signed 16-bit little-endian PCM bytes with a standard 44-byte RIFF/WAVE header in RAM
/// after applying clip-free loudness normalization.
pub fn wrap_pcm_as_wav(pcm: &[u8], sample_rate: u32, channels: u16) -> Vec<u8> {
    let mut normalized = normalize_pcm_s16le(pcm);
    // Apply smooth 35ms edge fades on the loop seam so 120s truncated loops never click/pop
    let ch = (channels as usize).max(1);
    let fade_frames = ((sample_rate as usize * 35) / 1000).min(normalized.len() / (2 * ch) / 4);
    if fade_frames > 1 {
        let total_frames = normalized.len() / (2 * ch);
        for frame in 0..fade_frames {
            let gain = (frame as f32) / (fade_frames as f32);
            for c in 0..ch {
                let idx = (frame * ch + c) * 2;
                let s = i16::from_le_bytes([normalized[idx], normalized[idx + 1]]) as f32;
                let out = (s * gain).round().clamp(i16::MIN as f32, i16::MAX as f32) as i16;
                let b = out.to_le_bytes();
                normalized[idx] = b[0];
                normalized[idx + 1] = b[1];

                let tail_frame = total_frames - 1 - frame;
                let tidx = (tail_frame * ch + c) * 2;
                let ts = i16::from_le_bytes([normalized[tidx], normalized[tidx + 1]]) as f32;
                let tout = (ts * gain).round().clamp(i16::MIN as f32, i16::MAX as f32) as i16;
                let tb = tout.to_le_bytes();
                normalized[tidx] = tb[0];
                normalized[tidx + 1] = tb[1];
            }
        }
    }
    let bits_per_sample: u16 = 16;
    let byte_rate: u32 = sample_rate * (channels as u32) * (bits_per_sample as u32 / 8);
    let block_align: u16 = channels * (bits_per_sample / 8);
    let data_len = normalized.len() as u32;
    let riff_len = 36u32.saturating_add(data_len);

    let mut wav = Vec::with_capacity(44 + normalized.len());
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&riff_len.to_le_bytes());
    wav.extend_from_slice(b"WAVE");
    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes()); // PCM format
    wav.extend_from_slice(&channels.to_le_bytes());
    wav.extend_from_slice(&sample_rate.to_le_bytes());
    wav.extend_from_slice(&byte_rate.to_le_bytes());
    wav.extend_from_slice(&block_align.to_le_bytes());
    wav.extend_from_slice(&bits_per_sample.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_len.to_le_bytes());
    wav.extend_from_slice(&normalized);
    wav
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn test_wrap_pcm_as_wav_decodes_with_rodio() {
        // 0.1s of silence at 44100 Hz stereo 16-bit
        let pcm = vec![0u8; 4410 * 4];
        let wav = wrap_pcm_as_wav(&pcm, 44100, 2);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        let decoder = rodio::Decoder::new_looped(Cursor::new(wav));
        assert!(decoder.is_ok(), "Wrapped WAV must decode cleanly with rodio::Decoder::new_looped");
    }

    #[test]
    fn test_loudness_normalizer_boosts_quiet_track_without_clipping() {
        // Simulate quiet PS4 track (-25 dB RMS, amplitude ~2000)
        let mut quiet_pcm = Vec::with_capacity(2000 * 2);
        for i in 0..2000 {
            let s: i16 = if i % 2 == 0 { 2000 } else { -2000 };
            quiet_pcm.extend_from_slice(&s.to_le_bytes());
        }
        let boosted = normalize_pcm_s16le(&quiet_pcm);
        let max_sample = boosted
            .chunks_exact(2)
            .map(|c| i16::from_le_bytes([c[0], c[1]]).abs())
            .max()
            .unwrap_or(0);
        // Should be boosted significantly (~6900) and stay well below clipping
        assert!(max_sample > 6000, "Quiet track should be boosted, got {}", max_sample);
        assert!(max_sample <= 31000, "Boosted track must never clip, got {}", max_sample);
    }

    #[test]
    fn test_pure_rust_vagp_decoder_on_synthetic_data() {
        let mut raw = vec![0u8; 48 + 32];
        raw[0..4].copy_from_slice(b"VAGp");
        raw[12..16].copy_from_slice(&32u32.to_be_bytes());
        raw[16..20].copy_from_slice(&44100u32.to_be_bytes());
        // 2 ADPCM blocks (28 samples each = 56 samples)
        raw[48] = 0x00;
        raw[49] = 0x00;
        raw[64] = 0x00;
        raw[65] = 0x07; // End flag

        let wav = decode_ps2_adpcm_to_wav(&raw).expect("VAGp should decode");
        assert_eq!(&wav[0..4], b"RIFF");
        // 56 stereo frames * 4 bytes + 44 header
        assert_eq!(wav.len(), 44 + 56 * 4);
        assert!(rodio::Decoder::new_looped(Cursor::new(wav)).is_ok());
    }

    #[test]
    fn test_live_local_games_if_present() {
        let base = PathBuf::from(".");

        // PSP Chains of Olympus
        let coo = Path::new("/home/screamangel/Games/PSP/God of War - Chains of Olympus (USA).iso");
        if coo.is_file() {
            let wav = extract_and_decode_in_memory("gow_coo", Platform::PSP, coo, &base)
                .expect("PSP CoO SND0.AT3 should decode in memory");
            assert!(wav.len() > 100_000);
            assert!(rodio::Decoder::new_looped(Cursor::new(wav)).is_ok());
        }

        // PSP Ghost of Sparta
        let gos = Path::new("/home/screamangel/Games/PSP/God of War - Ghost of Sparta (USA) (En,Fr,Es).iso");
        if gos.is_file() {
            let wav = extract_and_decode_in_memory("gow_gos", Platform::PSP, gos, &base)
                .expect("PSP GoS SND0.AT3 should decode in memory");
            assert!(wav.len() > 100_000);
            assert!(rodio::Decoder::new_looped(Cursor::new(wav)).is_ok());
        }

        // PS2 God of War I (pure Rust VAGp)
        let gow1 = Path::new("/home/screamangel/Games/PS2/God of War (USA).iso");
        if gow1.is_file() {
            let wav = extract_and_decode_in_memory("gow1", Platform::PS2, gow1, &base)
                .expect("PS2 GOW1 theme should decode natively in pure Rust");
            assert!(wav.len() > 1_000_000);
            assert!(rodio::Decoder::new_looped(Cursor::new(wav)).is_ok());
        }

        // PS2 God of War II (pure Rust KPV)
        let gow2 = Path::new("/home/screamangel/Games/PS2/God of War II (USA).iso");
        if gow2.is_file() {
            let wav = extract_and_decode_in_memory("gow2", Platform::PS2, gow2, &base)
                .expect("PS2 GOW2 theme should decode natively in pure Rust");
            assert!(wav.len() > 1_000_000);
            assert!(rodio::Decoder::new_looped(Cursor::new(wav)).is_ok());
        }

        // PS3 Ascension
        let gowa = Path::new("/home/screamangel/İndirilenler/God of War Ascension/GowA-linux/God of War - Ascension (Europe Australia) (EnFrDeEsItNlPtPlRuElTr)");
        if gowa.is_dir() {
            let wav = extract_and_decode_in_memory("gow_a", Platform::PS3, gowa, &base)
                .expect("PS3 Ascension SND0.AT3 should decode in memory");
            assert!(wav.len() > 1_000_000);
            assert!(rodio::Decoder::new_looped(Cursor::new(wav)).is_ok());
        }

        // PS4 God of War III Remastered
        let gow3 = Path::new("/home/screamangel/İndirilenler/GOW3 Emu Linux/CUSA01715");
        if gow3.is_dir() {
            let wav = extract_and_decode_in_memory("gow3", Platform::PS4, gow3, &base)
                .expect("PS4 GOW3 snd0.at9 should decode in memory");
            assert!(wav.len() > 1_000_000);
            assert!(rodio::Decoder::new_looped(Cursor::new(wav)).is_ok());
        }
    }
}
