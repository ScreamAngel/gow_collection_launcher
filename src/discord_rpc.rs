use std::io::{Read, Write};
#[cfg(unix)]
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
#[cfg(windows)]
use std::fs::{File, OpenOptions};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[cfg(unix)]
type DiscordIpcStream = UnixStream;
#[cfg(windows)]
type DiscordIpcStream = File;

pub const DISCORD_GOW3_APP_ID: &str = "1440140183675867156";
pub const GOW3_COVER_ICON: &str =
    "https://cdn.discordapp.com/app-icons/1440140183675867156/2cbf4c7faf6444d474ff7b32b2025ec2.png";
pub const GOW3_BADGE_ICON: &str =
    "https://raw.githubusercontent.com/ScreamAngel/gow3_launcher/main/gow3.png";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameRpcMeta {
    pub id: String,
    pub title: String,
    pub platform: String,
    pub large_image: String,
    pub large_text: String,
    pub small_image: String,
    pub small_text: String,
}

pub fn get_game_rpc_meta(game_id: &str, title: &str, platform: &str) -> GameRpcMeta {
    match game_id {
        "gow1" => GameRpcMeta {
            id: "gow1".into(),
            title: if title.is_empty() { "God of War".into() } else { title.into() },
            platform: "PlayStation 2".into(),
            large_image: "https://images.igdb.com/igdb/image/upload/t_cover_big/co1r7h.jpg".into(),
            large_text: "God of War (2005)".into(),
            small_image: "https://raw.githubusercontent.com/PCSX2/pcsx2/master/bin/resources/icons/AppIconLarge.png".into(),
            small_text: "PCSX2 • PlayStation 2".into(),
        },
        "gow2" => GameRpcMeta {
            id: "gow2".into(),
            title: if title.is_empty() { "God of War II".into() } else { title.into() },
            platform: "PlayStation 2".into(),
            large_image: "https://images.igdb.com/igdb/image/upload/t_cover_big/co1t9j.jpg".into(),
            large_text: "God of War II (2007)".into(),
            small_image: "https://raw.githubusercontent.com/PCSX2/pcsx2/master/bin/resources/icons/AppIconLarge.png".into(),
            small_text: "PCSX2 • PlayStation 2".into(),
        },
        "gow_coo" => GameRpcMeta {
            id: "gow_coo".into(),
            title: if title.is_empty() { "God of War: Chains of Olympus".into() } else { title.into() },
            platform: "PlayStation Portable".into(),
            large_image: "https://images.igdb.com/igdb/image/upload/t_cover_big/co1r8c.jpg".into(),
            large_text: "God of War: Chains of Olympus".into(),
            small_image: "https://raw.githubusercontent.com/hrydgard/ppsspp/master/icons/hicolor/256x256/apps/ppsspp.png".into(),
            small_text: "PPSSPP • Vulkan HD".into(),
        },
        "gow3" => GameRpcMeta {
            id: "gow3".into(),
            title: if title.is_empty() { "God of War III Remastered".into() } else { title.into() },
            platform: "PlayStation 4".into(),
            large_image: "https://cdn.discordapp.com/app-icons/1440140183675867156/2cbf4c7faf6444d474ff7b32b2025ec2.png".into(),
            large_text: "God of War III Remastered".into(),
            small_image: "https://raw.githubusercontent.com/ScreamAngel/gow3_launcher/main/gow3.png".into(),
            small_text: "ScreamAngel Native Engine".into(),
        },
        "gow_gos" => GameRpcMeta {
            id: "gow_gos".into(),
            title: if title.is_empty() { "God of War: Ghost of Sparta".into() } else { title.into() },
            platform: "PlayStation Portable".into(),
            large_image: "https://images.igdb.com/igdb/image/upload/t_cover_big/co1r8f.jpg".into(),
            large_text: "God of War: Ghost of Sparta".into(),
            small_image: "https://raw.githubusercontent.com/hrydgard/ppsspp/master/icons/hicolor/256x256/apps/ppsspp.png".into(),
            small_text: "PPSSPP • Vulkan HD".into(),
        },
        "gow_a" => GameRpcMeta {
            id: "gow_a".into(),
            title: if title.is_empty() { "God of War: Ascension".into() } else { title.into() },
            platform: "PlayStation 3".into(),
            large_image: "https://images.igdb.com/igdb/image/upload/t_cover_big/co1r89.jpg".into(),
            large_text: "God of War: Ascension".into(),
            small_image: "https://raw.githubusercontent.com/RPCS3/rpcs3/master/rpcs3/rpcs3.png".into(),
            small_text: "RPCS3 • PlayStation 3".into(),
        },
        _ => GameRpcMeta {
            id: game_id.into(),
            title: if title.is_empty() { "God of War".into() } else { title.into() },
            platform: if platform.is_empty() { "PlayStation".into() } else { platform.into() },
            large_image: GOW3_COVER_ICON.into(),
            large_text: if title.is_empty() { "God of War Collection".into() } else { title.into() },
            small_image: GOW3_BADGE_ICON.into(),
            small_text: "God of War Collection".into(),
        },
    }
}

pub fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => {},
            '\t' => out.push_str(" "),
            _ => out.push(c),
        }
    }
    out
}

#[derive(Debug, Clone)]
pub enum RpcCommand {
    SetMenuGame {
        game_id: String,
        title: String,
        platform: String,
    },
    SetSpecialCard {
        card_name: String,
        details: String,
    },
    SetRequirements {
        item_title: String,
        target_game: String,
        is_ready: bool,
    },
    SetGameHub {
        game_id: String,
        title: String,
        platform: String,
        tab_name: String,
    },
    SetTopHub,
    SetInGame {
        game_id: String,
        title: String,
        platform: String,
        engine_or_emu: String,
    },
    #[allow(dead_code)]
    SetMenuMode {
        selected_game: String,
    },
    #[allow(dead_code)]
    SetInGameMode {
        game_title: String,
    },
    #[allow(dead_code)]
    SetChapter {
        chapter: String,
    },
    Shutdown,
}

pub struct DiscordRpcService {
    tx: Option<Sender<RpcCommand>>,
    in_game: bool,
}

impl DiscordRpcService {
    pub fn new() -> Self {
        let (tx, rx) = channel::<RpcCommand>();

        thread::spawn(move || {
            run_rpc_worker(rx);
        });

        Self {
            tx: Some(tx),
            in_game: false,
        }
    }

    pub fn set_menu_game(&mut self, game_id: &str, title: &str, platform: &str) {
        self.in_game = false;
        if let Some(ref tx) = self.tx {
            let _ = tx.send(RpcCommand::SetMenuGame {
                game_id: game_id.to_string(),
                title: title.to_string(),
                platform: platform.to_string(),
            });
        }
    }

    pub fn set_special_card(&mut self, card_name: &str, details: &str) {
        self.in_game = false;
        if let Some(ref tx) = self.tx {
            let _ = tx.send(RpcCommand::SetSpecialCard {
                card_name: card_name.to_string(),
                details: details.to_string(),
            });
        }
    }

    pub fn set_requirements(&mut self, item_title: &str, target_game: &str, is_ready: bool) {
        self.in_game = false;
        if let Some(ref tx) = self.tx {
            let _ = tx.send(RpcCommand::SetRequirements {
                item_title: item_title.to_string(),
                target_game: target_game.to_string(),
                is_ready,
            });
        }
    }

    pub fn set_game_hub(&mut self, game_id: &str, title: &str, platform: &str, tab_name: &str) {
        self.in_game = false;
        if let Some(ref tx) = self.tx {
            let _ = tx.send(RpcCommand::SetGameHub {
                game_id: game_id.to_string(),
                title: title.to_string(),
                platform: platform.to_string(),
                tab_name: tab_name.to_string(),
            });
        }
    }

    pub fn set_top_hub(&mut self) {
        self.in_game = false;
        if let Some(ref tx) = self.tx {
            let _ = tx.send(RpcCommand::SetTopHub);
        }
    }

    pub fn set_in_game(&mut self, game_id: &str, title: &str, platform: &str, engine_or_emu: &str) {
        self.in_game = true;
        if let Some(ref tx) = self.tx {
            let _ = tx.send(RpcCommand::SetInGame {
                game_id: game_id.to_string(),
                title: title.to_string(),
                platform: platform.to_string(),
                engine_or_emu: engine_or_emu.to_string(),
            });
        }
    }

    #[allow(dead_code)]
    pub fn set_menu_mode(&mut self, selected_game: &str) {
        self.in_game = false;
        if let Some(ref tx) = self.tx {
            let _ = tx.send(RpcCommand::SetMenuMode {
                selected_game: selected_game.to_string(),
            });
        }
    }

    #[allow(dead_code)]
    pub fn set_in_game_mode(&mut self, game_title: &str) {
        self.in_game = true;
        if let Some(ref tx) = self.tx {
            let _ = tx.send(RpcCommand::SetInGameMode {
                game_title: game_title.to_string(),
            });
        }
    }

    #[allow(dead_code)]
    pub fn is_in_game(&self) -> bool {
        self.in_game
    }
}

impl Drop for DiscordRpcService {
    fn drop(&mut self) {
        if let Some(ref tx) = self.tx {
            let _ = tx.send(RpcCommand::Shutdown);
        }
    }
}

fn connect_discord_socket() -> Option<DiscordIpcStream> {
    #[cfg(windows)]
    {
        for i in 0..10 {
            let pipe_path = format!(r"\\.\pipe\discord-ipc-{}", i);
            if let Ok(file) = OpenOptions::new().read(true).write(true).open(&pipe_path) {
                return Some(file);
            }
        }
        None
    }

    #[cfg(unix)]
    {
        let mut candidate_paths = Vec::new();

        if let Ok(xdg) = std::env::var("XDG_RUNTIME_DIR") {
            let p = PathBuf::from(&xdg);
            for i in 0..10 {
                candidate_paths.push(p.join(format!("discord-ipc-{}", i)));
                candidate_paths.push(p.join(format!("app/com.discordapp.Discord/discord-ipc-{}", i)));
                candidate_paths.push(p.join(format!("app/dev.vencord.Vesktop/discord-ipc-{}", i)));
                candidate_paths.push(p.join(format!("vesktop-ipc-{}", i)));
                candidate_paths.push(p.join(format!("snap.discord/discord-ipc-{}", i)));
            }
        }

        for i in 0..10 {
            candidate_paths.push(PathBuf::from(format!("/tmp/discord-ipc-{}", i)));
        }

        for path in candidate_paths {
            if path.exists() {
                if let Ok(stream) = UnixStream::connect(&path) {
                    let _ = stream.set_read_timeout(Some(Duration::from_millis(100)));
                    let _ = stream.set_write_timeout(Some(Duration::from_millis(500)));
                    return Some(stream);
                }
            }
        }

        None
    }
}

fn send_ipc_frame(stream: &mut DiscordIpcStream, op: u32, payload: &str) -> Result<(), std::io::Error> {
    let payload_bytes = payload.as_bytes();
    let length = payload_bytes.len() as u32;

    stream.write_all(&op.to_le_bytes())?;
    stream.write_all(&length.to_le_bytes())?;
    stream.write_all(payload_bytes)?;
    stream.flush()?;
    Ok(())
}

fn read_ipc_frame(stream: &mut DiscordIpcStream) -> Result<(u32, String), std::io::Error> {
    let mut op_buf = [0u8; 4];
    stream.read_exact(&mut op_buf)?;
    let op = u32::from_le_bytes(op_buf);

    let mut len_buf = [0u8; 4];
    stream.read_exact(&mut len_buf)?;
    let len = u32::from_le_bytes(len_buf) as usize;
    if len > 65_536 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "Discord IPC frame exceeded 64KB limit",
        ));
    }

    let mut payload = vec![0u8; len];
    stream.read_exact(&mut payload)?;
    let text = String::from_utf8_lossy(&payload).to_string();

    Ok((op, text))
}

struct ActiveRpcState {
    state: String,
    details: String,
    large_image: String,
    large_text: String,
    small_image: String,
    small_text: String,
    is_in_game: bool,
    active_game_id: Option<String>,
}

fn run_rpc_worker(rx: Receiver<RpcCommand>) {
    let mut stream = connect_discord_socket();
    let mut authenticated = false;

    if let Some(ref mut s) = stream {
        let handshake = format!(
            "{{\"v\":1,\"client_id\":\"{}\"}}",
            DISCORD_GOW3_APP_ID
        );
        if send_ipc_frame(s, 0, &handshake).is_ok() {
            if let Ok((_op, _resp)) = read_ipc_frame(s) {
                authenticated = true;
            }
        }
    }

    let launcher_start_epoch = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    let mut in_game_start_epoch: Option<u64> = None;
    let mut last_sent_payload: Option<String> = None;

    let mut active = ActiveRpcState {
        state: "Koleksiyonda Geziniyor".to_string(),
        details: "God of War Collection".to_string(),
        large_image: GOW3_COVER_ICON.to_string(),
        large_text: "God of War Collection".to_string(),
        small_image: GOW3_BADGE_ICON.to_string(),
        small_text: "Collection Hub".to_string(),
        is_in_game: false,
        active_game_id: None,
    };

    loop {
        let mut state_changed = false;

        match rx.recv_timeout(Duration::from_millis(1000)) {
            Ok(RpcCommand::Shutdown) => break,

            Ok(RpcCommand::SetMenuGame { game_id, title, platform }) => {
                in_game_start_epoch = None;
                let meta = get_game_rpc_meta(&game_id, &title, &platform);
                active.is_in_game = false;
                active.active_game_id = Some(game_id);
                active.details = "God of War Collection".to_string();
                active.state = format!("{} Seçildi", meta.title);
                active.large_image = meta.large_image;
                active.large_text = format!("{} • {}", meta.title, meta.platform);
                active.small_image = meta.small_image;
                active.small_text = meta.small_text;
                state_changed = true;
            }

            Ok(RpcCommand::SetSpecialCard { card_name, details }) => {
                in_game_start_epoch = None;
                active.is_in_game = false;
                active.active_game_id = None;
                active.details = "God of War Collection".to_string();
                active.state = card_name;
                active.large_image = GOW3_COVER_ICON.to_string();
                active.large_text = details;
                active.small_image = GOW3_BADGE_ICON.to_string();
                active.small_text = "Collection Hub".to_string();
                state_changed = true;
            }

            Ok(RpcCommand::SetRequirements { item_title, target_game, is_ready }) => {
                in_game_start_epoch = None;
                active.is_in_game = false;
                active.active_game_id = None;
                active.details = "Gereksinimler Merkezi".to_string();
                let status_tag = if is_ready { "● Kurulu" } else { "○ Eksik / Kurulmadı" };
                active.state = format!("{} ({})", item_title, status_tag);
                active.large_image = GOW3_COVER_ICON.to_string();
                active.large_text = format!("{} - {}", item_title, target_game);
                active.small_image = GOW3_BADGE_ICON.to_string();
                active.small_text = "Gereksinimler Merkezi".to_string();
                state_changed = true;
            }

            Ok(RpcCommand::SetGameHub { game_id, title, platform, tab_name }) => {
                in_game_start_epoch = None;
                let meta = get_game_rpc_meta(&game_id, &title, &platform);
                active.is_in_game = false;
                active.active_game_id = Some(game_id);
                active.details = format!("{} • Ayarlar", meta.title);
                active.state = tab_name;
                active.large_image = meta.large_image;
                active.large_text = format!("{} ({})", meta.title, meta.platform);
                active.small_image = meta.small_image;
                active.small_text = meta.small_text;
                state_changed = true;
            }

            Ok(RpcCommand::SetTopHub) => {
                in_game_start_epoch = None;
                active.is_in_game = false;
                active.active_game_id = None;
                active.details = "God of War Collection".to_string();
                active.state = "Sistem Profili & Donanım Durumu".to_string();
                active.large_image = GOW3_COVER_ICON.to_string();
                active.large_text = "Sistem Profili & Donanım Durumu".to_string();
                active.small_image = GOW3_BADGE_ICON.to_string();
                active.small_text = "Donanım Analizi".to_string();
                state_changed = true;
            }

            Ok(RpcCommand::SetInGame { game_id, title, platform, engine_or_emu }) => {
                let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
                in_game_start_epoch = Some(now);
                let meta = get_game_rpc_meta(&game_id, &title, &platform);
                active.is_in_game = true;
                active.active_game_id = Some(game_id.clone());
                active.details = format!("Oynuyor: {}", meta.title);
                active.state = match game_id.as_str() {
                    "gow1" => "Ares'in Gazabı • PCSX2 (PS2)".to_string(),
                    "gow2" => "Kaderin Efendisi • PCSX2 (PS2)".to_string(),
                    "gow_coo" => "Helios'un Peşinde • PPSSPP (PSP)".to_string(),
                    "gow_gos" => "Deimos'u Arayış • PPSSPP (PSP)".to_string(),
                    "gow_a" => "Furia'ların Laneti • RPCS3 (PS3)".to_string(),
                    "gow3" => "Olimpos Dağı Kuşatması (60+ FPS)".to_string(),
                    _ => format!("Oyun İçi ({})", engine_or_emu),
                };
                active.large_image = meta.large_image;
                active.large_text = format!("{} ({})", meta.title, meta.platform);
                active.small_image = meta.small_image;
                active.small_text = if !engine_or_emu.is_empty() { engine_or_emu } else { meta.small_text };
                state_changed = true;
            }

            Ok(RpcCommand::SetMenuMode { selected_game }) => {
                in_game_start_epoch = None;
                active.is_in_game = false;
                active.active_game_id = None;
                active.details = "God of War Collection".to_string();
                active.state = format!("{} Seçildi", selected_game);
                active.large_image = GOW3_COVER_ICON.to_string();
                active.large_text = selected_game;
                active.small_image = GOW3_BADGE_ICON.to_string();
                active.small_text = "Collection Hub".to_string();
                state_changed = true;
            }

            Ok(RpcCommand::SetInGameMode { game_title }) => {
                let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
                in_game_start_epoch = Some(now);
                active.is_in_game = true;
                active.details = format!("Oynuyor: {}", game_title);
                active.state = "Oyun İçi (Destansı Savaş)".to_string();
                active.large_image = GOW3_COVER_ICON.to_string();
                active.large_text = game_title;
                active.small_image = GOW3_BADGE_ICON.to_string();
                active.small_text = "ScreamAngel Engine".to_string();
                state_changed = true;
            }

            Ok(RpcCommand::SetChapter { chapter }) => {
                active.state = chapter;
                state_changed = true;
            }

            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                if active.is_in_game && active.active_game_id.as_deref() == Some("gow3") {
                    if let Some(ch) = detect_chapter_from_log() {
                        if active.state != ch {
                            active.state = ch;
                            state_changed = true;
                        }
                    }
                }
            }

            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
        }

        // Reconnect if connection was dropped
        if stream.is_none() || !authenticated {
            stream = connect_discord_socket();
            if let Some(ref mut s) = stream {
                let handshake = format!(
                    "{{\"v\":1,\"client_id\":\"{}\"}}",
                    DISCORD_GOW3_APP_ID
                );
                if send_ipc_frame(s, 0, &handshake).is_ok() {
                    if let Ok((_op, _resp)) = read_ipc_frame(s) {
                        authenticated = true;
                        last_sent_payload = None;
                    }
                }
            }
        }

        // Build and dispatch SET_ACTIVITY payload
        if let Some(ref mut s) = stream {
            if authenticated {
                let start_epoch = if let Some(epoch) = in_game_start_epoch {
                    epoch
                } else {
                    launcher_start_epoch
                };

                let activity_json = format!(
                    r#"{{"cmd":"SET_ACTIVITY","args":{{"pid":{},"activity":{{"state":"{}","details":"{}","timestamps":{{"start":{}}},"assets":{{"large_image":"{}","large_text":"{}","small_image":"{}","small_text":"{}"}},"buttons":[{{"label":"GitHub Projesi","url":"https://github.com/ScreamAngel/gow3_launcher"}},{{"label":"Collection Hub","url":"https://github.com/ScreamAngel"}}]}}}},"nonce":"gow_hub"}}"#,
                    std::process::id(),
                    json_escape(&active.state),
                    json_escape(&active.details),
                    start_epoch,
                    json_escape(&active.large_image),
                    json_escape(&active.large_text),
                    json_escape(&active.small_image),
                    json_escape(&active.small_text),
                );

                if state_changed || last_sent_payload.as_deref() != Some(&activity_json) {
                    if send_ipc_frame(s, 1, &activity_json).is_ok() {
                        last_sent_payload = Some(activity_json);
                        #[cfg(unix)]
                        if let Err(e) = read_ipc_frame(s) {
                            if e.kind() != std::io::ErrorKind::WouldBlock && e.kind() != std::io::ErrorKind::TimedOut {
                                stream = None;
                                authenticated = false;
                                last_sent_payload = None;
                            }
                        }
                    } else {
                        stream = None;
                        authenticated = false;
                        last_sent_payload = None;
                    }
                }
            }
        }
    }
}

fn detect_chapter_from_log() -> Option<String> {
    let log_candidates = [
        PathBuf::from("gow3_log.txt"),
        PathBuf::from("out/gow3_log.txt"),
        PathBuf::from("gow3-linux/gow3_log.txt"),
        PathBuf::from("../gow3_log.txt"),
        PathBuf::from("../../gow3_log.txt"),
    ];

    for path in log_candidates {
        if path.is_file() {
            if let Ok(mut f) = std::fs::File::open(&path) {
                use std::io::{Read, Seek, SeekFrom};
                let len = f.metadata().map(|m| m.len()).unwrap_or(0);
                let tail_bytes = 32 * 1024_u64;
                if len > tail_bytes {
                    let _ = f.seek(SeekFrom::Start(len - tail_bytes));
                }
                let mut raw = Vec::new();
                if f.read_to_end(&mut raw).is_ok() {
                    let content = String::from_utf8_lossy(&raw);
                    for line in content.lines().rev().take(200) {
                    if line.contains("WAD_STATS: WAD") || line.contains("/WAD/") || line.contains("LOAD_WAD") {
                        let upper = line.to_uppercase();
                        if upper.contains("POSEIDON") || upper.contains("OLYMP") {
                            return Some("Olympus Dağı (Poseidon Boss Fight)".to_string());
                        } else if upper.contains("HADES") || upper.contains("UNDERWORLD") {
                            return Some("Yeraltı Dünyası (Hades Boss Fight)".to_string());
                        } else if upper.contains("HELIOS") {
                            return Some("Olimpiya Şehri (Helios Boss Fight)".to_string());
                        } else if upper.contains("HERMES") {
                            return Some("Olimpiya Şehri (Hermes Kovalamacası)".to_string());
                        } else if upper.contains("HERC") || upper.contains("FORUM") {
                            return Some("Olympus Forumu (Hercules Boss Fight)".to_string());
                        } else if upper.contains("CRON") || upper.contains("TARTARUS") {
                            return Some("Tartarus Çukuru (Cronos Boss Fight)".to_string());
                        } else if upper.contains("HEPH") {
                            return Some("Hephaistos'un Ocağı (Boss Fight)".to_string());
                        } else if upper.contains("ZEUS") {
                            return Some("Olympus Tepesi (Zeus Boss Fight)".to_string());
                        } else if upper.contains("LABYRINTH") || upper.contains("PANDORA") {
                            return Some("Daedalus Labirenti (Pandora)".to_string());
                        } else if upper.contains("CHAINS") || upper.contains("BALANCE") {
                            return Some("Denge Zinciri (Chain of Balance)".to_string());
                        }
                    }
                }
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_game_rpc_meta_all_games() {
        let gow1 = get_game_rpc_meta("gow1", "God of War", "PS2");
        assert_eq!(gow1.platform, "PlayStation 2");
        assert!(gow1.large_image.contains("co1r7h.jpg"));
        assert!(gow1.small_image.contains("PCSX2"));

        let gow2 = get_game_rpc_meta("gow2", "God of War II", "PS2");
        assert_eq!(gow2.platform, "PlayStation 2");
        assert!(gow2.large_image.contains("co1t9j.jpg"));

        let gow3 = get_game_rpc_meta("gow3", "God of War III Remastered", "PS4");
        assert_eq!(gow3.platform, "PlayStation 4");
        assert!(gow3.large_image.contains("1440140183675867156"));

        let gow_coo = get_game_rpc_meta("gow_coo", "God of War: Chains of Olympus", "PSP");
        assert_eq!(gow_coo.platform, "PlayStation Portable");
        assert!(gow_coo.small_image.contains("ppsspp"));

        let gow_gos = get_game_rpc_meta("gow_gos", "God of War: Ghost of Sparta", "PSP");
        assert_eq!(gow_gos.platform, "PlayStation Portable");
        assert!(gow_gos.large_image.contains("co1r8f.jpg"));

        let gow_a = get_game_rpc_meta("gow_a", "God of War: Ascension", "PS3");
        assert_eq!(gow_a.platform, "PlayStation 3");
        assert!(gow_a.small_image.contains("rpcs3"));
    }

    #[test]
    fn test_json_escape() {
        let escaped = json_escape("God of War: \"Remastered\"\nNew\rLine\\Path");
        assert_eq!(escaped, "God of War: \\\"Remastered\\\"\\nNewLine\\\\Path");
    }
}
