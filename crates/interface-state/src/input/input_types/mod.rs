use std::time::Duration;

use bevy::prelude::*;

/// Device-independent actions understood by the shared application input
/// layer. Domain-specific actions remain typed messages owned by their feature.
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GameAction {
    NavigateUp,
    NavigateDown,
    NavigateLeft,
    NavigateRight,
    Confirm,
    Cancel,
    Pause,
    OpenMenu,
    Undo,
    Redo,
    RotateLeft,
    RotateRight,
    ZoomIn,
    ZoomOut,
    PrimaryPointer,
    SecondaryPointer,
    UseObject,
    OverheadView,
    OverviewMap,
    DecreaseBrushSize,
    IncreaseBrushSize,
    RotateObjectLeft,
    RotateObjectRight,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ActionSource {
    KeyboardMouse,
    Controller(Entity),
    System,
}

/// Live scale for the camera axes a device produces, in percent of the
/// authored speed. A phone has no mouse wheel and a finger covers far fewer
/// logical pixels than a mouse drag, so the authored desktop speeds feel slow
/// and the player needs to raise them. Kept separate from the authored camera
/// tuning in `world_definitions`, which is content data.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq)]
pub struct CameraInputTuning {
    pub pan_percent: u32,
    pub look_percent: u32,
    pub zoom_percent: u32,
}

impl Default for CameraInputTuning {
    fn default() -> Self {
        Self {
            pan_percent: 100,
            look_percent: 100,
            zoom_percent: 100,
        }
    }
}

impl CameraInputTuning {
    /// Accepted range for every axis, in percent.
    pub const MINIMUM_PERCENT: u32 = 10;
    pub const MAXIMUM_PERCENT: u32 = 400;
    fn scale(percent: u32) -> f32 {
        percent.clamp(Self::MINIMUM_PERCENT, Self::MAXIMUM_PERCENT) as f32 / 100.0
    }

    #[must_use]
    pub fn pan_scale(self) -> f32 {
        Self::scale(self.pan_percent)
    }

    /// Rate multiplier for turning a character's view on this platform.
    ///
    /// A mouse held with the look button reports motion per event, and the
    /// authored turn rate is right for it. A finger reports a displacement
    /// that the touch layer normalises into a saturated axis, so on a phone the
    /// axis spends the whole drag at 1.0 and the authored rate becomes a hard
    /// ceiling: a fast swipe turned the view barely faster than a slow one, and
    /// a full turn took seconds. Scaling the rate on Android is what makes a
    /// swipe turn as far as the hand moved; the setting still scales it.
    fn look_rate_platform_gain() -> f32 {
        if cfg!(target_os = "android") {
            4.0
        } else {
            1.0
        }
    }

    #[must_use]
    pub fn look_scale(self) -> f32 {
        Self::scale(self.look_percent)
    }

    /// Look rate for a directly controlled character.
    ///
    /// The map and photo cameras keep [`Self::look_scale`]: their feel was
    /// already accepted and their axes are not read the same way, so the
    /// character gain must not reach them.
    #[must_use]
    pub fn character_look_scale(self) -> f32 {
        self.look_scale() * Self::look_rate_platform_gain()
    }

    #[must_use]
    pub fn zoom_scale(self) -> f32 {
        Self::scale(self.zoom_percent)
    }
}

/// Set while one of the port's own overlays owns the fingers, such as the
/// in-game settings panel. The touch layer still drives the cursor so overlay
/// buttons receive taps, but it stops turning pans and drags into camera
/// movement, which would otherwise slide the zoo behind the panel.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct WorldCameraInputBlocked(pub bool);

#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActionRequest {
    pub action: GameAction,
    pub source: ActionSource,
}

/// One digital input without a device-specific string representation.
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InputChord {
    Unbound,
    Key(KeyCode),
    KeyPair(KeyCode, KeyCode),
    ModifiedKey {
        key: KeyCode,
        shift: bool,
        control: bool,
        alt: bool,
    },
    Mouse(MouseButton),
    Gamepad(GamepadButton),
}

#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub struct GameActionInputBinding {
    pub action: GameAction,
    pub primary: InputChord,
    pub alternate: Option<InputChord>,
}

/// User-configurable action bindings. The boxed array is replaced only when a
/// profile is loaded.
#[derive(Resource, serde::Serialize, serde::Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct GameActionInputBindings {
    pub entries: Box<[GameActionInputBinding]>,
}

impl Default for GameActionInputBindings {
    fn default() -> Self {
        use GameAction::*;
        use GamepadButton as Pad;
        use InputChord::*;

        Self {
            entries: Box::new([
                GameActionInputBinding {
                    action: NavigateUp,
                    primary: KeyPair(KeyCode::KeyW, KeyCode::ArrowUp),
                    alternate: None,
                },
                GameActionInputBinding {
                    action: NavigateDown,
                    primary: KeyPair(KeyCode::KeyS, KeyCode::ArrowDown),
                    alternate: None,
                },
                GameActionInputBinding {
                    action: NavigateLeft,
                    primary: KeyPair(KeyCode::KeyA, KeyCode::ArrowLeft),
                    alternate: None,
                },
                GameActionInputBinding {
                    action: NavigateRight,
                    primary: KeyPair(KeyCode::KeyD, KeyCode::ArrowRight),
                    alternate: None,
                },
                GameActionInputBinding {
                    action: Confirm,
                    primary: Key(KeyCode::Enter),
                    alternate: None,
                },
                GameActionInputBinding {
                    action: Cancel,
                    primary: Key(KeyCode::Escape),
                    alternate: Some(Gamepad(Pad::Select)),
                },
                GameActionInputBinding {
                    action: Pause,
                    primary: KeyPair(KeyCode::KeyP, KeyCode::Pause),
                    alternate: Some(Gamepad(Pad::DPadRight)),
                },
                // Overhead-mode Escape is authored (`ZT_ESCAPE_KEY`), so the
                // keyboard has no separate menu chord.
                GameActionInputBinding {
                    action: OpenMenu,
                    primary: Unbound,
                    alternate: Some(Gamepad(Pad::Select)),
                },
                // Ctrl+Z is the authored overhead-mode `ZT_UNDOACTION`.
                GameActionInputBinding {
                    action: Undo,
                    primary: Unbound,
                    alternate: Some(Gamepad(Pad::DPadLeft)),
                },
                GameActionInputBinding {
                    action: Redo,
                    primary: ModifiedKey {
                        key: KeyCode::KeyY,
                        shift: false,
                        control: true,
                        alt: false,
                    },
                    alternate: None,
                },
                GameActionInputBinding {
                    action: RotateLeft,
                    primary: Key(KeyCode::KeyQ),
                    alternate: None,
                },
                GameActionInputBinding {
                    action: RotateRight,
                    primary: Key(KeyCode::KeyE),
                    alternate: None,
                },
                GameActionInputBinding {
                    action: ZoomIn,
                    primary: KeyPair(KeyCode::Equal, KeyCode::NumpadAdd),
                    alternate: Some(Gamepad(Pad::DPadUp)),
                },
                GameActionInputBinding {
                    action: ZoomOut,
                    primary: KeyPair(KeyCode::Minus, KeyCode::NumpadSubtract),
                    alternate: Some(Gamepad(Pad::DPadDown)),
                },
                GameActionInputBinding {
                    action: PrimaryPointer,
                    primary: Gamepad(Pad::West),
                    alternate: None,
                },
                GameActionInputBinding {
                    action: SecondaryPointer,
                    primary: Gamepad(Pad::East),
                    alternate: None,
                },
                GameActionInputBinding {
                    action: UseObject,
                    primary: Gamepad(Pad::South),
                    alternate: None,
                },
                GameActionInputBinding {
                    action: OverheadView,
                    primary: Gamepad(Pad::North),
                    alternate: None,
                },
                GameActionInputBinding {
                    action: OverviewMap,
                    primary: Gamepad(Pad::Start),
                    alternate: None,
                },
                GameActionInputBinding {
                    action: DecreaseBrushSize,
                    primary: Gamepad(Pad::LeftTrigger2),
                    alternate: None,
                },
                GameActionInputBinding {
                    action: IncreaseBrushSize,
                    primary: Gamepad(Pad::RightTrigger2),
                    alternate: None,
                },
                GameActionInputBinding {
                    action: RotateObjectLeft,
                    primary: Gamepad(Pad::LeftTrigger),
                    alternate: None,
                },
                GameActionInputBinding {
                    action: RotateObjectRight,
                    primary: Gamepad(Pad::RightTrigger),
                    alternate: None,
                },
            ]),
        }
    }
}

#[derive(Resource, Debug, Clone, Copy, Default, PartialEq)]
pub struct PrimaryPointerInputState {
    pub screen: Vec2,
    pub pressed: bool,
    pub just_pressed: bool,
    pub just_released: bool,
    /// Final shared pointer movement in logical window pixels this frame.
    pub delta: Vec2,
    /// Signed vertical wheel travel reported for the current input frame.
    pub wheel_y: f32,
    /// True after the windowing backend has supplied an actual cursor
    /// position. A zero-initialized resource is not a pointer at the top-left
    /// edge and must not drive edge scrolling or picking.
    pub available: bool,
}

#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActiveInputDevice {
    pub source: ActionSource,
    /// Real elapsed time of the last meaningful device input. This is
    /// deliberately independent of simulation pause and speed.
    pub changed_at: Duration,
}

impl Default for ActiveInputDevice {
    fn default() -> Self {
        Self {
            source: ActionSource::KeyboardMouse,
            changed_at: Duration::ZERO,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::CameraInputTuning;

    /// The character gain must not reach the map or photo cameras, whose feel
    /// was already accepted: on a phone a character turns four times faster
    /// than the setting alone says, and the map turns exactly as it did.
    #[test]
    fn character_look_gain_leaves_the_map_camera_alone() {
        let tuning = CameraInputTuning {
            pan_percent: 100,
            look_percent: 100,
            zoom_percent: 100,
        };
        assert!((tuning.look_scale() - 1.0).abs() < f32::EPSILON);
        let expected = if cfg!(target_os = "android") { 4.0 } else { 1.0 };
        assert!((tuning.character_look_scale() - expected).abs() < f32::EPSILON);
    }

    /// The setting still scales the character rate, so the slider keeps working
    /// above and below the default instead of the gain replacing it.
    #[test]
    fn the_look_setting_still_scales_the_character_rate() {
        let quarter = CameraInputTuning {
            pan_percent: 100,
            look_percent: 25,
            zoom_percent: 100,
        };
        let full = CameraInputTuning {
            pan_percent: 100,
            look_percent: 100,
            zoom_percent: 100,
        };
        assert!(quarter.character_look_scale() < full.character_look_scale());
        assert!(
            (full.character_look_scale() / quarter.character_look_scale() - 4.0).abs() < 1.0e-4
        );
    }
}
