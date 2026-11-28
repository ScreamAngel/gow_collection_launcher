use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default)]
pub struct ParamSfo {
    pub title_id: String,
    pub title: String,
    pub version: String,
    pub app_ver: String,
    pub category: String,
    pub ps3_system_ver: String,
    pub entries: HashMap<String, String>,

    // RPCS3 dev_hdd0 Patch Integration
    pub is_rpcs3_patch_active: bool,
    pub disc_version: String,
    pub active_version: String,
    pub rpcs3_patch_path: Option<PathBuf>,
}

impl ParamSfo {
    pub fn effective_version(&self) -> &str {
        if !self.active_version.is_empty() {
            &self.active_version
        } else if !self.app_ver.is_empty() && self.app_ver != "00.00" {
            &self.app_ver
        } else if !self.version.is_empty() {
            &self.version
        } else {
            "01.00"
        }
    }

    pub fn parse_file(path: &Path) -> Result<Self, String> {
        let bytes = fs::read(path).map_err(|e| format!("PARAM.SFO okunamadı ({}): {}", path.display(), e))?;
        Self::parse_bytes(&bytes)
    }

    pub fn parse_bytes(data: &[u8]) -> Result<Self, String> {
        if data.len() < 20 {
            return Err("Geçersiz SFO dosya boyutu (<20 bayt)".into());
        }

        if &data[0..4] != b"\x00PSF" {
            return Err("Geçersiz SFO başlık imzası (Magic mismatch)".into());
        }

        let key_table_off = u32::from_le_bytes(data[8..12].try_into().unwrap()) as usize;
        let data_table_off = u32::from_le_bytes(data[12..16].try_into().unwrap()) as usize;
        let entries_count = u32::from_le_bytes(data[16..20].try_into().unwrap()) as usize;

        let mut entries = HashMap::new();

        for i in 0..entries_count {
            let entry_off = 20 + i * 16;
            if entry_off + 16 > data.len() {
                break;
            }

            let key_off = u16::from_le_bytes(data[entry_off..entry_off + 2].try_into().unwrap()) as usize;
            let param_fmt = u16::from_le_bytes(data[entry_off + 2..entry_off + 4].try_into().unwrap());
            let param_len = u32::from_le_bytes(data[entry_off + 4..entry_off + 8].try_into().unwrap()) as usize;
            let val_data_off = u32::from_le_bytes(data[entry_off + 12..entry_off + 16].try_into().unwrap()) as usize;

            let abs_key_off = key_table_off + key_off;
            if abs_key_off >= data.len() {
                continue;
            }

            let key_end = data[abs_key_off..]
                .iter()
                .position(|&b| b == 0)
                .map(|p| abs_key_off + p)
                .unwrap_or(data.len());
            let key = String::from_utf8_lossy(&data[abs_key_off..key_end]).to_string();

            let abs_data_off = data_table_off + val_data_off;
            if abs_data_off + param_len > data.len() {
                continue;
            }

            let value_bytes = &data[abs_data_off..abs_data_off + param_len];
            let val_str = if param_fmt == 0x0404 && value_bytes.len() >= 4 {
                let num = u32::from_le_bytes(value_bytes[0..4].try_into().unwrap());
                num.to_string()
            } else {
                let mut trimmed = value_bytes;
                while let Some((&0, rest)) = trimmed.split_last() {
                    trimmed = rest;
                }
                String::from_utf8_lossy(trimmed).trim().to_string()
            };

            entries.insert(key, val_str);
        }

        let title_id = entries.get("TITLE_ID").cloned().unwrap_or_default();
        let title = entries.get("TITLE").cloned().unwrap_or_else(|| "God of War: Ascension".into());
        let version = entries.get("VERSION").cloned().unwrap_or_else(|| "01.00".into());
        let app_ver = entries.get("APP_VER").cloned().unwrap_or_else(|| version.clone());
        let category = entries.get("CATEGORY").cloned().unwrap_or_else(|| "DG".into());
        let ps3_system_ver = entries.get("PS3_SYSTEM_VER").cloned().unwrap_or_default();

        let active_version = if !app_ver.is_empty() { app_ver.clone() } else { version.clone() };

        Ok(Self {
            title_id,
            title,
            version: version.clone(),
            app_ver,
            category,
            ps3_system_ver,
            entries,
            is_rpcs3_patch_active: false,
            disc_version: version,
            active_version,
            rpcs3_patch_path: None,
        })
    }

    pub fn region_name(&self) -> &'static str {
        if self.title_id.len() < 4 {
            return "Bölgesiz / Bilinmeyen";
        }
        let prefix = &self.title_id[0..4];
        match prefix {
            "BCUS" | "NPUA" | "BLUS" => "Kuzey Amerika (US / NTSC-U)",
            "BCES" | "NPEA" | "BLES" => "Avrupa (EU / PAL)",
            "BCJS" | "NPJA" | "BLJS" => "Japonya (JP / NTSC-J)",
            "BCAS" | "NPHA" | "BLAS" => "Asya (AS)",
            _ => "Global / Çoklu Bölge",
        }
    }

    pub fn category_name(&self) -> &'static str {
        match self.category.as_str() {
            "DG" => "Blu-ray Disc (DG - Optik Medya)",
            "HG" => "PSN Digital (HG - Sabit Disk)",
            "GD" => "Game Data Patch (GD - Oyun Yaması)",
            _ => "PlayStation 3 Format",
        }
    }
}

pub fn parse_ps3_version_num(v: &str) -> u32 {
    let digits: String = v.chars().filter(|c| c.is_ascii_digit()).collect();
    digits.parse::<u32>().unwrap_or(100)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_real_ascension_sfo() {
        let candidates = [
            "/home/screamangel/İndirilenler/God of War Ascension/GowA-linux/God of War - Ascension (Europe Australia) (EnFrDeEsItNlPtPlRuElTr)/PS3_GAME/PARAM.SFO",
            "/home/screamangel/Belgeler/gowa/God of War - Ascension (Europe Australia) (EnFrDeEsItNlPtPlRuElTr)/PS3_GAME/PARAM.SFO",
            "/home/screamangel/.config/rpcs3/dev_hdd0/game/BCES01741/PARAM.SFO",
        ];
        for path_str in candidates {
            let p = Path::new(path_str);
            if p.exists() {
                let sfo = ParamSfo::parse_file(p).expect("Should parse Ascension SFO");
                assert_eq!(sfo.title_id, "BCES01741");
                assert_eq!(sfo.version, "01.00");
                assert_eq!(sfo.region_name(), "Avrupa (EU / PAL)");
                return;
            }
        }
    }

    #[test]
    fn test_parse_ps3_version_num() {
        assert_eq!(parse_ps3_version_num("01.00"), 100);
        assert_eq!(parse_ps3_version_num("01.04"), 104);
        assert_eq!(parse_ps3_version_num("01.12"), 112);
        assert!(parse_ps3_version_num("01.04") < parse_ps3_version_num("01.05"));
        assert!(parse_ps3_version_num("01.04") <= parse_ps3_version_num("01.04"));
    }

    #[test]
    fn test_effective_version_with_patch() {
        let sfo = ParamSfo {
            title_id: "BCES01741".into(),
            title: "God of War: Ascension".into(),
            version: "01.00".into(),
            app_ver: "01.00".into(),
            category: "DG".into(),
            ps3_system_ver: "04.3000".into(),
            entries: HashMap::new(),
            is_rpcs3_patch_active: true,
            disc_version: "01.00".into(),
            active_version: "01.04".into(),
            rpcs3_patch_path: Some(PathBuf::from("/test/PARAM.SFO")),
        };
        assert_eq!(sfo.effective_version(), "01.04");
        assert_eq!(sfo.disc_version, "01.00");
        assert!(sfo.is_rpcs3_patch_active);
    }
}
