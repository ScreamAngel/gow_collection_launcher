use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::thread;
use std::time::SystemTime;

#[derive(Debug, Clone)]
pub struct ImportSourceInfo {
    pub path: PathBuf,
    pub save_file_count: usize,
    pub save_slot_count: usize,
    pub shader_count: usize,
    pub is_valid: bool,
}

pub struct Gow3Importer;

impl Gow3Importer {
    /// Detects candidate directories containing previous/standalone GOW3 launcher saves or shaders
    pub fn find_candidate_sources(base_dir: &Path) -> Vec<PathBuf> {
        let mut candidates = Vec::new();

        // 1. Check parent directory siblings (e.g. gow3-linux, gow3-launcher-v1.8.2)
        let parent = base_dir.join("..");
        candidates.push(parent.join("gow3-linux"));
        candidates.push(parent.join("gow3-linux (kopya 1)"));
        candidates.push(parent.join("gow3-launcher-v1.8.2"));
        candidates.push(parent.join("gow3 yedek"));

        // 2. Absolute default paths on current Linux system
        candidates.push(PathBuf::from("/home/screamangel/İndirilenler/GOW3 Emu Linux/gow3-linux"));
        candidates.push(PathBuf::from("/home/screamangel/İndirilenler/GOW3 Emu Linux/gow3-linux (kopya 1)"));
        candidates.push(PathBuf::from("/home/screamangel/İndirilenler/GOW3 Emu Linux/gow3-launcher-v1.8.2"));

        // 3. shadPS4 global user dir (Linux & Windows)
        if let Some(data_dir) = crate::platform::local_data_root_dir() {
            candidates.push(data_dir.join("shadPS4"));
            candidates.push(data_dir.join("gow3"));
        }
        if let Some(cfg_dir) = crate::platform::config_root_dir() {
            candidates.push(cfg_dir.join("shadPS4"));
        }

        let self_canon = base_dir.canonicalize().unwrap_or_else(|_| base_dir.to_path_buf());
        let mut unique = Vec::new();
        for c in candidates {
            if c.is_dir() {
                if let Ok(canonical) = c.canonicalize() {
                    if !unique.contains(&canonical) && canonical != self_canon {
                        unique.push(canonical);
                    }
                } else if !unique.contains(&c) && c != self_canon {
                    unique.push(c);
                }
            }
        }
        unique
    }

    /// Inspects a source directory and returns file/slot counts
    pub fn inspect_source(source: &Path) -> ImportSourceInfo {
        let mut info = ImportSourceInfo {
            path: source.to_path_buf(),
            save_file_count: 0,
            save_slot_count: 0,
            shader_count: 0,
            is_valid: false,
        };

        // 1. Savedata inspection
        let savedata_candidates = [
            source.join("user/savedata"),
            source.join("savedata"),
            source.join("home/1000/savedata"),
        ];

        for s_dir in &savedata_candidates {
            if s_dir.is_dir() {
                let mut files = 0;
                let mut slots = 0;
                Self::count_saves_recursive(s_dir, &mut files, &mut slots);
                if files > 0 {
                    info.save_file_count = files;
                    info.save_slot_count = slots;
                    break;
                }
            }
        }

        // 2. Shader inspection
        let cache_candidates = [
            source.join("user/cache/CUSA01715"),
            source.join("cache/CUSA01715"),
            source.join("user/cache"),
            source.join("cache"),
        ];

        for c_dir in &cache_candidates {
            if c_dir.is_dir() {
                let count = Self::count_shaders(c_dir);
                if count > 0 {
                    info.shader_count = count;
                    break;
                }
            }
        }

        info.is_valid = info.save_file_count > 0 || info.shader_count > 0;
        info
    }

    /// Returns the best automatically detected source
    pub fn get_best_source(base_dir: &Path) -> Option<ImportSourceInfo> {
        let candidates = Self::find_candidate_sources(base_dir);
        let mut best: Option<ImportSourceInfo> = None;

        for c in candidates {
            let info = Self::inspect_source(&c);
            if info.is_valid {
                if let Some(ref current_best) = best {
                    let current_score = current_best.save_file_count * 100 + current_best.shader_count;
                    let new_score = info.save_file_count * 100 + info.shader_count;
                    if new_score > current_score {
                        best = Some(info);
                    }
                } else {
                    best = Some(info);
                }
            }
        }

        best
    }

    fn count_saves_recursive(dir: &Path, file_count: &mut usize, slot_count: &mut usize) {
        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_file() {
                    *file_count += 1;
                } else if path.is_dir() {
                    let name = entry.file_name().to_string_lossy().to_string();
                    if name.starts_with("SD-") || name == "AUTOSAVE" || name == "USERDATA" {
                        *slot_count += 1;
                    }
                    Self::count_saves_recursive(&path, file_count, slot_count);
                }
            }
        }
    }

    fn count_shaders(dir: &Path) -> usize {
        let mut count = 0;
        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_file() {
                    if let Some(ext) = path.extension() {
                        if ext == "spv" || ext == "meta" || ext == "key" || ext == "bin" {
                            count += 1;
                        }
                    }
                } else if path.is_dir() {
                    count += Self::count_shaders(&path);
                }
            }
        }
        count
    }

    /// Recursively copies a directory tree and returns the count of files copied
    pub fn copy_dir_all(src: &Path, dst: &Path) -> Result<usize, String> {
        fs::create_dir_all(dst).map_err(|e| format!("Klasör oluşturulamadı ({}): {}", dst.display(), e))?;
        let mut count = 0;
        let entries = fs::read_dir(src).map_err(|e| format!("Klasör okunamadı ({}): {}", src.display(), e))?;
        for entry in entries.flatten() {
            let src_path = entry.path();
            if fs::symlink_metadata(&src_path).map(|m| m.file_type().is_symlink()).unwrap_or(false) {
                continue;
            }
            let dst_path = dst.join(entry.file_name());
            if src_path.is_dir() {
                count += Self::copy_dir_all(&src_path, &dst_path)?;
            } else if src_path.is_file() {
                fs::copy(&src_path, &dst_path)
                    .map_err(|e| format!("Dosya kopyalanamadı ({} -> {}): {}", src_path.display(), dst_path.display(), e))?;
                count += 1;
            }
        }
        Ok(count)
    }

    /// Performs synchronous import of saves and shaders with safety backup
    pub fn import_saves_and_shaders(source: &Path, target: &Path) -> Result<(usize, usize), String> {
        crate::log_info!(
            "Save ve Shader içe aktarımı başlatılıyor: Kaynak: {}, Hedef: {}",
            source.display(),
            target.display()
        );

        // Target user directory
        let target_user = target.join("user");
        let target_savedata = target_user.join("savedata");
        let target_cache = target_user.join("cache/CUSA01715");

        let _ = fs::create_dir_all(&target_savedata);
        let _ = fs::create_dir_all(&target_cache);

        // 1. Safety backup of existing target saves
        if target_savedata.is_dir() {
            let mut existing_files = 0;
            let mut _slots = 0;
            Self::count_saves_recursive(&target_savedata, &mut existing_files, &mut _slots);
            if existing_files > 0 {
                let now = SystemTime::now()
                    .duration_since(SystemTime::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs();
                let backup_dir = target_user
                    .join("savedata_backups")
                    .join(format!("backup_pre_import_{}", now));
                Self::copy_dir_all(&target_savedata, &backup_dir)?;
                crate::log_info!("Mevcut kayıtlar güvenlik amacıyla yedeklendi: {}", backup_dir.display());
            }
        }

        // 2. Locate source savedata
        let source_savedata_opt = [
            source.join("user/savedata"),
            source.join("savedata"),
            source.join("home/1000/savedata"),
        ]
        .into_iter()
        .find(|p| p.is_dir());

        let mut copied_saves = 0;
        if let Some(src_save) = source_savedata_opt {
            copied_saves = Self::copy_dir_all(&src_save, &target_savedata)?;
            crate::log_info!("{} adet save dosyası kopyalandı.", copied_saves);
        }

        // 3. Locate source shaders
        let source_cache_opt = [
            source.join("user/cache/CUSA01715"),
            source.join("cache/CUSA01715"),
            source.join("user/cache"),
            source.join("cache"),
        ]
        .into_iter()
        .find(|p| p.is_dir());

        let mut copied_shaders = 0;
        if let Some(src_cache) = source_cache_opt {
            copied_shaders = Self::copy_dir_all(&src_cache, &target_cache)?;
            crate::log_info!("{} adet derlenmiş shader kopyalandı.", copied_shaders);

            // Ensure link/mirror CUSA01623 -> CUSA01715
            let cusa1623 = target_user.join("cache/CUSA01623");
            if !cusa1623.exists() {
                #[cfg(unix)]
                {
                    let _ = std::os::unix::fs::symlink("CUSA01715", &cusa1623);
                }
                #[cfg(windows)]
                {
                    if std::os::windows::fs::symlink_dir(&target_cache, &cusa1623).is_err() {
                        let _ = Self::copy_dir_all(&target_cache, &cusa1623);
                    }
                }
            }
        }

        // Also copy play_time.txt if source has it
        let src_playtime = source.join("user/play_time.txt");
        let dst_playtime = target_user.join("play_time.txt");
        if src_playtime.is_file() && !dst_playtime.is_file() {
            let _ = fs::copy(&src_playtime, &dst_playtime);
        }

        if copied_saves == 0 && copied_shaders == 0 {
            return Err("Seçilen kaynakta aktarılacak save veya shader bulunamadı.".into());
        }

        Ok((copied_saves, copied_shaders))
    }

    /// Spawns background thread to import saves and shaders asynchronously
    pub fn start_import_async(
        source: PathBuf,
        target: PathBuf,
        tx: Sender<Result<(usize, usize), String>>,
    ) {
        thread::spawn(move || {
            let res = Self::import_saves_and_shaders(&source, &target);
            let _ = tx.send(res);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_inspect_and_import_saves_and_shaders() {
        let temp_dir = std::env::temp_dir().join("gow3_importer_test_env");
        let _ = fs::remove_dir_all(&temp_dir);

        let source = temp_dir.join("source");
        let target = temp_dir.join("target");

        let src_savedata = source.join("user/savedata/1/CUSA01715/AUTOSAVE");
        let _ = fs::create_dir_all(&src_savedata);
        fs::write(src_savedata.join("SAVEDATA"), b"save_test_data").unwrap();

        let src_cache = source.join("user/cache/CUSA01715");
        let _ = fs::create_dir_all(&src_cache);
        fs::write(src_cache.join("shader1.spv"), b"spv1").unwrap();
        fs::write(src_cache.join("shader1.meta"), b"meta1").unwrap();

        let info = Gow3Importer::inspect_source(&source);
        assert!(info.is_valid);
        assert_eq!(info.save_file_count, 1);
        assert_eq!(info.save_slot_count, 1);
        assert_eq!(info.shader_count, 2);

        // Run import
        let res = Gow3Importer::import_saves_and_shaders(&source, &target);
        assert!(res.is_ok());
        let (saves, shaders) = res.unwrap();
        assert_eq!(saves, 1);
        assert_eq!(shaders, 2);

        assert!(target.join("user/savedata/1/CUSA01715/AUTOSAVE/SAVEDATA").is_file());
        assert!(target.join("user/cache/CUSA01715/shader1.spv").is_file());

        let _ = fs::remove_dir_all(&temp_dir);
    }
}
