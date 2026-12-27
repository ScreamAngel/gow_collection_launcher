use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstalledMod {
    pub folder_name: String,
    pub title: String,
    pub author: String,
    pub version: String,
    pub description: String,
    pub file_count: usize,
    pub sample_files: Vec<String>,
    pub is_enabled: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ModsConfig {
    #[serde(default, alias = "disabled_mods")]
    pub disabled: Vec<String>,
    #[serde(default, alias = "load_order")]
    pub order: Vec<String>,
}

impl ModsConfig {
    pub fn load(base_dir: &Path) -> Self {
        let path = Self::config_path(base_dir);
        let mut cfg = Self::default();
        let loaded_from_file = path.is_file();

        if loaded_from_file {
            if let Ok(text) = fs::read_to_string(&path) {
                if let Ok(parsed) = serde_json::from_str::<ModsConfig>(&text) {
                    cfg = parsed;
                }
            }
        }

        // Cross-check launcher_config.json only when mods_config.json does not yet exist
        let mut l_cfg_candidates = vec![base_dir.join("launcher_config.json"), base_dir.join("gow3-linux/launcher_config.json")];
        if let Some(p) = base_dir.parent().filter(|p| !p.as_os_str().is_empty()) {
            l_cfg_candidates.push(p.join("launcher_config.json"));
            l_cfg_candidates.push(p.join("gow3-linux/launcher_config.json"));
        }

        if !loaded_from_file {
            for l_cfg in &l_cfg_candidates {
                if l_cfg.is_file() {
                    if let Ok(text) = fs::read_to_string(l_cfg) {
                        if let Ok(val) = serde_json::from_str::<serde_json::Value>(&text) {
                            if let Some(arr) = val.get("disabled_mods").and_then(|v| v.as_array()) {
                                let l_disabled: Vec<String> = arr.iter().filter_map(|s| s.as_str().map(|x| x.to_string())).collect();
                                if !l_disabled.is_empty() {
                                    cfg.disabled = l_disabled;
                                }
                            }
                        }
                    }
                    break;
                }
            }
        }

        cfg
    }

    pub fn save(&self, base_dir: &Path) -> Result<(), String> {
        let path = Self::config_path(base_dir);
        let json_val = serde_json::json!({
            "disabled": self.disabled,
            "order": self.order
        });
        let text = serde_json::to_string_pretty(&json_val).map_err(|e| e.to_string())?;
        fs::write(&path, text).map_err(|e| e.to_string())?;

        // Synchronize launcher_config.json's disabled_mods so gow3-launcher never overwrites with stale values
        let mut l_cfg_candidates = vec![
            base_dir.join("launcher_config.json"),
            base_dir.join("gow3-linux/launcher_config.json"),
        ];
        if let Some(p) = base_dir.parent().filter(|p| !p.as_os_str().is_empty()) {
            l_cfg_candidates.push(p.join("launcher_config.json"));
            l_cfg_candidates.push(p.join("gow3-linux/launcher_config.json"));
        }
        for l_cfg in &l_cfg_candidates {
            if l_cfg.is_file() {
                if let Ok(content) = fs::read_to_string(l_cfg) {
                    if let Ok(mut val) = serde_json::from_str::<serde_json::Value>(&content) {
                        val["disabled_mods"] = serde_json::to_value(&self.disabled).unwrap_or_default();
                        if let Ok(out_str) = serde_json::to_string_pretty(&val) {
                            let _ = fs::write(l_cfg, out_str);
                        }
                    }
                }
            }
        }

        Ok(())
    }

    fn config_path(base_dir: &Path) -> PathBuf {
        let mut candidates = vec![
            base_dir.join("mods_config.json"),
            base_dir.join("gow3-linux/mods_config.json"),
        ];
        if let Some(parent) = base_dir.parent().filter(|p| !p.as_os_str().is_empty()) {
            candidates.push(parent.join("mods_config.json"));
            candidates.push(parent.join("gow3-linux/mods_config.json"));
        }
        for c in &candidates {
            if c.is_file() {
                return c.clone();
            }
        }
        let mods_dir = resolve_mods_dir(base_dir);
        if let Some(p) = mods_dir.parent().filter(|p| !p.as_os_str().is_empty()) {
            return p.join("mods_config.json");
        }
        base_dir.join("mods_config.json")
    }
}

pub fn resolve_mods_dir(base_dir: &Path) -> PathBuf {
    let candidates = [
        base_dir.join("mods"),
        base_dir.join("gow3-linux/mods"),
        base_dir.parent().map(|p| p.join("mods")).unwrap_or_default(),
        base_dir.parent().map(|p| p.join("gow3-linux/mods")).unwrap_or_default(),
    ];

    for c in candidates {
        if c.is_dir() {
            return c;
        }
    }
    base_dir.join("mods")
}

pub fn open_mods_folder(base_dir: &Path) {
    let dir = resolve_mods_dir(base_dir);
    let _ = fs::create_dir_all(&dir);
    let _ = crate::platform::open_path_in_file_manager(&dir);
}

pub fn scan_installed_mods(base_dir: &Path, disabled_mods: &[String]) -> Vec<InstalledMod> {
    let mods_dir = resolve_mods_dir(base_dir);
    if !mods_dir.is_dir() {
        let _ = fs::create_dir_all(&mods_dir);
        return Vec::new();
    }

    let mut list = Vec::new();

    if let Ok(entries) = fs::read_dir(&mods_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let folder_name = entry.file_name().to_string_lossy().to_string();
            if folder_name.starts_with('.')
                || folder_name.eq_ignore_ascii_case("gow3-windows")
                || folder_name.eq_ignore_ascii_case("gow3-linux")
                || path.join("run.py").is_file()
            {
                continue;
            }

            let mut title = folder_name.clone();
            let mut author = "Bilinmeyen Yazar".to_string();
            let mut version = "v1.0".to_string();
            let mut description = String::new();

            // 1. Try reading mod.json
            let json_path = path.join("mod.json");
            if json_path.is_file() {
                if let Ok(text) = fs::read_to_string(&json_path) {
                    if let Ok(val) = serde_json::from_str::<serde_json::Value>(&text) {
                        if let Some(n) = val["name"].as_str() {
                            title = n.to_string();
                        }
                        if let Some(a) = val["author"].as_str() {
                            author = a.to_string();
                        }
                        if let Some(v) = val["version"].as_str() {
                            version = v.to_string();
                        }
                        if let Some(d) = val["description"].as_str() {
                            description = d.to_string();
                        }
                    }
                }
            }

            // 2. Try reading README.txt / README.md
            if description.is_empty() {
                let candidates = [
                    path.join("README.txt"),
                    path.join("readme.txt"),
                    path.join("README.md"),
                    path.join("readme.md"),
                ];
                for r in &candidates {
                    if r.is_file() {
                        if let Ok(text) = fs::read_to_string(r) {
                            for line in text.lines() {
                                let l = line.trim();
                                if let Some(stripped) = l.strip_prefix("Mod Name :") {
                                    if title == folder_name {
                                        title = stripped.trim().to_string();
                                    }
                                } else if let Some(stripped) = l.strip_prefix("Author :") {
                                    author = stripped.trim().to_string();
                                } else if let Some(stripped) = l.strip_prefix("Description :") {
                                    description = stripped.trim().to_string();
                                } else if let Some(stripped) = l.strip_prefix("Version :") {
                                    version = stripped.trim().to_string();
                                }
                            }
                            if description.is_empty() {
                                description = text.chars().take(220).collect();
                            }
                            break;
                        }
                    }
                }
            }

            // 3. Scan mod files
            let mut file_count = 0;
            let mut sample_files = Vec::new();
            scan_mod_files_recursive(&path, &mut file_count, &mut sample_files);

            let is_enabled = !disabled_mods.contains(&folder_name);

            list.push(InstalledMod {
                folder_name,
                title,
                author,
                version,
                description,
                file_count,
                sample_files,
                is_enabled,
            });
        }
    }

    list.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()));
    list
}

fn scan_mod_files_recursive(dir: &Path, count: &mut usize, samples: &mut Vec<String>) {
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                scan_mod_files_recursive(&p, count, samples);
            } else if p.is_file() {
                let name = entry.file_name().to_string_lossy().to_string();
                let lower = name.to_lowercase();
                if lower.ends_with(".txt")
                    || lower.ends_with(".md")
                    || lower.ends_with(".json")
                    || lower.ends_with(".jpg")
                    || lower.ends_with(".png")
                    || lower.ends_with(".ini")
                {
                    continue;
                }
                *count += 1;
                if samples.len() < 3 {
                    samples.push(name);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_scan_mods() {
        let current_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let mods = scan_installed_mods(&current_dir, &[]);
        // Even if empty or with sample mods, should not panic
        println!("Found {} mods", mods.len());
    }
}
