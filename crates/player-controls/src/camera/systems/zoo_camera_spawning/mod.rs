use bevy::{
    camera::{visibility::RenderLayers, Exposure},
    prelude::*,
    render::view::Tonemapping,
    ui_render::UiAntiAlias,
};
use openzt2_game_data::AssetId;
use openzt2_world_state::world_spawn::selected_world_document_handles::SelectedWorldDocumentHandles;

use openzt2_game_assets::world_definitions::world_definition_document_asset_and_demand_loaded_dependency_paths::WorldDefinitionAsset;
use openzt2_game_assets::world_definitions::world_definition_asset_set_state_and_borrowing_queries::WorldDefinitions;
use openzt2_game_assets::world_scenario::world_scenario_document_asset_and_dependency_handles::WorldScenarioDocumentAsset;
use openzt2_game_assets::world_scenario::world_scenario_asset_set_state_and_borrowing_queries::WorldScenarios;
use openzt2_world_state::model_render::authored_model_material_pass_projection::PRIMARY_EFFECT_PASS_RENDER_VIEW_LAYER;
use openzt2_game_assets::graphics_settings_types::GraphicsSettings;
use openzt2_zoo_state::terrain::terrain_chunk_presentation_types::TERRAIN_RENDER_LAYER;
use openzt2_zoo_state::terrain::terrain_water_renderer_types::TERRAIN_WATER_RENDER_LAYER;
use openzt2_world_state::world_spawn::selected_world_identity::SelectedWorldIdentity;
use openzt2_world_state::world_spawn::world_membership_types::WorldMember;
use openzt2_world_state::world_spawn::world_membership_types::WorldRoot;
use openzt2_world_state::world_spawn::world_terrain_hydration::WorldTerrainHorizontalBounds;

use super::super::camera_runtime_state_types::CameraDefinition;
use super::super::camera_runtime_state_types::CameraMode;
use super::super::camera_runtime_state_types::ZooCamera;
use super::super::math::clamp_rig;
use super::super::math::overhead_pose;
use super::camera_definition_hydration::camera_runtime_components_from_authored_definition;
use crate::camera::camera_execution_types::CameraIntent;
use crate::camera::camera_execution_types::CameraSpawnPending;
use crate::camera::camera_execution_types::CameraSpawnPendingReason;

/// Spawns the selected camera once world bounds and its definition have loaded.
pub(crate) fn spawn_zoo_camera(
    mut commands: Commands,
    active_scenarios: Res<WorldScenarios>,
    scenarios: Res<Assets<WorldScenarioDocumentAsset>>,
    definitions: Res<Assets<WorldDefinitionAsset>>,
    active_definitions: Res<WorldDefinitions>,
    graphics: Res<GraphicsSettings>,
    roots: Query<
        (
            Entity,
            &SelectedWorldIdentity,
            &WorldTerrainHorizontalBounds,
            Option<&CameraSpawnPending>,
            Option<&SelectedWorldDocumentHandles>,
        ),
        With<WorldRoot>,
    >,
    cameras: Query<&WorldMember, With<ZooCamera>>,
) {
    let Some(scenario_catalogue) = active_scenarios.get(&scenarios) else {
        return;
    };
    let Some(definitions) = active_definitions.get(&definitions) else {
        return;
    };
    for (root, selection, world_bounds, pending, documents) in &roots {
        let scoped_catalogue = match documents {
            Some(documents) => scenario_catalogue
                .with_document(&documents.map)
                .and_then(|view| view.with_document(&documents.start)),
            None => Some(scenario_catalogue),
        };
        let Some(scoped_catalogue) = scoped_catalogue else {
            continue;
        };
        if cameras.iter().any(|member| member.root == root) {
            if pending.is_some() {
                commands.entity(root).remove::<CameraSpawnPending>();
            }
            continue;
        }

        let Some(map) = scoped_catalogue.map(selection.map) else {
            set_zoo_camera_spawn_pending_reason(
                &mut commands,
                root,
                pending,
                CameraSpawnPendingReason::MissingMap,
            );
            continue;
        };
        let start = match documents {
            Some(documents) => scenarios
                .get(&documents.start)
                .and_then(|document| document.document.find_starting_zoo(selection.start)),
            None => scenarios
                .iter()
                .find_map(|(_, document)| document.document.find_starting_zoo(selection.start)),
        };
        let Some(start) = start else {
            set_zoo_camera_spawn_pending_reason(
                &mut commands,
                root,
                pending,
                CameraSpawnPendingReason::MissingStartingZoo,
            );
            continue;
        };
        let camera_id = AssetId(map.camera.0);
        let Some(definition) = definitions.find_camera(camera_id) else {
            set_zoo_camera_spawn_pending_reason(
                &mut commands,
                root,
                pending,
                CameraSpawnPendingReason::MissingCameraDefinition,
            );
            continue;
        };
        let Some((projection, tuning, mut rig, bounds)) =
            camera_runtime_components_from_authored_definition(definition, world_bounds, &graphics)
        else {
            set_zoo_camera_spawn_pending_reason(
                &mut commands,
                root,
                pending,
                CameraSpawnPendingReason::InvalidCameraDefinition,
            );
            continue;
        };

        rig.focus = Vec2::new(
            f32::from(start.camera_position_m[0]),
            f32::from(start.camera_position_m[2]),
        );
        rig.height_m = f32::from(start.camera_position_m[1]);
        // `camPitch` is the saved rotation of the overhead rig's root. The
        // camera node keeps the authored `pitchRotate` from overheadcam.xml;
        // a saved value of zero therefore means the normal overhead angle,
        // not a camera placed horizontally along the ground.
        rig.pitch += f32::from(start.camera_rotation_radians[0]);
        // Keep the saved source-Z angle. `overhead_pose` applies the proper
        // source-Z-up to Bevy-Y-up basis while flattening the native node chain.
        rig.yaw = f32::from(start.camera_rotation_radians[1]);
        clamp_rig(&mut rig, &tuning, &bounds);
        let transform = overhead_pose(&rig);
        let camera_entity = commands
            .spawn((
            Camera3d::default(),
            // Authored UI is composed from pixel-aligned rectangular images.
            // Shape-edge antialiasing creates fractional coverage between
            // adjacent tiles; text retains its independent font smoothing.
            UiAntiAlias::Off,
            // Environment lights are projected into Bevy's physical lux
            // units. Match that contract with an outdoor camera exposure;
            // Bevy's Blender-calibrated default clips the authored daytime
            // palette and collapses terrain and model contrast.
            Exposure::SUNLIGHT,
            projection,
            transform,
            ZooCamera,
            // World sounds are heard from the camera, not the world origin.
            bevy::audio::SpatialListener::default(),
            RenderLayers::from_layers(&[
                0,
                TERRAIN_RENDER_LAYER,
                TERRAIN_WATER_RENDER_LAYER,
                PRIMARY_EFFECT_PASS_RENDER_VIEW_LAYER,
            ]),
            CameraDefinition(camera_id),
            CameraMode::Overhead,
            rig,
            tuning,
            bounds,
            CameraIntent::default(),
            WorldMember { root },
        ))
        .id();
        // The original game composites D3D9 output directly; it has no filmic
        // curve. Bevy's default TonyMcMapface tone map desaturates highlights
        // and shifts every authored colour, which is why the port's palette
        // did not match the original. `Linear` is an identity curve, so the
        // authored colours reach the display unchanged, while exposure still
        // applies: this scene's lights are authored in physical units and are
        // only sane through the camera's sunlight exposure. Inserted
        // separately because the spawn tuple is at Bevy's Bundle limit.
        commands
            .entity(camera_entity)
            .insert(Tonemapping::Linear);
        // A touch screen has no right mouse button, and the shared input layer
        // only fills the look axis from mouse motion while that button is held.
        // The finger drag in `sync_touch_pointer_state` therefore needs the
        // mouse-look gate satisfied for its axis to reach the camera. Doing it
        // here, once per camera, keeps the authored settings meaning intact.
        #[cfg(target_os = "android")]
        {
            commands
                .entity(camera_entity)
                .insert(openzt2_interface_state::camera::camera_runtime_state_types::CameraMouseLook);
        }
        #[cfg(not(target_os = "android"))]
        let _ = camera_entity;
        if pending.is_some() {
            commands.entity(root).remove::<CameraSpawnPending>();
        }
    }
}

fn set_zoo_camera_spawn_pending_reason(
    commands: &mut Commands,
    root: Entity,
    current: Option<&CameraSpawnPending>,
    reason: CameraSpawnPendingReason,
) {
    if current.is_none_or(|current| current.0 != reason) {
        warn!(
            ?root,
            ?reason,
            "zoo camera hydration is waiting on a native dependency"
        );
        commands.entity(root).insert(CameraSpawnPending(reason));
    }
}
