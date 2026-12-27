//! Look input for the authored photo camera.

use bevy::prelude::*;
use openzt2_game_data::world_definitions::immersive_mode_policy::ImmersiveModeActionFlags;

use crate::camera::camera_execution_types::CameraBounds;
use crate::camera::camera_execution_types::CameraTuning;
use crate::input::input_execution_types::DeviceControlAxes;
use openzt2_interface_state::camera::camera_control_message_types::AimFreeCameraAt;
use openzt2_interface_state::camera::camera_control_message_types::PositionFreeCamera;
use openzt2_interface_state::camera::camera_runtime_state_types::CameraMode;
use openzt2_interface_state::camera::camera_runtime_state_types::ZooCamera;
use openzt2_interface_state::photos::photo_capture_types::PhotoMode;

use super::immersive_mode_input_policy_operations::interaction_action_flags_allow_required_mode_action_flags;
use super::immersive_mode_policy_types::AllowedInteractionActions;
use super::immersive_mode_state_types::ActiveImmersiveMode;
use super::immersive_mode_state_types::ImmersiveMode;

pub(super) fn aim_active_free_immersive_camera(
    time: Res<Time<Real>>,
    control_axes: Res<DeviceControlAxes>,
    camera_input_tuning: Res<openzt2_interface_state::input::input_types::CameraInputTuning>,
    modal_input: Res<
        openzt2_interface_state::ui::input_frame_capture_types::AuthoredModalInputCapture,
    >,
    active_modes: Query<(&ActiveImmersiveMode, Option<&AllowedInteractionActions>)>,
    cameras: Query<
        (
            &CameraMode,
            &CameraTuning,
            &CameraBounds,
            &Transform,
            Has<PhotoMode>,
        ),
        With<ZooCamera>,
    >,
    mut camera_position_requests: MessageWriter<PositionFreeCamera>,
    mut camera_aim_requests: MessageWriter<AimFreeCameraAt>,
) {
    if modal_input.0.is_some() {
        return;
    }
    let Ok((active, allowed_actions)) = active_modes.single() else {
        return;
    };
    if active.mode != ImmersiveMode::Photo {
        return;
    }
    let Ok((mode, camera_tuning, camera_bounds, camera_transform, photo)) =
        cameras.get(active.camera)
    else {
        return;
    };
    if *mode != CameraMode::Free || !photo {
        return;
    }
    let look_input = interaction_action_flags_allow_required_mode_action_flags(
        allowed_actions,
        ImmersiveModeActionFlags::LOOK,
    )
    .then_some(control_axes.look)
    .unwrap_or(Vec2::ZERO);
    // The photo camera could only turn: nothing in this mode moved the camera
    // itself, so entering the view left it parked on the spot the overhead
    // camera was looking at and it could not be flown from there. The pan and
    // zoom axes now translate it, using the same authored speeds and the same
    // settings percentages the overhead camera uses.
    // The authored photo policy allows only LOOK, ZOOM, CONFIRM and CANCEL.
    // Gating the pan on movement flags therefore made it unreachable: the
    // free camera is its own mode and reads the pan axes directly, which is
    // what lets it fly across the map. The axes use the same convention as the
    // overhead camera and the keyboard path: right minus left, up minus down.
    let pan_input = Vec2::new(
        control_axes.pan_directions[2] - control_axes.pan_directions[3],
        control_axes.pan_directions[0] - control_axes.pan_directions[1],
    )
    .clamp(Vec2::splat(-1.0), Vec2::ONE);
    let zoom_input = control_axes.zoom.clamp(-1.0, 1.0);
    let elapsed_seconds = time.delta_secs();
    // The look axis saturates at 1.0, so the sensitivity belongs on the rate;
    // scaling the axis first would be undone by its own clamp.
    let turn_speed = camera_tuning.turn_speed_rps * camera_input_tuning.look_scale();
    if !(elapsed_seconds.is_finite() && elapsed_seconds > 0.0) {
        return;
    }
    if !(camera_tuning.is_valid() && camera_bounds.is_valid()) {
        return;
    }
    let (yaw, pitch, _) = camera_transform.rotation.to_euler(EulerRot::YXZ);
    let yaw = (yaw - look_input.x * turn_speed * elapsed_seconds)
        .clamp(*camera_tuning.yaw.start(), *camera_tuning.yaw.end());
    let pitch = (pitch - look_input.y * turn_speed * elapsed_seconds)
        .clamp(*camera_tuning.pitch.start(), *camera_tuning.pitch.end());
    let rotation = Quat::from_euler(EulerRot::YXZ, yaw, pitch, 0.0);
    // Move along the ground the camera is looking across, so a pan follows the
    // view instead of the world axes.
    let mut translation = camera_transform.translation;
    if pan_input != Vec2::ZERO {
        let forward = Quat::from_rotation_y(yaw) * Vec3::NEG_Z;
        let right = Quat::from_rotation_y(yaw) * Vec3::X;
        let pan_speed = camera_tuning.pan_speed_mps * camera_input_tuning.pan_scale();
        translation += (right * pan_input.x + forward * pan_input.y) * pan_speed * elapsed_seconds;
    }
    if zoom_input != 0.0 {
        // Zoom is dolly here: the view has no orthographic width to change.
        let forward = rotation * Vec3::NEG_Z;
        let zoom_speed = camera_tuning.zoom_speed_mps * camera_input_tuning.zoom_scale();
        translation += forward * zoom_input * zoom_speed * elapsed_seconds;
    }
    translation.x = translation
        .x
        .clamp(camera_bounds.min.x, camera_bounds.max.x);
    translation.z = translation
        .z
        .clamp(camera_bounds.min.y, camera_bounds.max.y);
    if look_input == Vec2::ZERO && pan_input == Vec2::ZERO && zoom_input == 0.0 {
        return;
    }
    camera_position_requests.write(PositionFreeCamera { world: translation });
    camera_aim_requests.write(AimFreeCameraAt {
        world: translation + rotation * Vec3::NEG_Z,
    });
}
