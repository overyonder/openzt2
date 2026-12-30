use bevy::prelude::*;
use openzt2_game_data::world_definitions::object_placement::FootprintCell;
use openzt2_game_data::world_definitions::object_placement::FootprintCellFlags;
use openzt2_game_data::world_definitions::object_placement::PlacementConstraints;

use openzt2_zoo_state::placement::object_placement_definition_queries::collect_occupied_placement_cells_for_transform;

use crate::placement::tests::create_object_placeable_definition_test_fixture;
use openzt2_zoo_state::placement::object_placement_validation::calculate_authored_object_placement_eighth_turns;
use openzt2_zoo_state::placement::object_placement_validation::calculate_object_placement_footprint_origin;
use openzt2_zoo_state::placement::object_placement_validation::calculate_terrain_slope_permille;
use openzt2_zoo_state::placement::object_placement_validation::lean_toward_terrain_normal;
use openzt2_zoo_state::placement::object_placement_validation::object_placement_yaw;
use openzt2_zoo_state::placement::object_placement_validation::snap_object_placement_transform_to_authored_grid;

#[test]
fn asymmetric_authored_footprint_cells_follow_bevy_model_rotation_in_both_world_quadrants() {
    // Winning x301 entities/objects/buildings/ai/restaurant_fancy_df.xml:
    // cfootprint width=5 height=3. The source lowerer centers its pivot at
    // half those dimensions, in centimetres.
    let mut definition =
        create_object_placeable_definition_test_fixture(PlacementConstraints::EMPTY);
    definition.pivot_cm = [250, 150];
    definition.footprint = (0..3)
        .flat_map(|z| {
            (0..5).map(move |x| FootprintCell {
                offset: [x, z],
                flags: FootprintCellFlags::OCCUPIED,
            })
        })
        .collect();
    let pivot = Vec3::new(2.5, 0.0, 1.5);
    let mut scratch = Vec::new();
    for position in [Vec3::new(12.3, 0.0, 8.7), Vec3::new(-12.3, 0.0, -8.7)] {
        for quarter in 0..4 {
            let transform = snap_object_placement_transform_to_authored_grid(
                &definition,
                Transform::from_translation(position).with_rotation(Quat::from_rotation_y(
                    quarter as f32 * std::f32::consts::FRAC_PI_2,
                )),
            )
            .unwrap();
            let actual = collect_occupied_placement_cells_for_transform(
                &definition,
                &transform,
                &mut scratch,
            )
            .unwrap();
            // Independently transform cell centers with the rendered model's
            // Bevy transform; floor, rather than truncation, selects cells
            // correctly in negative world coordinates and reversed axes.
            let mut expected = definition
                .footprint
                .iter()
                .map(|cell| {
                    let local = Vec3::new(
                        f32::from(cell.offset[0]) + 0.5,
                        0.0,
                        f32::from(cell.offset[1]) + 0.5,
                    ) - pivot;
                    transform.transform_point(local).xz().floor().as_ivec2()
                })
                .collect::<Vec<_>>();
            expected.sort_unstable_by_key(|cell| (cell.y, cell.x));
            assert_eq!(actual, expected, "position={position:?} quarter={quarter}");
        }
    }
}

#[test]
fn authored_pivot_offsets_the_footprint_origin_after_rotation() {
    let mut fixture = create_object_placeable_definition_test_fixture(PlacementConstraints::EMPTY);
    fixture.pivot_cm = [100, 0];
    let object_placeable_definition = &fixture;

    let transform = Transform::from_xyz(4.0, 0.0, 5.0);
    assert_eq!(
        calculate_object_placement_footprint_origin(object_placeable_definition, &transform, 0),
        Some(IVec2::new(3, 5))
    );
    assert_eq!(
        calculate_object_placement_footprint_origin(object_placeable_definition, &transform, 2),
        Some(IVec2::new(4, 6))
    );
}

#[test]
fn authored_diagonal_rotation_uses_the_diagonal_pivot() {
    let mut fixture = create_object_placeable_definition_test_fixture(PlacementConstraints::EMPTY);
    fixture.rotation_increment_degrees = 45;
    fixture.pivot_cm = [100, 0];
    fixture.diagonal_pivot_cm = [150, 150];
    let object_placeable_definition = &fixture;

    let transform = Transform::from_xyz(4.0, 0.0, 5.0)
        .with_rotation(Quat::from_rotation_y(core::f32::consts::FRAC_PI_4));
    assert_eq!(
        calculate_authored_object_placement_eighth_turns(object_placeable_definition, &transform),
        Some(1)
    );
    assert_eq!(
        calculate_object_placement_footprint_origin(object_placeable_definition, &transform, 1),
        Some(IVec2::new(3, 4))
    );
}

#[test]
fn placement_snap_uses_the_same_authored_origin_as_validation() {
    let mut fixture = create_object_placeable_definition_test_fixture(PlacementConstraints::EMPTY);
    fixture.pivot_cm = [50, 50];
    let object_placeable_definition = &fixture;

    let raw = Transform::from_xyz(4.31, 2.0, 5.82);
    let snapped =
        snap_object_placement_transform_to_authored_grid(object_placeable_definition, raw)
            .expect("valid authored pose");
    assert_eq!(snapped.translation, Vec3::new(4.5, 2.0, 5.5));
    assert_eq!(
        calculate_object_placement_footprint_origin(object_placeable_definition, &snapped, 0),
        Some(IVec2::new(4, 5))
    );
}

#[test]
fn authored_rotation_rejects_unsnapped_transforms_and_reads_through_a_terrain_lean() {
    let object_placeable_definition =
        &create_object_placeable_definition_test_fixture(PlacementConstraints::EMPTY);

    let quarter = Transform::from_rotation(Quat::from_rotation_y(std::f32::consts::FRAC_PI_2));
    assert_eq!(
        calculate_authored_object_placement_eighth_turns(object_placeable_definition, &quarter),
        Some(2)
    );
    let unsnapped = Transform::from_rotation(Quat::from_rotation_y(0.3));
    assert_eq!(
        calculate_authored_object_placement_eighth_turns(object_placeable_definition, &unsnapped),
        None
    );
    // A terrain-fit lean swings about a horizontal axis after the yaw and
    // keeps the placed turn.
    let leaning = Transform::from_rotation(
        Quat::from_axis_angle(Vec3::new(0.6, 0.0, 0.8), 0.7) * quarter.rotation,
    );
    assert_eq!(
        calculate_authored_object_placement_eighth_turns(object_placeable_definition, &leaning),
        Some(2)
    );
}

#[test]
fn slope_conversion_is_stable_at_boundaries() {
    assert_eq!(calculate_terrain_slope_permille(Vec3::Y), 0);
    assert_eq!(
        calculate_terrain_slope_permille(Vec3::new(0.25, 1.0, 0.0)),
        250
    );
    assert_eq!(
        calculate_terrain_slope_permille(Vec3::new(0.0, 0.0, 1.0)),
        u32::MAX
    );
}

#[test]
fn terrain_water_follows_the_authored_water_placement_and_maximum_depth() {
    use openzt2_zoo_state::construction::construction_interaction_types::PlacementFailure;
    use openzt2_zoo_state::construction::construction_interaction_types::PlacementValidity;
    use openzt2_zoo_state::placement::object_placement_validation::validate_object_placement_over_terrain_samples;
    use openzt2_zoo_state::placement::object_placement_validation::ObjectPlacementAuthoritativeFacts;
    use openzt2_zoo_state::terrain::terrain_world_sampling_types::TerrainPoint;

    // Shipped evergreen oak: waterPlacement="false"; cypress: waterPlacement
    // "true" with maximumDepth="1".
    let oak = create_object_placeable_definition_test_fixture(PlacementConstraints::EMPTY);
    let mut cypress = oak.clone();
    cypress.surface_policy.water = true;
    cypress.surface_policy.maximum_depth_metres = 1.0;
    let validity = |definition, water_depth: Option<f32>| {
        validate_object_placement_over_terrain_samples(
            definition,
            std::iter::once(IVec2::ZERO),
            |_| {
                Some(TerrainPoint {
                    height_m: 0.0,
                    water_height_m: water_depth,
                    surface: 0,
                    normal: Vec3::Y,
                })
            },
            |_| false,
            ObjectPlacementAuthoritativeFacts {
                habitat: None,
                unlocked: true,
                affordable: true,
                topology_valid: true,
                surface_valid: true,
                headroom_valid: true,
            },
        )
    };
    let refused = PlacementValidity::Invalid(PlacementFailure::InvalidHabitat);
    assert_ne!(validity(&oak, None), refused);
    assert_eq!(validity(&oak, Some(0.5)), refused);
    assert_ne!(validity(&cypress, Some(0.5)), refused);
    assert_eq!(validity(&cypress, Some(3.0)), refused);
}

#[test]
fn a_lean_follows_the_slope_up_to_max_tilt_and_keeps_the_placed_yaw() {
    let normal = Vec3::new(0.6, 0.5, -0.3).normalize();
    for eighth in 0..8 {
        let yaw = Quat::from_rotation_y(eighth as f32 * std::f32::consts::FRAC_PI_4);
        for (max_tilt, expected_lean) in [
            (0.0, 0.0),
            (50_f32.to_radians(), 50_f32.to_radians()),
            (90_f32.to_radians(), normal.angle_between(Vec3::Y)),
        ] {
            let rotation = lean_toward_terrain_normal(normal, max_tilt) * yaw;
            let up = rotation * Vec3::Y;
            assert!((up.angle_between(Vec3::Y) - expected_lean).abs() < 1e-4);
            assert!(up.cross(normal).dot(Vec3::Y).abs() < 1e-4, "leans downhill");
            let recovered = object_placement_yaw(rotation).expect("upright twist");
            assert!(recovered.abs_diff_eq(yaw, 1e-5) || recovered.abs_diff_eq(-yaw, 1e-5));
        }
    }
}
