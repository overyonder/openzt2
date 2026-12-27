//! Bevy adaptation of evaluated D3D9 effect passes.

pub mod effect_pass_gpu_data;
pub mod resolved_effect_transform_bindings;
pub mod texture_coordinate_animation;

pub mod d3d9_shader_and_vertex_layout_mapping;
pub mod effect_pass_bevy_pipeline_specialization;
pub mod effect_pass_material_asset_construction;
pub mod effect_pass_uniform_bind_group_preparation;
pub mod evaluated_d3d9_pass_state;
pub mod evaluated_d3d9_sampler_state;
mod gpu_semantic_shader_registers;
mod gpu_texture_transforms;
pub mod programmable_vertex_fixed_function_fragment_interface;

#[cfg(test)]
mod evaluated_d3d9_pass_state_tests;
#[cfg(test)]
mod evaluated_d3d9_sampler_state_tests;

#[cfg(not(target_os = "android"))]
use bevy::pbr::MaterialPlugin;
use bevy::{prelude::*, render::storage::ShaderBuffer, shader::Shader};

use effect_pass_gpu_data::{
    D3d9FixedFunctionWorldLightContexts, EffectEnvironmentRegisters, EffectPassMaterial,
    EFFECT_ENVIRONMENT_REGISTER_BUFFER, FIXED_FUNCTION_WORLD_LIGHT_BUFFER,
};

pub(super) fn register_effect_pass_material_asset_and_fixed_function_shader(application: &mut App) {
    bevy::asset::load_internal_asset!(
        application,
        effect_pass_gpu_data::FIXED_FUNCTION_SHADER,
        "../fixed_function.wesl",
        |source, _| Shader::from_wesl(source, "embedded://openzt2/fixed_function.wesl")
    );
    // The effect-pass bind group declares eight 2D textures, eight cube
    // textures and two storage buffers in the vertex stage. GLES exposes at
    // most 16 sampled textures per stage and no vertex storage buffers, so the
    // layout cannot be created on Android at all. The native D3D9 compilers
    // are also unavailable there (see d3d9-effects' android_stubs), meaning no
    // authored effect pass could execute even if the layout fit. Keep the
    // asset type registered so authored materials and their systems still
    // load and run, but do not install the render pipeline: effect-pass meshes
    // are simply not drawn on Android.
    #[cfg(not(target_os = "android"))]
    application.add_plugins(MaterialPlugin::<EffectPassMaterial>::default());
    #[cfg(target_os = "android")]
    application.init_asset::<EffectPassMaterial>();

    application
        .init_resource::<texture_coordinate_animation::AnimatedTextureCoordinateMaterials>()
        .add_systems(
            PostUpdate,
            texture_coordinate_animation::advance_texture_coordinate_animations
                .in_set(texture_coordinate_animation::TextureCoordinateAnimationSet),
        )
        .add_systems(Startup, initialize_fixed_function_world_light_buffer);
}

fn initialize_fixed_function_world_light_buffer(mut buffers: ResMut<Assets<ShaderBuffer>>) {
    let mut buffer = ShaderBuffer::default();
    D3d9FixedFunctionWorldLightContexts::default().write_shader_buffer(&mut buffer);
    buffers
        .insert(FIXED_FUNCTION_WORLD_LIGHT_BUFFER.id(), buffer)
        .expect("fixed UUID shader-buffer insertion cannot fail");
    let mut buffer = ShaderBuffer::default();
    EffectEnvironmentRegisters::default().write_shader_buffer(&mut buffer);
    buffers
        .insert(EFFECT_ENVIRONMENT_REGISTER_BUFFER.id(), buffer)
        .expect("fixed UUID shader-buffer insertion cannot fail");
}
