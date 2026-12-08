use std::collections::HashMap;
use std::fs::File;
use std::io::{BufReader, Cursor};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// Zero-copy `AsRef<[u8]>` wrapper around `Arc<Vec<u8>>` so `rodio::Decoder` can read
/// directly from shared RAM without cloning multi-megabyte WAV buffers.
#[derive(Clone)]
struct SharedBytes(Arc<Vec<u8>>);

impl AsRef<[u8]> for SharedBytes {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

#[derive(Clone)]
pub enum TrackSource {
    AssetFile(String),
    MemoryWav { id: String, bytes: Arc<Vec<u8>> },
}

impl TrackSource {
    pub fn key(&self) -> &str {
        match self {
            TrackSource::AssetFile(name) => name.as_str(),
            TrackSource::MemoryWav { id, .. } => id.as_str(),
        }
    }
}

#[derive(Clone)]
enum FadeState {
    Idle,
    FadingOut { next_source: TrackSource, current_vol: f32 },
    FadingIn { target_vol: f32, current_vol: f32 },
}

#[derive(Debug, Clone)]
pub struct SfxGainConfig {
    pub nav: f32,
    pub confirm: f32,
    pub back: f32,
    pub launch: f32,
}

impl Default for SfxGainConfig {
    fn default() -> Self {
        Self {
            nav: 0.75,     // Subtle & soft for rapid card browsing
            confirm: 0.85, // Calm & deep feedback
            back: 0.75,    // Gentle downward tone
            launch: 1.00,  // Full warm cinematic presence
        }
    }
}

pub struct AudioEngine {
    _stream: Option<rodio::OutputStream>,
    stream_handle: Option<rodio::OutputStreamHandle>,
    bgm_sink: Option<Arc<Mutex<rodio::Sink>>>,
    current_source: Option<TrackSource>,
    pub current_track: Option<String>,
    fade_state: FadeState,
    base_dir: PathBuf,
    pub sfx_enabled: bool,
    pub music_enabled: bool,
    pub sfx_volume: f32,
    pub music_volume: f32,
    pub sfx_gains: SfxGainConfig,
    sfx_cache: HashMap<String, Arc<Vec<u8>>>,
}

impl AudioEngine {
    pub fn new(base_dir: PathBuf, sfx_enabled: bool, music_enabled: bool, sfx_vol: f32, music_vol: f32) -> Self {
        let (stream, stream_handle) = match rodio::OutputStream::try_default() {
            Ok((s, h)) => (Some(s), Some(h)),
            Err(e) => {
                eprintln!("[Audio] Could not initialize audio output stream: {}", e);
                (None, None)
            }
        };

        let mut engine = Self {
            _stream: stream,
            stream_handle,
            bgm_sink: None,
            current_source: None,
            current_track: None,
            fade_state: FadeState::Idle,
            base_dir: base_dir.clone(),
            sfx_enabled,
            music_enabled,
            sfx_volume: sfx_vol,
            music_volume: music_vol,
            sfx_gains: SfxGainConfig::default(),
            sfx_cache: HashMap::new(),
        };

        // Preload and cache UI SFX into memory for zero-latency instant playback
        let sfx_files = ["nav.wav", "confirm.wav", "back.wav", "launch.wav"];
        for sfx in sfx_files {
            let p = base_dir.join("assets/audio").join(sfx);
            if p.exists() {
                if let Ok(bytes) = std::fs::read(&p) {
                    engine.sfx_cache.insert(sfx.to_string(), Arc::new(bytes));
                }
            }
        }

        if engine.music_enabled {
            engine.request_track("calm_menu.ogg", true);
        }

        engine
    }

    /// Play sound effect with calibrated gain staging
    pub fn play_sfx_with_gain(&self, name: &str, gain_multiplier: f32) {
        if !self.sfx_enabled {
            return;
        }

        let Some(handle) = &self.stream_handle else {
            return;
        };

        let raw_bytes = if let Some(cached) = self.sfx_cache.get(name) {
            Some(cached.clone())
        } else {
            let p = self.base_dir.join("assets/audio").join(name);
            std::fs::read(&p).ok().map(Arc::new)
        };

        if let Some(bytes) = raw_bytes {
            let cursor = Cursor::new(SharedBytes(bytes));
            if let Ok(source) = rodio::Decoder::new(cursor) {
                if let Ok(sink) = rodio::Sink::try_new(handle) {
                    let final_vol = (self.sfx_volume * gain_multiplier).clamp(0.0, 1.0);
                    sink.set_volume(final_vol);
                    sink.append(source);
                    sink.detach();
                }
            }
        }
    }

    #[allow(dead_code)]
    pub fn play_sfx(&self, name: &str) {
        self.play_sfx_with_gain(name, 1.0);
    }

    pub fn play_nav(&self) {
        self.play_sfx_with_gain("nav.wav", self.sfx_gains.nav);
    }

    pub fn play_confirm(&self) {
        self.play_sfx_with_gain("confirm.wav", self.sfx_gains.confirm);
    }

    pub fn play_back(&self) {
        self.play_sfx_with_gain("back.wav", self.sfx_gains.back);
    }

    pub fn play_launch(&self) {
        self.play_sfx_with_gain("launch.wav", self.sfx_gains.launch);
    }

    /// Request a track change from `assets/audio/` with smooth fade-out and fade-in
    pub fn request_track(&mut self, track_filename: &str, immediate: bool) {
        self.request_source(TrackSource::AssetFile(track_filename.to_string()), immediate);
    }

    /// Request a track change from either an asset file or in-memory WAV bytes with smooth crossfade
    pub fn request_source(&mut self, source: TrackSource, immediate: bool) {
        let key = source.key().to_string();

        if !self.music_enabled {
            self.current_source = Some(source);
            self.current_track = Some(key);
            return;
        }

        // If already playing this track (and not fading out to something else), do nothing
        if let Some(curr) = &self.current_track {
            if curr == &key && !matches!(self.fade_state, FadeState::FadingOut { .. }) {
                return;
            }
        }
        // If already fading out toward this exact target track, keep fading cleanly
        if let FadeState::FadingOut { next_source, .. } = &self.fade_state {
            if next_source.key() == key {
                return;
            }
        }

        if immediate || self.bgm_sink.is_none() {
            self.start_source_direct(source, 0.0);
            self.fade_state = FadeState::FadingIn {
                target_vol: self.music_volume,
                current_vol: 0.0,
            };
        } else {
            let start_vol = match self.fade_state {
                FadeState::FadingIn { current_vol, .. } => current_vol,
                FadeState::FadingOut { current_vol, .. } => current_vol,
                FadeState::Idle => self.music_volume,
            };
            // Smoothly fade out current track first
            self.fade_state = FadeState::FadingOut {
                next_source: source,
                current_vol: start_vol,
            };
        }
    }

    /// Update smooth audio fading (call once per frame)
    pub fn update(&mut self, dt: f32) {
        if !self.music_enabled {
            return;
        }

        let fade_speed = 3.0; // Fades out/in over ~0.33 seconds

        match self.fade_state.clone() {
            FadeState::Idle => {}
            FadeState::FadingOut { next_source, current_vol } => {
                let new_vol = (current_vol - dt * fade_speed).max(0.0);
                self.set_active_sink_volume(new_vol);

                if new_vol <= 0.001 {
                    // Fully faded out, now start next track and fade it in!
                    self.stop_bgm();
                    self.start_source_direct(next_source, 0.0);
                    self.fade_state = FadeState::FadingIn {
                        target_vol: self.music_volume,
                        current_vol: 0.0,
                    };
                } else {
                    self.fade_state = FadeState::FadingOut {
                        next_source,
                        current_vol: new_vol,
                    };
                }
            }
            FadeState::FadingIn { target_vol, current_vol } => {
                let new_vol = (current_vol + dt * fade_speed).min(target_vol);
                self.set_active_sink_volume(new_vol);

                if new_vol >= target_vol - 0.001 {
                    self.set_active_sink_volume(target_vol);
                    self.fade_state = FadeState::Idle;
                } else {
                    self.fade_state = FadeState::FadingIn {
                        target_vol,
                        current_vol: new_vol,
                    };
                }
            }
        }
    }

    fn set_active_sink_volume(&self, vol: f32) {
        if let Some(sink_ref) = &self.bgm_sink {
            if let Ok(sink) = sink_ref.lock() {
                sink.set_volume(vol.clamp(0.0, 1.0));
            }
        }
    }

    fn start_source_direct(&mut self, source: TrackSource, initial_vol: f32) {
        self.stop_bgm();
        let key = source.key().to_string();
        self.current_source = Some(source.clone());
        self.current_track = Some(key);

        let Some(handle) = &self.stream_handle else {
            return;
        };

        match source {
            TrackSource::AssetFile(track_filename) => {
                let path = self.base_dir.join("assets/audio").join(&track_filename);
                if !path.exists() {
                    return;
                }
                if let Ok(file) = File::open(&path) {
                    let reader = BufReader::new(file);
                    if let Ok(decoder) = rodio::Decoder::new_looped(reader) {
                        if let Ok(sink) = rodio::Sink::try_new(handle) {
                            sink.set_volume(initial_vol);
                            sink.append(decoder);
                            self.bgm_sink = Some(Arc::new(Mutex::new(sink)));
                        }
                    }
                }
            }
            TrackSource::MemoryWav { id: _, bytes } => {
                let cursor = Cursor::new(SharedBytes(bytes));
                if let Ok(decoder) = rodio::Decoder::new_looped(cursor) {
                    if let Ok(sink) = rodio::Sink::try_new(handle) {
                        sink.set_volume(initial_vol);
                        sink.append(decoder);
                        self.bgm_sink = Some(Arc::new(Mutex::new(sink)));
                    }
                }
            }
        }
    }

    pub fn play_calm_menu(&mut self) {
        self.request_track("calm_menu.ogg", false);
    }

    /// Plays a game's own extracted menu theme directly from RAM (looped, with smooth crossfade)
    pub fn play_memory_theme(&mut self, game_id: &str, wav_bytes: Arc<Vec<u8>>) {
        self.request_source(
            TrackSource::MemoryWav {
                id: format!("game:{}", game_id),
                bytes: wav_bytes,
            },
            false,
        );
    }

    #[allow(dead_code)]
    pub fn play_game_theme(&mut self, _game_id: &str) {
        self.play_calm_menu();
    }

    pub fn stop_bgm(&mut self) {
        if let Some(sink_ref) = &self.bgm_sink {
            if let Ok(sink) = sink_ref.lock() {
                sink.stop();
            }
        }
        self.bgm_sink = None;
    }

    /// Pauses background music immediately when game starts
    pub fn pause_bgm(&mut self) {
        if let Some(sink_ref) = &self.bgm_sink {
            if let Ok(sink) = sink_ref.lock() {
                sink.pause();
                crate::log_info!("Arka plan müziği duraklatıldı (Oyun başlatıldı).");
            }
        }
    }

    /// Resumes background music with a smooth fade-in when game exits
    pub fn resume_bgm(&mut self) {
        if !self.music_enabled {
            return;
        }
        if let Some(sink_ref) = &self.bgm_sink {
            if let Ok(sink) = sink_ref.lock() {
                sink.set_volume(0.0);
                sink.play();
                crate::log_info!("Arka plan müziği kaldığı yerden devam ettirildi (Yumuşak fade-in).");
            }
            self.fade_state = FadeState::FadingIn {
                target_vol: self.music_volume,
                current_vol: 0.0,
            };
        } else if let Some(src) = self.current_source.clone() {
            self.request_source(src, false);
        } else {
            self.play_calm_menu();
        }
    }

    pub fn set_music_enabled(&mut self, enabled: bool) {
        self.music_enabled = enabled;
        if self.music_enabled {
            if let Some(src) = self.current_source.clone() {
                self.request_source(src, true);
            } else {
                self.play_calm_menu();
            }
        } else {
            self.stop_bgm();
            self.fade_state = FadeState::Idle;
        }
    }

    pub fn toggle_music(&mut self) {
        let next = !self.music_enabled;
        self.set_music_enabled(next);
    }

    pub fn set_music_volume(&mut self, vol: f32) {
        self.music_volume = vol.clamp(0.0, 1.0);
        self.set_active_sink_volume(self.music_volume);
    }

    pub fn set_sfx_volume(&mut self, vol: f32) {
        self.sfx_volume = vol.clamp(0.0, 1.0);
    }
}
