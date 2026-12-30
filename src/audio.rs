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
        Self::new_with_autoplay(base_dir, sfx_enabled, music_enabled, sfx_vol, music_vol, true)
    }

    pub fn new_with_autoplay(
        base_dir: PathBuf,
        sfx_enabled: bool,
        music_enabled: bool,
        sfx_vol: f32,
        music_vol: f32,
        auto_start_bgm: bool,
    ) -> Self {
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

        // Synthesize 100% original royalty-free crystalline console boot chime in RAM
        let boot_chime_wav = Self::synthesize_boot_chime_wav();
        engine
            .sfx_cache
            .insert("__boot_chime__".to_string(), Arc::new(boot_chime_wav));

        if engine.music_enabled && auto_start_bgm {
            engine.request_track("calm_menu.ogg", true);
        }

        engine
    }

    /// Generates an original, 100% royalty-free stereo 44.1 kHz WAV crystalline startup chime
    /// (warm harmonic sub-pad + staggered glass-bell shimmer + lush stereo reverb tail).
    pub fn synthesize_boot_chime_wav() -> Vec<u8> {
        let sample_rate: u32 = 44_100;
        let duration_sec: f32 = 2.45;
        let num_frames = (sample_rate as f32 * duration_sec) as usize;
        let mut dry_l = vec![0.0_f32; num_frames];
        let mut dry_r = vec![0.0_f32; num_frames];

        let tau = std::f32::consts::TAU;

        // 1. Warm velvet harmonic pad bloom (D3 + A3 with gentle stereo detune)
        let pad_voices: &[(f32, f32, f32)] = &[
            (146.83, 0.22, -0.18), // D3
            (220.00, 0.16, 0.18),  // A3
            (293.66, 0.10, 0.0),   // D4
        ];

        // 2. Staggered crystalline glass-bell notes (Dmaj9 shimmer chord)
        // (start_sec, freq_hz, amp, decay_rate, pan -1..1)
        let bell_voices: &[(f32, f32, f32, f32, f32)] = &[
            (0.00, 293.66, 0.24, 1.95, -0.35), // D4
            (0.055, 369.99, 0.22, 2.05, 0.30), // F#4
            (0.115, 440.00, 0.25, 1.85, -0.20), // A4
            (0.180, 659.25, 0.21, 1.75, 0.35), // E5
            (0.245, 880.00, 0.14, 1.90, 0.00), // A5
            (0.310, 1174.66, 0.075, 2.20, -0.25), // D6 airy halo
            (0.360, 1479.98, 0.045, 2.40, 0.25),  // F#6 sparkle
        ];

        for i in 0..num_frames {
            let t = i as f32 / sample_rate as f32;
            let mut sl = 0.0_f32;
            let mut sr = 0.0_f32;

            // Pad envelope: smooth 200ms bloom + graceful exponential tail
            let pad_attack = (t / 0.22).clamp(0.0, 1.0);
            let pad_attack_smooth = pad_attack * pad_attack * (3.0 - 2.0 * pad_attack);
            let pad_env = pad_attack_smooth * (-t * 1.15).exp();

            for &(freq, amp, pan) in pad_voices {
                let p_l = (tau * (freq - 0.35) * t).sin() + 0.14 * (tau * (freq * 2.0) * t).sin();
                let p_r = (tau * (freq + 0.35) * t).sin() + 0.14 * (tau * (freq * 2.0) * t).sin();
                let gain_l = 0.5 * (1.0 - pan);
                let gain_r = 0.5 * (1.0 + pan);
                sl += p_l * amp * pad_env * gain_l * 1.4;
                sr += p_r * amp * pad_env * gain_r * 1.4;
            }

            // Glass bell voices with gentle FM harmonic sheen
            for &(start, freq, amp, decay, pan) in bell_voices {
                if t >= start {
                    let lt = t - start;
                    let atk = (lt / 0.018).clamp(0.0, 1.0);
                    let atk_s = atk * atk * (3.0 - 2.0 * atk);
                    let env = atk_s * (-lt * decay).exp();
                    let fm_index = 0.42 * (-lt * 6.5).exp();
                    let carrier = (tau * freq * lt + fm_index * (tau * freq * 2.0 * lt).sin()).sin();
                    let overtone = 0.18 * (tau * freq * 3.0 * lt).sin() * (-lt * 4.5).exp();
                    let sample = (carrier + overtone) * amp * env;
                    let gain_l = ((1.0 - pan) * 0.5).sqrt();
                    let gain_r = ((1.0 + pan) * 0.5).sqrt();
                    sl += sample * gain_l;
                    sr += sample * gain_r;
                }
            }

            dry_l[i] = sl;
            dry_r[i] = sr;
        }

        // 3. Lush stereo multi-tap echo/reverb tail for wide cinematic console ambience
        let mut wet_l = dry_l.clone();
        let mut wet_r = dry_r.clone();
        let taps_l: &[(usize, f32)] = &[
            ((sample_rate as f32 * 0.047) as usize, 0.24),
            ((sample_rate as f32 * 0.097) as usize, 0.17),
            ((sample_rate as f32 * 0.163) as usize, 0.12),
            ((sample_rate as f32 * 0.251) as usize, 0.07),
        ];
        let taps_r: &[(usize, f32)] = &[
            ((sample_rate as f32 * 0.059) as usize, 0.24),
            ((sample_rate as f32 * 0.113) as usize, 0.17),
            ((sample_rate as f32 * 0.181) as usize, 0.12),
            ((sample_rate as f32 * 0.277) as usize, 0.07),
        ];
        for i in 0..num_frames {
            for &(delay, fb) in taps_l {
                if i >= delay {
                    wet_l[i] += dry_r[i - delay] * fb;
                }
            }
            for &(delay, fb) in taps_r {
                if i >= delay {
                    wet_r[i] += dry_l[i - delay] * fb;
                }
            }
        }

        // Gentle 1-pole smoothing on tail + soft tanh limiting + smooth 60ms end fade-out
        let fade_out_frames = (sample_rate as f32 * 0.08) as usize;
        let mut max_peak = 0.001_f32;
        for i in 0..num_frames {
            if i >= num_frames.saturating_sub(fade_out_frames) {
                let rem = (num_frames - 1 - i) as f32 / fade_out_frames as f32;
                let fade = rem * rem;
                wet_l[i] *= fade;
                wet_r[i] *= fade;
            }
            wet_l[i] = (wet_l[i] * 1.15).tanh();
            wet_r[i] = (wet_r[i] * 1.15).tanh();
            max_peak = max_peak.max(wet_l[i].abs()).max(wet_r[i].abs());
        }
        let norm = (0.82 / max_peak).min(1.5);

        // Encode as standard 16-bit PCM stereo WAV
        let data_bytes = (num_frames * 4) as u32;
        let mut wav = Vec::with_capacity(44 + data_bytes as usize);
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + data_bytes).to_le_bytes());
        wav.extend_from_slice(b"WAVE");
        wav.extend_from_slice(b"fmt ");
        wav.extend_from_slice(&16u32.to_le_bytes()); // PCM chunk size
        wav.extend_from_slice(&1u16.to_le_bytes());  // AudioFormat = PCM
        wav.extend_from_slice(&2u16.to_le_bytes());  // NumChannels = 2 (stereo)
        wav.extend_from_slice(&sample_rate.to_le_bytes());
        wav.extend_from_slice(&(sample_rate * 4).to_le_bytes()); // ByteRate
        wav.extend_from_slice(&4u16.to_le_bytes());  // BlockAlign
        wav.extend_from_slice(&16u16.to_le_bytes()); // BitsPerSample
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&data_bytes.to_le_bytes());

        for i in 0..num_frames {
            let l = (wet_l[i] * norm * 32767.0).clamp(-32767.0, 32767.0) as i16;
            let r = (wet_r[i] * norm * 32767.0).clamp(-32767.0, 32767.0) as i16;
            wav.extend_from_slice(&l.to_le_bytes());
            wav.extend_from_slice(&r.to_le_bytes());
        }
        wav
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

    /// Plays the royalty-free synthesized crystalline console boot chime when cards appear on screen.
    pub fn play_system_boot_chime(&self) {
        self.play_sfx_with_gain("__boot_chime__", 0.95);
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

        // If already playing this track (and sink is live & not fading out to something else), do nothing
        if self.bgm_sink.is_some() {
            if let Some(curr) = &self.current_track {
                if curr == &key && !matches!(self.fade_state, FadeState::FadingOut { .. }) {
                    return;
                }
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
            // Smoothly fade out current track first without interrupting active samples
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

        let fade_speed = 2.4; // Smooth click-free ~0.4s ramp

        match self.fade_state.clone() {
            FadeState::Idle => {}
            FadeState::FadingOut { next_source, current_vol } => {
                let new_vol = (current_vol - dt * fade_speed).max(0.0);
                // Perceptual quadratic taper reaches true zero softly
                let gain = if self.music_volume > 0.001 {
                    let norm = (new_vol / self.music_volume).clamp(0.0, 1.0);
                    self.music_volume * norm * norm
                } else {
                    0.0
                };
                self.set_active_sink_volume(gain);

                if new_vol <= 0.001 {
                    // Drain old sink cleanly at zero amplitude before starting new track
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
                let effective_target = self.music_volume;
                let _ = target_vol;
                let new_vol = (current_vol + dt * fade_speed).min(effective_target);
                let gain = if effective_target > 0.001 {
                    let norm = (new_vol / effective_target).clamp(0.0, 1.0);
                    effective_target * (norm * (2.0 - norm))
                } else {
                    0.0
                };
                self.set_active_sink_volume(gain);

                if new_vol >= effective_target - 0.001 {
                    self.set_active_sink_volume(effective_target);
                    self.fade_state = FadeState::Idle;
                } else {
                    self.fade_state = FadeState::FadingIn {
                        target_vol: effective_target,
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
        self.current_source = None;
        self.current_track = None;

        let Some(handle) = &self.stream_handle else {
            return;
        };

        let mut started = false;
        match &source {
            TrackSource::AssetFile(track_filename) => {
                let path = self.base_dir.join("assets/audio").join(track_filename);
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
                            started = true;
                        }
                    }
                }
            }
            TrackSource::MemoryWav { id: _, bytes } => {
                let cursor = Cursor::new(SharedBytes(bytes.clone()));
                if let Ok(decoder) = rodio::Decoder::new_looped(cursor) {
                    if let Ok(sink) = rodio::Sink::try_new(handle) {
                        sink.set_volume(initial_vol);
                        sink.append(decoder);
                        self.bgm_sink = Some(Arc::new(Mutex::new(sink)));
                        started = true;
                    }
                }
            }
        }
        if started {
            self.current_source = Some(source);
            self.current_track = Some(key);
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
        if let Some(sink_ref) = self.bgm_sink.take() {
            // Mute immediately and defer `sink.stop()` briefly so the OS audio thread
            // renders at zero amplitude before teardown, preventing digital pop/crackle.
            if let Ok(sink) = sink_ref.lock() {
                sink.set_volume(0.0);
            }
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(45));
                if let Ok(sink) = sink_ref.lock() {
                    sink.stop();
                }
            });
        }
    }

    /// Pauses background music cleanly when game starts
    pub fn pause_bgm(&mut self) {
        if let Some(sink_ref) = &self.bgm_sink {
            if let Ok(sink) = sink_ref.lock() {
                sink.set_volume(0.0);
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
            self.current_track = None;
            if let Some(src) = self.current_source.clone() {
                self.request_source(src, true);
            } else {
                self.play_calm_menu();
            }
        } else {
            self.stop_bgm();
            self.current_track = None;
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
