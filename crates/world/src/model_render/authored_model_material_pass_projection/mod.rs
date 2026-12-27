use bevy::asset::AssetEvent;
use bevy::camera::visibility::RenderLayers;
use bevy::gltf::GltfMaterialName;
use bevy::light::NotShadowCaster;
use bevy::light::NotShadowReceiver;
use bevy::mesh::morph::MeshMorphWeights;
use bevy::mesh::skinning::SkinnedMesh;
use bevy::platform::collections::HashSet;
use bevy::render::render_resource::TextureFormat;
use bevy::prelude::*;
use bevy::render::storage::ShaderBuffer;
use openzt2_game_assets::graphics_settings_types::GraphicsSettings;
use openzt2_game_assets::material::material_asset_types::MaterialAsset;
use openzt2_game_assets::material::runtime::effect_pass_gpu_data::EffectPassMaterial;
use openzt2_world_state::model_render::authored_effect_technique_pass_submission_order::AuthoredEffectTechniquePassSubmissionOrder;
use openzt2_world_state::model_render::ModelExpanded;
use openzt2_world_state::world_spawn::prefab_presentation_types::PrefabClothingTextures;
use openzt2_world_state::world_spawn::prefab_presentation_types::PrefabMaterialOverrides;
use openzt2_world_state::world_spawn::prefab_presentation_types::PrefabPrimitiveMaterial;

#[cfg_attr(
    target_os = "android",
    allow(unused_variables, unused_mut, unreachable_code)
)]
pub(super) fn project_authored_model_material_passes(
    mut commands: Commands,
    roots: Query<
        (
            Entity,
            &PrefabMaterialOverrides,
            Option<&PrefabClothingTextures>,
        ),
        (
            With<ModelExpanded>,
            Without<AuthoredModelMaterialPassesProjected>,
        ),
    >,
    children: Query<&Children>,
    parents: Query<&ChildOf>,
    primitives: Query<(
        Entity,
        &GltfMaterialName,
        &Mesh3d,
        Option<&RenderLayers>,
        Has<NotShadowCaster>,
        Has<NotShadowReceiver>,
        Option<&SkinnedMesh>,
        Option<&MeshMorphWeights>,
        &GlobalTransform,
    )>,
    materials: Res<Assets<MaterialAsset>>,
    graphics_settings: Res<GraphicsSettings>,
    mut writable_effect_materials: ResMut<Assets<EffectPassMaterial>>,
    #[cfg(target_os = "android")]
    mut standard_materials: ResMut<Assets<StandardMaterial>>,
    #[cfg(target_os = "android")]
    mut images: ResMut<Assets<Image>>,
    #[cfg(target_os = "android")]
    mut android_material_cache: Local<
        bevy::platform::collections::HashMap<Handle<MaterialAsset>, Handle<StandardMaterial>>,
    >,
    #[cfg(target_os = "android")]
    mut srgb_texture_cache: Local<
        bevy::platform::collections::HashMap<Handle<Image>, Handle<Image>>,
    >,
    #[cfg(target_os = "android")]
    mut alpha_mode_cache: Local<
        bevy::platform::collections::HashMap<Handle<Image>, AlphaMode>,
    >,
    mut effect_uniform_buffers: ResMut<Assets<ShaderBuffer>>,
) {
    for (root, overrides, clothing) in &roots {
        let source_parent = parents.get(root).ok().map(ChildOf::parent).unwrap_or(root);
        let source_index = children
            .get(source_parent)
            .ok()
            .and_then(|children| children.iter().position(|child| child == root))
            .unwrap_or(0);
        if std::iter::once(root)
            .chain(children.iter_descendants_depth_first::<Children>(root))
            .all(|entity| !primitives.contains(entity))
        {
            continue;
        }
        if overrides.0.iter().any(|material_override| {
            material_override
                .handle
                .as_ref()
                .is_none_or(|handle| materials.get(handle).is_none())
        }) {
            continue;
        }
        let mut matched_primitive_count = 0_usize;
        let all_matched_effect_pass_materials_are_loaded = std::iter::once(root)
            .chain(children.iter_descendants_depth_first::<Children>(root))
            .filter_map(|entity| primitives.get(entity).ok())
            .filter_map(|(_, name, _, _, _, _, _, _, _)| {
                overrides
                    .0
                    .iter()
                    .find(|material_override| {
                        name.0.eq_ignore_ascii_case(
                            &material_override.material.to_lowercase_hexadecimal_string(),
                        )
                    })
                    .and_then(|material_override| material_override.handle.as_ref())
                    .map(|handle| {
                        matched_primitive_count += 1;
                        handle
                    })
            })
            .all(|handle| {
                materials.get(handle).is_some_and(|material| {
                    material
                        .evaluated_pass_material_assets_for_effect_quality(
                            graphics_settings.effects,
                        )
                        .iter()
                        .all(|pass| writable_effect_materials.get(pass).is_some())
                })
            });
        if !all_matched_effect_pass_materials_are_loaded
            || (!overrides.0.is_empty() && matched_primitive_count == 0)
        {
            continue;
        }
        for entity in
            std::iter::once(root).chain(children.iter_descendants_depth_first::<Children>(root))
        {
            let Ok((
                entity,
                name,
                mesh,
                layers,
                no_shadow_cast,
                no_shadow_receive,
                skin,
                morph,
                transform,
            )) = primitives.get(entity)
            else {
                continue;
            };
            let Some(handle) = overrides
                .0
                .iter()
                .find(|material_override| {
                    name.0.eq_ignore_ascii_case(
                        &material_override.material.to_lowercase_hexadecimal_string(),
                    )
                })
                .and_then(|material_override| material_override.handle.as_ref())
            else {
                continue;
            };
            let Some(material) = materials.get(handle) else {
                continue;
            };
            // `EffectPassMaterial` has no render pipeline on Android: GLES
            // cannot create its bind group layout and the D3D9 shader
            // compilers are stubs there, so an authored effect-pass mesh is
            // never drawn. Without this branch every model keeps the glTF
            // loader's placeholder material and renders white. Draw the
            // authored diffuse texture through a standard material instead,
            // which is the same texture the unavailable effect pass samples.
            #[cfg(target_os = "android")]
            {
                // Every primitive of one authored material shares a single
                // fallback material. Creating one per primitive gives each
                // mesh its own pipeline key and bind group, which stops Bevy
                // from batching them and was a large part of the frame cost on
                // a phone. The cache is keyed by the authored material, so the
                // texture and alpha mode are identical either way.
                let fallback = if let Some(cached) = android_material_cache.get(handle) {
                    cached.clone()
                } else {
                    // No pass survives the stub compiler, so the authored blend
                    // state is unknowable here. Cut out on the alpha channel
                    // instead: foliage, fences and billboards carry their shape
                    // there, and a texture with a fully opaque alpha channel
                    // renders exactly as an opaque one, so nothing is lost.
                    // Picks the colour map, not whichever texture the
                    // material happens to bind first: sampling a mask or a
                    // normal map as the base colour is why some models looked
                    // untextured or wrongly coloured.
                    let authored_diffuse = material.authored_colour_texture_asset();
                    let Some(authored_diffuse) = authored_diffuse else {
                        // Nothing the stand-in can sample. The glTF this model
                        // was loaded from already embeds the authored diffuse
                        // for materials that declare one, so leaving that in
                        // place beats replacing a textured mesh with a white
                        // one.
                        commands
                            .entity(entity)
                            .insert(PrefabPrimitiveMaterial(handle.clone()));
                        continue;
                    };
                    let textured = color_texture_for_standard_material(
                        authored_diffuse,
                        &mut images,
                        &mut srgb_texture_cache,
                    );
                    let alpha_mode = images
                        .get(authored_diffuse)
                        .map_or(AlphaMode::Mask(0.5), |image| {
                            alpha_mode_for_colour_map(authored_diffuse, image, &mut alpha_mode_cache)
                        });
                    let created = standard_materials.add(StandardMaterial {
                        base_color_texture: Some(textured),
                        // The authored colour is already in the texture, so no
                        // tint is applied on top of it.
                        base_color: Color::WHITE,
                        alpha_mode,
                        metallic: 0.0,
                        perceptual_roughness: 0.9,
                        // Blue Fang models are authored for single-sided D3D9
                        // rasterization and many primitives are mirrored.
                        cull_mode: None,
                        ..default()
                    });
                    android_material_cache.insert(handle.clone(), created.clone());
                    created
                };
                commands.entity(entity).insert((
                    PrefabPrimitiveMaterial(handle.clone()),
                    Visibility::Inherited,
                    MeshMaterial3d::<StandardMaterial>(fallback),
                ));
                continue;
            }
            let mut target = commands.entity(entity);
            target.insert(PrefabPrimitiveMaterial(handle.clone()));
            let projected_passes = material
                .evaluated_pass_material_assets_for_effect_quality(graphics_settings.effects)
                .iter()
                .filter_map(|handle| {
                    let template = writable_effect_materials.get(handle)?;
                    let clothed =
                        material
                            .netimmerse_texture_binding
                            .as_ref()
                            .and_then(|binding| {
                                let texture = clothing?.0.iter().find(|(id, _)| {
                                    name.0
                                        .eq_ignore_ascii_case(&id.to_lowercase_hexadecimal_string())
                                })?;
                                Some(template.clone_with_netimmerse_decal(
                                    binding.decal_stage,
                                    binding.decal_uv_set,
                                    texture.1.clone(),
                                    &mut effect_uniform_buffers,
                                ))
                            });
                    // The shader computes every camera- and model-dependent
                    // input, so each draw shares its pass material.
                    Some(clothed.map_or_else(
                        || handle.clone(),
                        |material| writable_effect_materials.add(material),
                    ))
                })
                .collect::<Vec<_>>();
            let Some(first_pass) = projected_passes.first().cloned() else {
                target.insert(Visibility::Hidden);
                continue;
            };
            target
                .insert(Visibility::Inherited)
                .remove::<MeshMaterial3d<StandardMaterial>>()
                .insert((
                    MeshMaterial3d::<EffectPassMaterial>(first_pass),
                    AuthoredEffectTechniquePassSubmissionOrder::new(entity, 0)
                        .expect("the first authored effect pass index fits u16")
                        .with_source_hierarchy_order(source_parent, source_index),
                ));
            for (pass_index, pass) in projected_passes.iter().enumerate().skip(1) {
                let mut additional_pass = commands.spawn((
                    mesh.clone(),
                    MeshMaterial3d::<EffectPassMaterial>(pass.clone()),
                    Transform::default(),
                    *transform,
                    Visibility::Inherited,
                    ChildOf(entity),
                    AdditionalAuthoredModelMaterialPass,
                    AuthoredEffectTechniquePassSubmissionOrder::new(entity, pass_index)
                        .expect("the authored effect pass index fits u16")
                        .with_source_hierarchy_order(source_parent, source_index),
                ));
                if let Some(layers) = layers {
                    additional_pass.insert(layers.clone());
                }
                if no_shadow_cast {
                    additional_pass.insert(NotShadowCaster);
                }
                if no_shadow_receive {
                    additional_pass.insert(NotShadowReceiver);
                }
                if let Some(skin) = skin {
                    additional_pass.insert(skin.clone());
                }
                if let Some(morph) = morph {
                    additional_pass.insert(morph.clone());
                }
            }
        }
        commands
            .entity(root)
            .insert(AuthoredModelMaterialPassesProjected);
    }
}

pub(super) fn invalidate_authored_model_material_pass_projection(
    mut events: MessageReader<AssetEvent<MaterialAsset>>,
    graphics_settings: Res<GraphicsSettings>,
    mut commands: Commands,
    roots: Query<
        (
            Entity,
            &PrefabMaterialOverrides,
            Option<Ref<PrefabClothingTextures>>,
        ),
        With<AuthoredModelMaterialPassesProjected>,
    >,
    children: Query<&Children>,
    additional_passes: Query<(), With<AdditionalAuthoredModelMaterialPass>>,
    changed_clothing: Query<(), Changed<PrefabClothingTextures>>,
) {
    let changed_materials = events
        .read()
        .filter_map(|event| match event {
            AssetEvent::Added { id }
            | AssetEvent::Modified { id }
            | AssetEvent::Removed { id }
            | AssetEvent::LoadedWithDependencies { id } => Some(*id),
            AssetEvent::Unused { .. } => None,
        })
        .collect::<HashSet<_>>();
    let all_materials_changed = graphics_settings.is_changed();
    if changed_materials.is_empty() && !all_materials_changed && changed_clothing.is_empty() {
        return;
    }
    for (root, overrides, clothing) in &roots {
        let root_material_changed = clothing.is_some_and(|clothing| clothing.is_changed())
            || all_materials_changed
            || overrides.0.iter().any(|material_override| {
                material_override
                    .handle
                    .as_ref()
                    .is_some_and(|handle| changed_materials.contains(&handle.id()))
            });
        if !root_material_changed {
            continue;
        }
        commands
            .entity(root)
            .remove::<AuthoredModelMaterialPassesProjected>();
        for descendant in children.iter_descendants_depth_first(root) {
            if additional_passes.contains(descendant) {
                commands.entity(descendant).despawn();
            }
        }
    }
}

#[derive(Component)]
pub(crate) struct AuthoredModelMaterialPassesProjected;

#[derive(Component)]
pub(crate) struct AdditionalAuthoredModelMaterialPass;

/// Returns the handle to use as a standard material's colour texture.
///
/// The authored effect pass decides whether a texture is decoded as sRGB from
/// its sampler state, so some authored diffuse maps are loaded as linear
/// `Rgba8Unorm`. A [`StandardMaterial`] samples its base colour as an sRGB
/// texture, so handing it the linear image renders every model washed out and
/// too bright, which is the colour error visible on device. The stored bytes
/// are already sRGB-encoded, so the format is the only thing wrong: the image
/// is re-created with an sRGB format and the same bytes, and the hardware then
/// decodes it. Images that are already sRGB, or packed in a format that is not
/// plain RGBA, are used unchanged. Each texture is converted once.
/// Decides how the stand-in material treats the colour map's alpha.
///
/// Foliage, fences and billboards carry their shape in the alpha channel, so
/// transparent texels have to be cut out. Most surfaces leave the channel
/// unused — and a texture stored with alpha zero everywhere is *not* opaque, so
/// cutting it out discards every texel of the model. That is how the
/// map-selection globe disappeared: a sphere whose map has no alpha drew
/// nothing at all. Inspect the decoded texels, and draw a colour map with a
/// fully opaque alpha channel (or no alpha channel at all) as opaque.
///
/// The answer only depends on the texture, so it is cached per texture handle
/// rather than recomputed for every primitive that samples it.
#[cfg(target_os = "android")]
fn alpha_mode_for_colour_map(
    texture: &Handle<Image>,
    image: &Image,
    cache: &mut bevy::platform::collections::HashMap<Handle<Image>, AlphaMode>,
) -> AlphaMode {
    if let Some(cached) = cache.get(texture) {
        return *cached;
    }
    let mode = colour_map_alpha_mode(image);
    cache.insert(texture.clone(), mode);
    mode
}

/// Reads the alpha channel out of a decoded colour map.
#[cfg(target_os = "android")]
fn colour_map_alpha_mode(image: &Image) -> AlphaMode {
    let has_alpha = matches!(
        image.texture_descriptor.format,
        TextureFormat::Rgba8Unorm
            | TextureFormat::Rgba8UnormSrgb
            | TextureFormat::Bgra8Unorm
            | TextureFormat::Bgra8UnormSrgb
    );
    let Some(pixels) = image.data.as_deref().filter(|_| has_alpha) else {
        // No alpha channel to cut out with; the shader reads it as opaque.
        return AlphaMode::Opaque;
    };
    // Alpha is the fourth byte in both RGBA and BGRA.
    let lowest_alpha = pixels
        .chunks_exact(4)
        .map(|texel| texel[3])
        .min()
        .unwrap_or(255);
    if lowest_alpha >= 128 {
        return AlphaMode::Opaque;
    }
    // A map whose alpha is zero everywhere is not a cut-out, it is a texture
    // that never used the channel. Cutting it out is what hid the globe, so
    // say so in the log instead of silently drawing nothing.
    if lowest_alpha == 0 && pixels.chunks_exact(4).all(|texel| texel[3] == 0) {
        bevy::log::warn!(
            size = ?image.size(),
            format = ?image.texture_descriptor.format,
            "colour map has an unused, fully transparent alpha channel; \
             drawing it opaque so the model is visible"
        );
        return AlphaMode::Opaque;
    }
    AlphaMode::Mask(0.5)
}

#[cfg(target_os = "android")]
fn color_texture_for_standard_material(
    texture: &Handle<Image>,
    images: &mut Assets<Image>,
    cache: &mut bevy::platform::collections::HashMap<Handle<Image>, Handle<Image>>,
) -> Handle<Image> {
    if let Some(cached) = cache.get(texture) {
        return cached.clone();
    }
    let converted = images.get(texture).and_then(|image| {
        let srgb = match image.texture_descriptor.format {
            TextureFormat::Rgba8Unorm => TextureFormat::Rgba8UnormSrgb,
            TextureFormat::Bgra8Unorm => TextureFormat::Bgra8UnormSrgb,
            _ => return None,
        };
        let mut converted = image.clone();
        converted.texture_descriptor.format = srgb;
        Some(converted)
    });
    let converted = converted.map(|converted| images.add(converted));
    let resolved = converted.unwrap_or_else(|| texture.clone());
    cache.insert(texture.clone(), resolved.clone());
    resolved
}
