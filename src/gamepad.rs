use gilrs::{Gilrs, Event, EventType, Button, Axis};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum InputDeviceType {
    Keyboard,
    PlayStation,
    Xbox,
}

impl InputDeviceType {
    pub fn name(&self) -> &'static str {
        match self {
            InputDeviceType::Keyboard => "Klavye & Fare",
            InputDeviceType::PlayStation => "PlayStation (DualShock / DualSense)",
            InputDeviceType::Xbox => "Xbox Controller",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default)]
pub enum ControllerPromptMode {
    #[default]
    Auto,
    PlayStation,
    Xbox,
    Keyboard,
}

impl ControllerPromptMode {
    pub fn label(&self) -> &'static str {
        match self {
            ControllerPromptMode::Auto => "Otomatik Algıla (Son Kullanılan)",
            ControllerPromptMode::PlayStation => "PlayStation (✕ ○ △ □)",
            ControllerPromptMode::Xbox => "Xbox (A B Y X)",
            ControllerPromptMode::Keyboard => "Klavye & Fare (Enter Esc)",
        }
    }
}

/// Dynamic button prompt glyphs
#[derive(Debug, Clone)]
pub struct PromptGlyphs {
    pub confirm_icon: &'static str,
    pub confirm_label: &'static str,
    pub cancel_icon: &'static str,
    pub cancel_label: &'static str,
    pub settings_icon: &'static str,
    pub settings_label: &'static str,
    pub secondary_icon: &'static str,
    pub secondary_label: &'static str,
    pub hub_icon: &'static str,
    pub hub_label: &'static str,
    pub top_icon: &'static str,
    pub top_label: &'static str,
    pub nav_icon: &'static str,
    pub nav_label: &'static str,
    pub tab_prev: &'static str,
    pub tab_next: &'static str,
}

impl PromptGlyphs {
    pub fn for_device(device: InputDeviceType) -> Self {
        match device {
            InputDeviceType::PlayStation => Self {
                confirm_icon: "✕",
                confirm_label: "Seç / Başlat",
                cancel_icon: "○",
                cancel_label: "Geri / Çıkış",
                settings_icon: "△",
                settings_label: "Ayarlar",
                secondary_icon: "□",
                secondary_label: "Seçenekler",
                hub_icon: "↓",
                hub_label: "Game Hub",
                top_icon: "↑",
                top_label: "Profil & Sistem",
                nav_icon: "← →",
                nav_label: "Menüde Gezin",
                tab_prev: "L1",
                tab_next: "R1",
            },
            InputDeviceType::Xbox => Self {
                confirm_icon: "A",
                confirm_label: "Seç / Başlat",
                cancel_icon: "B",
                cancel_label: "Geri / Çıkış",
                settings_icon: "Y",
                settings_label: "Ayarlar",
                secondary_icon: "X",
                secondary_label: "Seçenekler",
                hub_icon: "↓",
                hub_label: "Game Hub",
                top_icon: "↑",
                top_label: "Profil & Sistem",
                nav_icon: "← →",
                nav_label: "Menüde Gezin",
                tab_prev: "LB",
                tab_next: "RB",
            },
            InputDeviceType::Keyboard => Self {
                confirm_icon: "Enter",
                confirm_label: "Seç / Başlat",
                cancel_icon: "Esc",
                cancel_label: "Geri / Çıkış",
                settings_icon: "F2 / △",
                settings_label: "Ayarlar",
                secondary_icon: "Tab / □",
                secondary_label: "Seçenekler",
                hub_icon: "↓ / S",
                hub_label: "Game Hub'ı Aç",
                top_icon: "↑ / W",
                top_label: "Profil & Sistem",
                nav_icon: "← / → / A / D",
                nav_label: "Menüde Gezin",
                tab_prev: "Q",
                tab_next: "E",
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GamepadNavAction {
    Left,
    Right,
    Up,
    Down,
    Confirm,
    Cancel,
    Settings,
    Secondary,
    TabPrev,
    TabNext,
}

pub struct GamepadManager {
    gilrs: Option<Gilrs>,
    pub active_device: InputDeviceType,
    pub prompt_mode: ControllerPromptMode,
    pub connected_name: Option<String>,
    pub last_button_pressed: Option<String>,
    pub held_action: Option<GamepadNavAction>,
    hold_start: Instant,
    pub next_repeat: Instant,
    current_axis_dir: Option<GamepadNavAction>,
}

impl GamepadManager {
    pub fn new(prompt_mode: ControllerPromptMode) -> Self {
        let gilrs = match Gilrs::new() {
            Ok(g) => Some(g),
            Err(e) => {
                crate::log_warn!("Gilrs başlatılamadı: {}", e);
                None
            }
        };

        let now = Instant::now();
        let mut mgr = Self {
            gilrs,
            active_device: InputDeviceType::Keyboard,
            prompt_mode,
            connected_name: None,
            last_button_pressed: None,
            held_action: None,
            hold_start: now,
            next_repeat: now,
            current_axis_dir: None,
        };

        mgr.refresh_connected();
        mgr
    }

    pub fn refresh_connected(&mut self) {
        if let Some(ref gilrs) = self.gilrs {
            for (_id, gamepad) in gilrs.gamepads() {
                if gamepad.is_connected() {
                    let name = gamepad.name().to_string();
                    self.connected_name = Some(name);
                    // Only detect device type here when we have NO active device yet;
                    // never overwrite Keyboard mode every frame while a controller stays plugged in.
                    return;
                }
            }
        }
        self.connected_name = None;
    }

    pub fn detect_device_type(name: &str) -> InputDeviceType {
        let lower = name.to_lowercase();
        if lower.contains("playstation")
            || lower.contains("dualshock")
            || lower.contains("dualsense")
            || lower.contains("sony")
            || lower.contains("ps4")
            || lower.contains("ps5")
            || lower.contains("ps3")
            || lower == "wireless controller"
        {
            InputDeviceType::PlayStation
        } else {
            // Default to Xbox for XInput, Microsoft, Xbox, 8BitDo, and generic controllers
            InputDeviceType::Xbox
        }
    }

    pub fn current_device(&self) -> InputDeviceType {
        match self.prompt_mode {
            ControllerPromptMode::Auto => self.active_device,
            ControllerPromptMode::PlayStation => InputDeviceType::PlayStation,
            ControllerPromptMode::Xbox => InputDeviceType::Xbox,
            ControllerPromptMode::Keyboard => InputDeviceType::Keyboard,
        }
    }

    pub fn glyphs(&self) -> PromptGlyphs {
        PromptGlyphs::for_device(self.current_device())
    }

    /// Mark that keyboard input was detected
    pub fn on_keyboard_used(&mut self) {
        if self.active_device != InputDeviceType::Keyboard {
            self.active_device = InputDeviceType::Keyboard;
        }
    }

    /// Drain any queued gamepad events (called after game exit / focus return / boot intro)
    pub fn flush_events(&mut self) {
        if let Some(ref mut gilrs) = self.gilrs {
            while gilrs.next_event().is_some() {}
        }
        self.held_action = None;
        self.current_axis_dir = None;
    }

    /// Poll events and extract discrete navigation actions with debounce and hold-to-repeat
    pub fn poll_actions(&mut self) -> Vec<GamepadNavAction> {
        let mut actions = Vec::new();
        let Some(ref mut gilrs) = self.gilrs else {
            return actions;
        };

        let now = Instant::now();
        let mut disconnected_any = false;

        while let Some(Event { id, event, .. }) = gilrs.next_event() {
            let gamepad = gilrs.gamepad(id);
            let name = gamepad.name();
            let dev_type = Self::detect_device_type(name);

            match event {
                EventType::Connected => {
                    crate::log_info!("Gamepad bağlandı: {} ({:?})", name, dev_type);
                    self.connected_name = Some(name.to_string());
                    self.active_device = dev_type;
                }
                EventType::Disconnected => {
                    crate::log_info!("Gamepad bağlantısı kesildi: {}", name);
                    self.held_action = None;
                    self.current_axis_dir = None;
                    disconnected_any = true;
                }
                EventType::ButtonPressed(btn, _) => {
                    self.active_device = dev_type;
                    self.last_button_pressed = Some(format!("{:?}", btn));

                    let dir_opt = match btn {
                        Button::DPadLeft => Some(GamepadNavAction::Left),
                        Button::DPadRight => Some(GamepadNavAction::Right),
                        Button::DPadUp => Some(GamepadNavAction::Up),
                        Button::DPadDown => Some(GamepadNavAction::Down),
                        _ => None,
                    };

                    if let Some(dir) = dir_opt {
                        actions.push(dir);
                        self.held_action = Some(dir);
                        self.hold_start = now;
                        self.next_repeat = now + Duration::from_millis(320);
                    } else {
                        match btn {
                            Button::South => actions.push(GamepadNavAction::Confirm),
                            Button::East => actions.push(GamepadNavAction::Cancel),
                            Button::North => actions.push(GamepadNavAction::Settings),
                            Button::West => actions.push(GamepadNavAction::Secondary),
                            Button::LeftTrigger => actions.push(GamepadNavAction::TabPrev),
                            Button::RightTrigger => actions.push(GamepadNavAction::TabNext),
                            Button::Start => actions.push(GamepadNavAction::Settings),
                            Button::Select => actions.push(GamepadNavAction::Secondary),
                            _ => {}
                        }
                    }
                }
                EventType::ButtonReleased(btn, _) => {
                    let dir_opt = match btn {
                        Button::DPadLeft => Some(GamepadNavAction::Left),
                        Button::DPadRight => Some(GamepadNavAction::Right),
                        Button::DPadUp => Some(GamepadNavAction::Up),
                        Button::DPadDown => Some(GamepadNavAction::Down),
                        _ => None,
                    };
                    if let Some(dir) = dir_opt {
                        if self.held_action == Some(dir) {
                            self.held_action = None;
                        }
                    }
                }
                EventType::AxisChanged(axis, val, _) => {
                    let axis_dir = match axis {
                        Axis::LeftStickX | Axis::DPadX => {
                            if val < -0.55 {
                                Some(GamepadNavAction::Left)
                            } else if val > 0.55 {
                                Some(GamepadNavAction::Right)
                            } else {
                                None
                            }
                        }
                        Axis::LeftStickY | Axis::DPadY => {
                            if val > 0.55 {
                                Some(GamepadNavAction::Up)
                            } else if val < -0.55 {
                                Some(GamepadNavAction::Down)
                            } else {
                                None
                            }
                        }
                        _ => None,
                    };

                    if let Some(dir) = axis_dir {
                        self.active_device = dev_type;
                        if self.current_axis_dir != Some(dir) {
                            self.current_axis_dir = Some(dir);
                            self.held_action = Some(dir);
                            self.hold_start = now;
                            self.next_repeat = now + Duration::from_millis(320);
                            actions.push(dir);
                        }
                    } else if (axis == Axis::LeftStickX || axis == Axis::DPadX) && val.abs() < 0.50 {
                        if self.current_axis_dir == Some(GamepadNavAction::Left)
                            || self.current_axis_dir == Some(GamepadNavAction::Right)
                        {
                            if self.held_action == self.current_axis_dir {
                                self.held_action = None;
                            }
                            self.current_axis_dir = None;
                        }
                    } else if (axis == Axis::LeftStickY || axis == Axis::DPadY) && val.abs() < 0.50 {
                        if self.current_axis_dir == Some(GamepadNavAction::Up)
                            || self.current_axis_dir == Some(GamepadNavAction::Down)
                        {
                            if self.held_action == self.current_axis_dir {
                                self.held_action = None;
                            }
                            self.current_axis_dir = None;
                        }
                    }
                }
                _ => {}
            }
        }

        if disconnected_any {
            self.refresh_connected();
            if self.connected_name.is_none() {
                self.active_device = InputDeviceType::Keyboard;
            }
        }

        // Hold-to-repeat: rapid scrolling while holding a direction button or analog stick
        if let Some(held) = self.held_action {
            if now >= self.next_repeat {
                actions.push(held);
                self.next_repeat = now + Duration::from_millis(85);
            }
        }

        actions
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_gamepad_prompt_glyphs() {
        let mut mgr = GamepadManager::new(ControllerPromptMode::PlayStation);
        let ps_glyphs = mgr.glyphs();
        assert_eq!(ps_glyphs.confirm_icon, "✕");
        assert_eq!(ps_glyphs.cancel_icon, "○");
        assert_eq!(ps_glyphs.settings_icon, "△");
        assert_eq!(ps_glyphs.secondary_icon, "□");
        assert_eq!(ps_glyphs.tab_prev, "L1");
        assert_eq!(ps_glyphs.tab_next, "R1");

        mgr.prompt_mode = ControllerPromptMode::Xbox;
        let xbox_glyphs = mgr.glyphs();
        assert_eq!(xbox_glyphs.confirm_icon, "A");
        assert_eq!(xbox_glyphs.cancel_icon, "B");
        assert_eq!(xbox_glyphs.settings_icon, "Y");
        assert_eq!(xbox_glyphs.secondary_icon, "X");
        assert_eq!(xbox_glyphs.tab_prev, "LB");
        assert_eq!(xbox_glyphs.tab_next, "RB");

        mgr.prompt_mode = ControllerPromptMode::Keyboard;
        let kb_glyphs = mgr.glyphs();
        assert_eq!(kb_glyphs.confirm_icon, "Enter");
        assert_eq!(kb_glyphs.cancel_icon, "Esc");
        assert_eq!(kb_glyphs.settings_icon, "F2 / △");
        assert_eq!(kb_glyphs.secondary_icon, "Tab / □");
        assert_eq!(kb_glyphs.hub_icon, "↓ / S");
        assert_eq!(kb_glyphs.nav_icon, "← / → / A / D");
    }

    #[test]
    fn test_device_vendor_identification() {
        assert_eq!(GamepadManager::detect_device_type("Sony Interactive Entertainment DualSense Wireless Controller"), InputDeviceType::PlayStation);
        assert_eq!(GamepadManager::detect_device_type("Wireless Controller DualShock 4"), InputDeviceType::PlayStation);
        assert_eq!(GamepadManager::detect_device_type("Xbox Wireless Controller"), InputDeviceType::Xbox);
        assert_eq!(GamepadManager::detect_device_type("Microsoft X-Box 360 pad"), InputDeviceType::Xbox);
        assert_eq!(GamepadManager::detect_device_type("Logitech F310 Gamepad"), InputDeviceType::Xbox);
    }

    #[test]
    fn test_hold_to_repeat_mechanism() {
        let mut mgr = GamepadManager::new(ControllerPromptMode::Auto);
        assert!(mgr.held_action.is_none());

        // Simulate user holding D-Pad Right
        let now = Instant::now();
        mgr.held_action = Some(GamepadNavAction::Right);
        mgr.next_repeat = now + Duration::from_millis(320);

        // Before repeat time, poll_actions (without physical event) emits nothing
        let acts = mgr.poll_actions();
        assert!(!acts.contains(&GamepadNavAction::Right));

        // When repeat time elapsed, next poll emits repeated action
        mgr.next_repeat = Instant::now() - Duration::from_millis(1);
        let acts_after = mgr.poll_actions();
        assert!(acts_after.contains(&GamepadNavAction::Right));

        // Releasing direction clears hold
        mgr.held_action = None;
        let acts_cleared = mgr.poll_actions();
        assert!(!acts_cleared.contains(&GamepadNavAction::Right));
    }
}
