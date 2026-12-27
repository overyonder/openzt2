use bevy::prelude::*;

use openzt2_interface_state::input::input_types::GameAction;

use super::gamepad_input_translation::apply_radial_gamepad_dead_zone;
use super::input_types::GameActionInputBindings;
use super::input_types::InputChord;

#[test]
fn original_wasd_and_arrow_pan_aliases_are_both_bound() {
    let bindings = GameActionInputBindings::default();
    let up = bindings
        .entries
        .iter()
        .find(|binding| binding.action == GameAction::NavigateUp)
        .expect("up binding");
    assert_eq!(
        up.primary,
        InputChord::KeyPair(KeyCode::KeyW, KeyCode::ArrowUp)
    );
}

#[test]
fn dead_zone_rejects_noise_and_preserves_analog_magnitude() {
    assert_eq!(
        apply_radial_gamepad_dead_zone(Vec2::new(0.05, -0.05)),
        Vec2::ZERO
    );
    let output = apply_radial_gamepad_dead_zone(Vec2::new(0.6, 0.0));
    assert!(output.x > 0.0 && output.x < 1.0);
    assert_eq!(output.y, 0.0);
}

use super::touch_pointer_state_sync::touch_drag_camera_intent;
use super::touch_pointer_state_sync::world_tool_owns_single_finger;
use super::touch_pointer_state_sync::TouchDragCameraIntent;
use openzt2_zoo_state::construction::construction_tool_and_placement_policy_types::ConstructionTool;

#[test]
fn an_armed_world_tool_takes_the_single_finger_from_the_camera() {
    // Painting terrain, dragging a fence or placing an animal used to pan the
    // map at the same time, so the area moved with the hand.
    assert_eq!(
        touch_drag_camera_intent(1, Vec2::new(12.0, 0.0), false, false, true),
        TouchDragCameraIntent::None
    );
    // The orbit and first-person cameras are just as unusable if the drag both
    // turns the view and paints.
    assert_eq!(
        touch_drag_camera_intent(1, Vec2::new(0.0, 12.0), true, false, true),
        TouchDragCameraIntent::None
    );
}

#[test]
fn two_fingers_rotate_the_view_while_a_tool_is_armed() {
    // Placing something needs the view turned, and the finger that would have
    // done it belongs to the tool now.
    assert_eq!(
        touch_drag_camera_intent(2, Vec2::new(9.0, 0.0), false, false, true),
        TouchDragCameraIntent::Look(Vec2::new(9.0, 0.0))
    );
    assert_eq!(
        touch_drag_camera_intent(2, Vec2::new(0.0, 9.0), true, false, true),
        TouchDragCameraIntent::Look(Vec2::new(0.0, 9.0))
    );
}

#[test]
fn three_fingers_still_pan_while_a_tool_is_armed() {
    // Otherwise a selected brush could only reach what already fits on screen.
    assert_eq!(
        touch_drag_camera_intent(3, Vec2::new(0.0, 9.0), false, false, true),
        TouchDragCameraIntent::Pan(Vec2::new(0.0, 9.0))
    );
    assert_eq!(
        touch_drag_camera_intent(3, Vec2::new(9.0, 0.0), true, false, true),
        TouchDragCameraIntent::Pan(Vec2::new(9.0, 0.0))
    );
}

#[test]
fn an_inspecting_camera_keeps_its_one_finger_controls() {
    assert_eq!(
        touch_drag_camera_intent(1, Vec2::new(7.0, 0.0), false, false, false),
        TouchDragCameraIntent::Pan(Vec2::new(7.0, 0.0))
    );
    assert_eq!(
        touch_drag_camera_intent(1, Vec2::new(7.0, 0.0), true, false, false),
        TouchDragCameraIntent::Look(Vec2::new(7.0, 0.0))
    );
    assert_eq!(
        touch_drag_camera_intent(2, Vec2::new(7.0, 0.0), false, false, false),
        TouchDragCameraIntent::Look(Vec2::new(7.0, 0.0))
    );
    assert_eq!(
        touch_drag_camera_intent(2, Vec2::new(7.0, 0.0), false, true, false),
        TouchDragCameraIntent::Pan(Vec2::new(7.0, 0.0))
    );
    assert_eq!(
        touch_drag_camera_intent(1, Vec2::ZERO, false, false, false),
        TouchDragCameraIntent::None
    );
}

#[test]
fn only_inspect_leaves_the_map_to_the_camera() {
    assert!(!world_tool_owns_single_finger(Some(&ConstructionTool::Inspect)));
    assert!(!world_tool_owns_single_finger(None));
    for armed in [
        ConstructionTool::Placement,
        ConstructionTool::FencePlacement,
        ConstructionTool::PathPlacement,
        ConstructionTool::Terrain(openzt2_zoo_state::terrain::terrain_brush_types::TerrainBrushKind::Smooth),
        ConstructionTool::Delete,
    ] {
        assert!(world_tool_owns_single_finger(Some(&armed)), "{armed:?}");
    }
}
