use std::collections::BTreeSet;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::mpsc::Sender;

#[derive(Debug, Clone)]
pub struct BackupTarget {
    pub archive_prefix: &'static str,
    pub label: &'static str,
    pub disk_dir: PathBuf,
}

#[derive(Debug, Clone)]
pub struct BackupReport {
    pub is_import: bool,
    pub zip_path: PathBuf,
    pub file_count: usize,
    pub total_bytes: u64,
    pub sections: Vec<String>,
    pub restored_trophies: bool,
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

pub fn sanitize_zip_entry_path(raw: &str) -> Option<PathBuf> {
    let normalized = raw.replace('\\', "/");
    if normalized.starts_with('/') || normalized.contains('\0') || normalized.contains(':') {
        return None;
    }
    let trimmed = normalized.trim_end_matches('/');
    if trimmed.is_empty() {
        return None;
    }
    let mut clean = PathBuf::new();
    for comp in Path::new(trimmed).components() {
        match comp {
            Component::Normal(seg) => clean.push(seg),
            _ => return None,
        }
    }
    if clean.as_os_str().is_empty() {
        None
    } else {
        Some(clean)
    }
}

pub fn write_zip_archive(dst_zip: &Path, entries: &[(String, Vec<u8>)]) -> Result<(), String> {
    if let Some(parent) = dst_zip.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Yedek klasörü oluşturulamadı: {}", e))?;
    }

    let mut out = Vec::with_capacity(64 * 1024);
    let mut central_dir = Vec::new();
    let mut entry_count: u16 = 0;

    for (name, data) in entries {
        if entry_count == u16::MAX {
            return Err("Yedeklenecek dosya sayısı ZIP sınırını (65535) aştı.".into());
        }
        let clean_name = name.replace('\\', "/");
        let name_bytes = clean_name.as_bytes();
        let file_crc = crc32(data);
        let uncomp_len = data.len() as u32;

        let compressed = miniz_oxide::deflate::compress_to_vec(data, 6);
        let (method, payload): (u16, &[u8]) = if !data.is_empty() && compressed.len() < data.len() {
            (8, &compressed)
        } else {
            (0, data)
        };
        let comp_len = payload.len() as u32;
        let local_offset = out.len() as u32;

        // Local File Header (30 bytes + name)
        out.extend_from_slice(&0x0403_4B50u32.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes()); // version needed: 2.0
        out.extend_from_slice(&0x0800u16.to_le_bytes()); // UTF-8 filename flag
        out.extend_from_slice(&method.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // mod time
        out.extend_from_slice(&0x5421u16.to_le_bytes()); // mod date
        out.extend_from_slice(&file_crc.to_le_bytes());
        out.extend_from_slice(&comp_len.to_le_bytes());
        out.extend_from_slice(&uncomp_len.to_le_bytes());
        out.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // extra len
        out.extend_from_slice(name_bytes);
        out.extend_from_slice(payload);

        // Central Directory Header (46 bytes + name)
        central_dir.extend_from_slice(&0x0201_4B50u32.to_le_bytes());
        central_dir.extend_from_slice(&20u16.to_le_bytes()); // version made by
        central_dir.extend_from_slice(&20u16.to_le_bytes()); // version needed
        central_dir.extend_from_slice(&0x0800u16.to_le_bytes()); // UTF-8 flag
        central_dir.extend_from_slice(&method.to_le_bytes());
        central_dir.extend_from_slice(&0u16.to_le_bytes());
        central_dir.extend_from_slice(&0x5421u16.to_le_bytes());
        central_dir.extend_from_slice(&file_crc.to_le_bytes());
        central_dir.extend_from_slice(&comp_len.to_le_bytes());
        central_dir.extend_from_slice(&uncomp_len.to_le_bytes());
        central_dir.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        central_dir.extend_from_slice(&0u16.to_le_bytes()); // extra len
        central_dir.extend_from_slice(&0u16.to_le_bytes()); // comment len
        central_dir.extend_from_slice(&0u16.to_le_bytes()); // disk number
        central_dir.extend_from_slice(&0u16.to_le_bytes()); // internal attrs
        central_dir.extend_from_slice(&0u32.to_le_bytes()); // external attrs
        central_dir.extend_from_slice(&local_offset.to_le_bytes());
        central_dir.extend_from_slice(name_bytes);

        entry_count += 1;
    }

    let cd_offset = out.len() as u32;
    let cd_size = central_dir.len() as u32;
    out.extend_from_slice(&central_dir);

    // End of Central Directory Record (22 bytes)
    out.extend_from_slice(&0x0605_4B50u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes()); // disk number
    out.extend_from_slice(&0u16.to_le_bytes()); // cd start disk
    out.extend_from_slice(&entry_count.to_le_bytes());
    out.extend_from_slice(&entry_count.to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes()); // comment len

    let tmp_path = dst_zip.with_extension("zip.tmp");
    fs::write(&tmp_path, &out)
        .map_err(|e| format!("Yedek ZIP dosyası yazılamadı: {}", e))?;
    if dst_zip.exists() {
        let _ = fs::remove_file(dst_zip);
    }
    fs::rename(&tmp_path, dst_zip)
        .map_err(|e| format!("Yedek ZIP kaydedilemedi: {}", e))?;
    Ok(())
}

pub fn read_zip_archive(src_zip: &Path) -> Result<Vec<(String, Vec<u8>)>, String> {
    let bytes = fs::read(src_zip)
        .map_err(|e| format!("Yedek ZIP dosyası okunamadı: {}", e))?;
    if bytes.len() < 22 {
        return Err("Geçersiz veya bozuk ZIP dosyası.".into());
    }

    let search_start = bytes.len().saturating_sub(65_557);
    let mut eocd_pos = None;
    for pos in (search_start..=bytes.len() - 22).rev() {
        if &bytes[pos..pos + 4] == b"PK\x05\x06" {
            eocd_pos = Some(pos);
            break;
        }
    }
    let eocd = eocd_pos.ok_or_else(|| "Geçerli bir ZIP dizin sonu (EOCD) bulunamadı.".to_string())?;
    let total_entries = u16::from_le_bytes(bytes[eocd + 10..eocd + 12].try_into().unwrap()) as usize;
    let cd_size = u32::from_le_bytes(bytes[eocd + 12..eocd + 16].try_into().unwrap()) as usize;
    let cd_offset = u32::from_le_bytes(bytes[eocd + 16..eocd + 20].try_into().unwrap()) as usize;

    if cd_offset + cd_size > bytes.len() {
        return Err("ZIP merkez dizini bozuk.".into());
    }

    let mut result = Vec::with_capacity(total_entries);
    let mut cursor = cd_offset;
    for _ in 0..total_entries {
        if cursor + 46 > bytes.len() || &bytes[cursor..cursor + 4] != b"PK\x01\x02" {
            return Err("ZIP merkez dizin başlığı okunamadı.".into());
        }
        let method = u16::from_le_bytes(bytes[cursor + 10..cursor + 12].try_into().unwrap());
        let expected_crc = u32::from_le_bytes(bytes[cursor + 16..cursor + 20].try_into().unwrap());
        let comp_size = u32::from_le_bytes(bytes[cursor + 20..cursor + 24].try_into().unwrap()) as usize;
        let name_len = u16::from_le_bytes(bytes[cursor + 28..cursor + 30].try_into().unwrap()) as usize;
        let extra_len = u16::from_le_bytes(bytes[cursor + 30..cursor + 32].try_into().unwrap()) as usize;
        let comment_len = u16::from_le_bytes(bytes[cursor + 32..cursor + 34].try_into().unwrap()) as usize;
        let local_offset = u32::from_le_bytes(bytes[cursor + 42..cursor + 46].try_into().unwrap()) as usize;

        let name_end = cursor + 46 + name_len;
        if name_end + extra_len + comment_len > bytes.len() {
            return Err("ZIP dosya adı sınırı aşıyor.".into());
        }
        let name = String::from_utf8_lossy(&bytes[cursor + 46..name_end]).to_string();
        cursor = name_end + extra_len + comment_len;

        if name.ends_with('/') || name.ends_with('\\') {
            continue;
        }

        if local_offset + 30 > bytes.len() || &bytes[local_offset..local_offset + 4] != b"PK\x03\x04" {
            return Err(format!("ZIP yerel dosya başlığı geçersiz: {}", name));
        }
        let lf_name_len = u16::from_le_bytes(bytes[local_offset + 26..local_offset + 28].try_into().unwrap()) as usize;
        let lf_extra_len = u16::from_le_bytes(bytes[local_offset + 28..local_offset + 30].try_into().unwrap()) as usize;
        let data_start = local_offset + 30 + lf_name_len + lf_extra_len;
        let data_end = data_start + comp_size;
        if data_end > bytes.len() {
            return Err(format!("ZIP sıkıştırılmış veri bozuk: {}", name));
        }
        let raw_payload = &bytes[data_start..data_end];
        let decompressed = match method {
            0 => raw_payload.to_vec(),
            8 => miniz_oxide::inflate::decompress_to_vec(raw_payload)
                .map_err(|e| format!("ZIP açma hatası ({}): {:?}", name, e))?,
            other => return Err(format!("Desteklenmeyen ZIP sıkıştırma yöntemi ({}): {}", other, name)),
        };
        if crc32(&decompressed) != expected_crc {
            return Err(format!("ZIP sağlama toplamı (CRC32) uyuşmuyor: {}", name));
        }
        result.push((name, decompressed));
    }

    Ok(result)
}

pub fn collect_backup_targets(base_dir: &Path, config: &crate::config::LauncherConfig) -> Vec<BackupTarget> {
    let mut targets = Vec::new();

    // 1. PCSX2 (GoW I & II)
    let pcsx2_bin = config
        .games
        .get("gow1")
        .map(|g| g.emulator_bin.as_str())
        .filter(|s| !s.trim().is_empty());
    let pcsx2_dir = crate::platform::locate_pcsx2_config_dir_with_custom(pcsx2_bin);
    let (_, pcsx2_cfg) = crate::pcsx2_config::Pcsx2Config::locate_and_load("gow1");
    targets.push(BackupTarget {
        archive_prefix: "pcsx2/memcards",
        label: "PCSX2 Hafıza Kartları (GoW I & II)",
        disk_dir: pcsx2_cfg.get_memcards_dir(),
    });
    if let Some(ref p_dir) = pcsx2_dir {
        targets.push(BackupTarget {
            archive_prefix: "pcsx2/sstates",
            label: "PCSX2 Hızlı Kayıtlar",
            disk_dir: p_dir.join("sstates"),
        });
        targets.push(BackupTarget {
            archive_prefix: "pcsx2/cache",
            label: "PCSX2 Shader Önbelleği",
            disk_dir: p_dir.join("cache"),
        });
    }

    // 2. PPSSPP (Chains of Olympus & Ghost of Sparta)
    let ppsspp_bin = config
        .games
        .get("gow_coo")
        .map(|g| g.emulator_bin.as_str())
        .filter(|s| !s.trim().is_empty());
    if let Some(psp_dir) = crate::platform::locate_ppsspp_config_dir_with_custom(ppsspp_bin) {
        targets.push(BackupTarget {
            archive_prefix: "ppsspp/PSP/SAVEDATA",
            label: "PPSSPP Kayıt Verileri (PSP)",
            disk_dir: psp_dir.join("PSP/SAVEDATA"),
        });
        targets.push(BackupTarget {
            archive_prefix: "ppsspp/PSP/PPSSPP_STATE",
            label: "PPSSPP Hızlı Kayıtlar",
            disk_dir: psp_dir.join("PSP/PPSSPP_STATE"),
        });
        targets.push(BackupTarget {
            archive_prefix: "ppsspp/PSP/SHADER",
            label: "PPSSPP Shader'lar",
            disk_dir: psp_dir.join("PSP/SHADER"),
        });
        targets.push(BackupTarget {
            archive_prefix: "ppsspp/PSP/SYSTEM/CACHE",
            label: "PPSSPP Shader Önbelleği",
            disk_dir: psp_dir.join("PSP/SYSTEM/CACHE"),
        });
    }

    // 3. RPCS3 (God of War: Ascension)
    let rpcs3_bin = config
        .games
        .get("gow_a")
        .map(|g| g.emulator_bin.as_str())
        .filter(|s| !s.trim().is_empty());
    let rpcs3_dir = crate::platform::locate_rpcs3_config_dir_with_custom(rpcs3_bin);
    targets.push(BackupTarget {
        archive_prefix: "rpcs3/savedata",
        label: "RPCS3 Kayıt Verileri (Ascension)",
        disk_dir: rpcs3_dir.join("dev_hdd0/home/00000001/savedata"),
    });
    let rpcs3_cache = crate::platform::locate_rpcs3_cache_dir();
    let rpcs3_cache_sub = if rpcs3_cache.join("cache").is_dir() {
        rpcs3_cache.join("cache")
    } else {
        rpcs3_dir.join("cache")
    };
    targets.push(BackupTarget {
        archive_prefix: "rpcs3/cache",
        label: "RPCS3 Shader Önbelleği",
        disk_dir: rpcs3_cache_sub,
    });

    // 4. God of War III Remastered (gow3-launcher / shadPS4)
    let gow3_root = config
        .games
        .get("gow3")
        .map(|g| PathBuf::from(&g.emulator_bin))
        .filter(|p| p.is_file())
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .or_else(|| {
            crate::platform::find_gow3_launcher_binary(base_dir)
                .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        })
        .unwrap_or_else(|| base_dir.to_path_buf());

    targets.push(BackupTarget {
        archive_prefix: "gow3/savedata",
        label: "God of War III Kayıt Verileri",
        disk_dir: gow3_root.join("user/savedata"),
    });
    targets.push(BackupTarget {
        archive_prefix: "gow3/cache",
        label: "God of War III Shader Önbelleği",
        disk_dir: gow3_root.join("user/cache/CUSA01715"),
    });

    targets
}

fn collect_files_recursive(
    root: &Path,
    cur: &Path,
    archive_prefix: &str,
    entries: &mut Vec<(String, Vec<u8>)>,
    total_bytes: &mut u64,
) -> Result<usize, String> {
    if !cur.is_dir() {
        return Ok(0);
    }
    let mut count = 0;
    let rd = fs::read_dir(cur)
        .map_err(|e| format!("Klasör okunamadı ({}): {}", cur.display(), e))?;
    for entry in rd.flatten() {
        let path = entry.path();
        if fs::symlink_metadata(&path).map(|m| m.file_type().is_symlink()).unwrap_or(false) {
            continue;
        }
        if path.is_dir() {
            count += collect_files_recursive(root, &path, archive_prefix, entries, total_bytes)?;
        } else if path.is_file() {
            let rel = path.strip_prefix(root).unwrap_or(&path);
            let rel_str = rel.to_string_lossy().replace('\\', "/");
            let data = fs::read(&path)
                .map_err(|e| format!("Dosya okunamadı ({}): {}", path.display(), e))?;
            *total_bytes += data.len() as u64;
            entries.push((format!("{}/{}", archive_prefix, rel_str), data));
            count += 1;
        }
    }
    Ok(count)
}

pub fn export_backup_to_zip_with_targets(
    zip_path: &Path,
    targets: &[BackupTarget],
    trophy_file: Option<&Path>,
) -> Result<BackupReport, String> {
    let mut entries: Vec<(String, Vec<u8>)> = Vec::new();
    let mut total_bytes: u64 = 0;
    let mut file_count: usize = 0;
    let mut sections = BTreeSet::new();

    for t in targets {
        if t.disk_dir.is_dir() {
            let added = collect_files_recursive(
                &t.disk_dir,
                &t.disk_dir,
                t.archive_prefix,
                &mut entries,
                &mut total_bytes,
            )?;
            if added > 0 {
                file_count += added;
                sections.insert(t.label.to_string());
            }
        }
    }

    if let Some(tf) = trophy_file {
        if tf.is_file() {
            if let Ok(data) = fs::read(tf) {
                total_bytes += data.len() as u64;
                entries.push(("launcher/trophies.json".to_string(), data));
                file_count += 1;
                sections.insert("Launcher Kupa Veritabanı".to_string());
            }
        }
    }

    if file_count == 0 {
        return Err(
            "Yedeklenecek kayıt (save) veya shader dosyası bulunamadı. Emülatörlerde henüz kayıtlı veri yok."
                .into(),
        );
    }

    let manifest = serde_json::json!({
        "app": "gow-hub",
        "version": "0.6.0",
        "os": std::env::consts::OS,
        "created_at": chrono::Local::now().to_rfc3339(),
        "file_count": file_count,
        "total_bytes": total_bytes,
        "sections": sections.iter().cloned().collect::<Vec<_>>(),
    });
    if let Ok(m_bytes) = serde_json::to_vec_pretty(&manifest) {
        entries.push(("backup_manifest.json".to_string(), m_bytes));
    }

    write_zip_archive(zip_path, &entries)?;

    Ok(BackupReport {
        is_import: false,
        zip_path: zip_path.to_path_buf(),
        file_count,
        total_bytes,
        sections: sections.into_iter().collect(),
        restored_trophies: false,
    })
}

pub fn import_backup_from_zip_with_targets(
    zip_path: &Path,
    targets: &[BackupTarget],
    trophy_file: Option<&Path>,
) -> Result<BackupReport, String> {
    let entries = read_zip_archive(zip_path)?;
    if entries.is_empty() {
        return Err("Seçilen ZIP yedeği boş.".into());
    }

    // Match longer archive prefixes first so nested paths don't collide
    let mut sorted_targets: Vec<&BackupTarget> = targets.iter().collect();
    sorted_targets.sort_by(|a, b| b.archive_prefix.len().cmp(&a.archive_prefix.len()));

    let mut file_count = 0_usize;
    let mut total_bytes = 0_u64;
    let mut sections = BTreeSet::new();
    let mut restored_trophies = false;

    for (raw_name, data) in entries {
        if raw_name == "backup_manifest.json" {
            continue;
        }
        let Some(clean_rel) = sanitize_zip_entry_path(&raw_name) else {
            continue;
        };
        let norm_str = clean_rel.to_string_lossy().replace('\\', "/");

        if norm_str == "launcher/trophies.json" {
            if let Some(tf) = trophy_file {
                if let Some(parent) = tf.parent() {
                    let _ = fs::create_dir_all(parent);
                }
                fs::write(tf, &data)
                    .map_err(|e| format!("Kupa veritabanı yazılamadı: {}", e))?;
                file_count += 1;
                total_bytes += data.len() as u64;
                sections.insert("Launcher Kupa Veritabanı".to_string());
                restored_trophies = true;
            }
            continue;
        }

        if let Some(target) = sorted_targets.iter().find(|t| {
            let pref = format!("{}/", t.archive_prefix);
            norm_str.starts_with(&pref)
        }) {
            let pref = format!("{}/", target.archive_prefix);
            let sub_rel = norm_str.strip_prefix(&pref).unwrap_or("");
            if sub_rel.is_empty() {
                continue;
            }
            let dest_path = target.disk_dir.join(sub_rel);
            if let Some(parent) = dest_path.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("Hedef klasör oluşturulamadı ({}): {}", parent.display(), e))?;
            }
            fs::write(&dest_path, &data)
                .map_err(|e| format!("Yedek dosyası yazılamadı ({}): {}", dest_path.display(), e))?;
            file_count += 1;
            total_bytes += data.len() as u64;
            sections.insert(target.label.to_string());
        }
    }

    if file_count == 0 {
        return Err(
            "Bu ZIP dosyası tanınabilir God of War Save / Shader verisi içermiyor.".into(),
        );
    }

    Ok(BackupReport {
        is_import: true,
        zip_path: zip_path.to_path_buf(),
        file_count,
        total_bytes,
        sections: sections.into_iter().collect(),
        restored_trophies,
    })
}

pub fn start_export_backup(
    zip_path: PathBuf,
    base_dir: PathBuf,
    config: crate::config::LauncherConfig,
    tx: Sender<Result<BackupReport, String>>,
) {
    std::thread::spawn(move || {
        let targets = collect_backup_targets(&base_dir, &config);
        let trophy_file = base_dir.join("trophies.json");
        let res = export_backup_to_zip_with_targets(&zip_path, &targets, Some(&trophy_file));
        let _ = tx.send(res);
    });
}

pub fn start_import_backup(
    zip_path: PathBuf,
    base_dir: PathBuf,
    config: crate::config::LauncherConfig,
    tx: Sender<Result<BackupReport, String>>,
) {
    std::thread::spawn(move || {
        let targets = collect_backup_targets(&base_dir, &config);
        let trophy_file = base_dir.join("trophies.json");
        let res = import_backup_from_zip_with_targets(&zip_path, &targets, Some(&trophy_file));
        let _ = tx.send(res);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_zip_roundtrip_and_zip_slip_rejection() {
        let tmp = std::env::temp_dir().join(format!(
            "gow_zip_test_{}_{}",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ));
        let src_save = tmp.join("src_pcsx2_memcards");
        let src_shader = tmp.join("src_gow3_cache");
        let dst_save = tmp.join("dst_pcsx2_memcards");
        let dst_shader = tmp.join("dst_gow3_cache");
        let src_trophies = tmp.join("src_trophies.json");
        let dst_trophies = tmp.join("dst_trophies.json");
        fs::create_dir_all(&src_save).unwrap();
        fs::create_dir_all(&src_shader).unwrap();

        fs::write(src_save.join("Mcd001.ps2"), vec![0xABu8; 4096]).unwrap();
        fs::write(src_shader.join("pipeline.spv"), b"SPIRV_BINARY_DATA_1234567890").unwrap();
        fs::write(&src_trophies, b"{\"unlocked\":[\"first_blood\"]}").unwrap();

        let src_targets = vec![
            BackupTarget {
                archive_prefix: "pcsx2/memcards",
                label: "PCSX2 Hafıza Kartları",
                disk_dir: src_save.clone(),
            },
            BackupTarget {
                archive_prefix: "gow3/cache",
                label: "GoW III Shader Önbelleği",
                disk_dir: src_shader.clone(),
            },
        ];
        let zip_path = tmp.join("test_backup.zip");
        let export_rep = export_backup_to_zip_with_targets(&zip_path, &src_targets, Some(&src_trophies)).unwrap();
        assert!(!export_rep.is_import);
        assert_eq!(export_rep.file_count, 3);
        assert!(zip_path.is_file());

        let dst_targets = vec![
            BackupTarget {
                archive_prefix: "pcsx2/memcards",
                label: "PCSX2 Hafıza Kartları",
                disk_dir: dst_save.clone(),
            },
            BackupTarget {
                archive_prefix: "gow3/cache",
                label: "GoW III Shader Önbelleği",
                disk_dir: dst_shader.clone(),
            },
        ];
        let import_rep = import_backup_from_zip_with_targets(&zip_path, &dst_targets, Some(&dst_trophies)).unwrap();
        assert!(import_rep.is_import);
        assert!(import_rep.restored_trophies);
        assert_eq!(import_rep.file_count, 3);
        assert_eq!(fs::read(dst_save.join("Mcd001.ps2")).unwrap(), vec![0xABu8; 4096]);
        assert_eq!(fs::read(dst_shader.join("pipeline.spv")).unwrap(), b"SPIRV_BINARY_DATA_1234567890");
        assert_eq!(fs::read(&dst_trophies).unwrap(), b"{\"unlocked\":[\"first_blood\"]}");

        assert!(sanitize_zip_entry_path("../evil.txt").is_none());
        assert!(sanitize_zip_entry_path("/etc/passwd").is_none());
        assert!(sanitize_zip_entry_path("C:\\Windows\\system32").is_none());
        assert!(sanitize_zip_entry_path("pcsx2/memcards/Mcd001.ps2").is_some());

        let _ = fs::remove_dir_all(&tmp);
    }
}
