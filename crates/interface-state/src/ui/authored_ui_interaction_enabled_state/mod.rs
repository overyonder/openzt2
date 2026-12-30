use bevy::prelude::*;

/// Controls whether a projected UI node accepts input. Unlike keyboard
/// focus, every actionable node has this component, including pointer-only
/// controls.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct UiInteractionEnabled(pub bool);
