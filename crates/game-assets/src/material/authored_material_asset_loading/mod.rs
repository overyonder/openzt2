use std::io;

use bevy::{
    asset::{io::Reader, AssetLoader, LoadContext},
    prelude::*,
};

use super::{
    authored_material_parameter_lowering::{
        lower_authored_material_effect_parameter, MaterialEffectParameterValue,
        OwnedMaterialEffectParameter,
    },
    d3d9_effect_program_evaluation::resolve_blue_fang_d3d9_effect_source_path,
    material_asset_types::{
        MaterialAsset, MaterialModeAsset, MaterialModeTarget, MaterialTextureAssetBinding,
    },
    source::BlueFangMaterialSourceDocument,
};
// The effect evaluation needs the desktop-only native shader compilers.
#[cfg(not(target_os = "android"))]
use super::{
    d3d9_effect_program_evaluation::{
        read_and_repair_winning_d3d9_effect_source, LiveD3d9EffectIncludeSourceCollector,
    },
    d3d9_effect_source_asset_loading::D3d9EffectSourceAsset,
    material_asset_types::EvaluatedTechniquePassMaterialAssets,
    runtime::effect_pass_material_asset_construction::create_effect_pass_material_assets_from_evaluated_technique,
};
use crate::asset_source::AssetArchives;

#[derive(TypePath)]
pub(super) struct MaterialAssetLoader {
    asset_archives: AssetArchives,
}

impl FromWorld for MaterialAssetLoader {
    fn from_world(world: &mut World) -> Self {
        Self {
            asset_archives: world.resource::<AssetArchives>().clone(),
        }
    }
}

impl AssetLoader for MaterialAssetLoader {
    type Asset = MaterialAsset;
    type Settings = ();
    type Error = io::Error;

    #[cfg_attr(feature = "tracing", tracing::instrument(name = "load_authored_material", skip_all))]
    async fn load(
        &self,
        reader: &mut dyn Reader,
        _: &Self::Settings,
        load_context: &mut LoadContext<'_>,
    ) -> io::Result<Self::Asset> {
        let mut material_source_bytes = Vec::new();
        reader.read_to_end(&mut material_source_bytes).await?;
        let authored_material_source: BlueFangMaterialSourceDocument =
            quick_xml::de::from_reader(material_source_bytes.as_slice())
                .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        let mut material_effect_parameters = authored_material_source
            .parameter_assignments
            .into_iter()
            .map(lower_authored_material_effect_parameter)
            .collect::<io::Result<Box<[_]>>>()?;
        resolve_material_texture_parameter_asset_paths(
            &self.asset_archives,
            load_context.path().path(),
            &mut material_effect_parameters,
        );

        let effect_source_path = resolve_blue_fang_d3d9_effect_source_path(
            authored_material_source
                .effect_source
                .as_deref()
                .map(str::trim)
                .filter(|effect_source| !effect_source.is_empty())
                .unwrap_or("Base"),
        );
        let mut modes = authored_material_source
            .modes
            .into_iter()
            .filter(|mode| !mode.name.is_empty() && !mode.material.is_empty())
            .map(|mode| MaterialModeAsset {
                name: mode.name.to_ascii_lowercase(),
                target: load_material_mode_target(&mode.material, load_context),
            })
            .collect::<Vec<_>>();
        if effect_source_path.to_string_lossy().contains("_wind") {
            modes.push(MaterialModeAsset {
                name: "caustic".to_owned(),
                target: load_material_mode_target("caustic_wind", load_context),
            });
        }
        let bound_texture_assets =
            collect_material_texture_bindings(&material_effect_parameters, load_context);

        // The native D3D9 effect compiler and MojoShader are stubs on Android
        // (`d3d9-effects/src/android_stubs.rs`), so every effect evaluation
        // fails there and this asset would fail to load as a whole. A model
        // whose material failed keeps the glTF loader's placeholder material
        // and draws white. Keep the authored texture bindings instead and let
        // the model renderer draw the diffuse through a standard material; its
        // pass list stays empty because no pass can exist without a compiler.
        #[cfg(target_os = "android")]
        {
            return Ok(MaterialAsset {
                netimmerse_texture_binding: None,
                evaluated_d3d9_effect: d3d9_effects::effect_types::EvaluatedD3d9Effect {
                    parameter_descriptions: Box::default(),
                    evaluated_techniques: Box::default(),
                },
                _source_dependencies: Box::default(),
                evaluated_technique_pass_material_assets: Box::default(),
                bound_texture_assets,
                modes: modes.into_boxed_slice(),
            });
        }

        #[cfg(not(target_os = "android"))]
        {
        let repaired_effect_source_bytes =
            read_and_repair_winning_d3d9_effect_source(&self.asset_archives, &effect_source_path)?;
        let borrowed_parameter_assignments = material_effect_parameters
            .iter()
            .map(OwnedMaterialEffectParameter::borrowed_d3d9_effect_parameter_assignment)
            .collect::<Vec<_>>();
        let mut include_source_collector =
            LiveD3d9EffectIncludeSourceCollector::new(&self.asset_archives);
        let evaluated_d3d9_effect =
            d3d9_effects::effect_evaluation::compile_and_evaluate_d3d9_effect_source(
                &effect_source_path,
                &repaired_effect_source_bytes,
                &mut include_source_collector,
                &borrowed_parameter_assignments,
            )
            .map_err(io::Error::other)?;
        let evaluated_technique_pass_material_assets = evaluated_d3d9_effect
            .evaluated_techniques
            .iter()
            .enumerate()
            .filter(|(_, technique)| technique.is_valid)
            .map(|(technique_index, technique)| {
                create_effect_pass_material_assets_from_evaluated_technique(
                    technique,
                    &evaluated_d3d9_effect.parameter_descriptions,
                    &material_effect_parameters,
                    load_context,
                    &format!("technique-{technique_index}-effect-pass"),
                    &std::sync::Arc::default(),
                    &[],
                )
                .map(
                    |pass_material_assets| EvaluatedTechniquePassMaterialAssets {
                        quality_annotation: technique.quality_annotation,
                        pass_material_assets,
                    },
                )
            })
            .collect::<io::Result<Box<[_]>>>()?;
        if evaluated_technique_pass_material_assets.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "effect has no valid technique",
            ));
        }
        let include_source_paths = include_source_collector.finish();
        let mut effect_source_dependency_paths = Vec::with_capacity(include_source_paths.len() + 1);
        effect_source_dependency_paths.push(effect_source_path.clone());
        effect_source_dependency_paths.extend(include_source_paths);
        effect_source_dependency_paths.sort_unstable();
        effect_source_dependency_paths.dedup();
        let source_dependencies = effect_source_dependency_paths
            .iter()
            .map(|path| {
                load_context
                    .load::<D3d9EffectSourceAsset>(path.clone())
                    .untyped()
            })
            .collect();
        Ok(MaterialAsset {
            netimmerse_texture_binding: None,
            evaluated_d3d9_effect,
            _source_dependencies: source_dependencies,
            evaluated_technique_pass_material_assets,
            bound_texture_assets,
            modes: modes.into_boxed_slice(),
        })
        }
    }

    fn extensions(&self) -> &[&str] {
        &["bfmat"]
    }
}

/// Collects the textures the authored material binds, in parameter order.
///
/// The first binding is the one the Android renderer draws as the model's
/// diffuse, so the order here is the material's own.
fn collect_material_texture_bindings(
    material_effect_parameters: &[OwnedMaterialEffectParameter],
    load_context: &mut LoadContext<'_>,
) -> Box<[MaterialTextureAssetBinding]> {
    material_effect_parameters
        .iter()
        .filter_map(|parameter| match &parameter.parameter_value {
            MaterialEffectParameterValue::TextureAssetPath(Some(texture_asset_path)) => {
                Some(MaterialTextureAssetBinding {
                    parameter_name: parameter.parameter_name.clone(),
                    texture: load_context.load(texture_asset_path.clone()),
                })
            }
            _ => None,
        })
        .collect()
}

fn load_material_mode_target(reference: &str, context: &mut LoadContext<'_>) -> MaterialModeTarget {
    let path = std::path::Path::new("Materials")
        .join(reference)
        .with_extension("bfmat");
    if path
        .to_string_lossy()
        .eq_ignore_ascii_case(&context.path().path().to_string_lossy())
    {
        MaterialModeTarget::ThisMaterial
    } else {
        MaterialModeTarget::Material(context.load(path))
    }
}

fn resolve_material_texture_parameter_asset_paths(
    asset_archives: &AssetArchives,
    material_asset_path: &std::path::Path,
    material_effect_parameters: &mut [OwnedMaterialEffectParameter],
) {
    for material_effect_parameter in material_effect_parameters {
        let MaterialEffectParameterValue::TextureAssetPath(Some(texture_asset_path)) =
            &mut material_effect_parameter.parameter_value
        else {
            continue;
        };
        if let Some(resolved_texture_asset_path) =
            asset_archives.resolve_model_texture_reference(material_asset_path, texture_asset_path)
        {
            *texture_asset_path = resolved_texture_asset_path
                .to_string_lossy()
                .replace('\\', "/");
        }
    }
}
