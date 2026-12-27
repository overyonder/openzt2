use bevy::prelude::*;

use super::{
    material_asset_types::MaterialAsset, runtime::effect_pass_gpu_data::EffectPassMaterial,
};
use crate::graphics_settings_types::GraphicsEffectQuality;

impl MaterialAsset {
    pub fn evaluated_d3d9_effect(&self) -> &d3d9_effects::effect_types::EvaluatedD3d9Effect {
        &self.evaluated_d3d9_effect
    }

    pub fn evaluated_pass_material_assets_for_effect_quality(
        &self,
        effect_quality: GraphicsEffectQuality,
    ) -> &[Handle<EffectPassMaterial>] {
        let wanted_quality = match effect_quality {
            GraphicsEffectQuality::Low => 0.0_f32,
            GraphicsEffectQuality::High => 1.0_f32,
        };
        self.evaluated_technique_pass_material_assets
            .iter()
            .reduce(|selected, candidate| {
                let selected_distance = selected
                    .quality_annotation
                    .map_or(f32::INFINITY, |quality| (quality - wanted_quality).abs());
                let candidate_distance = candidate
                    .quality_annotation
                    .map_or(f32::INFINITY, |quality| (quality - wanted_quality).abs());
                if candidate_distance < selected_distance {
                    candidate
                } else {
                    selected
                }
            })
            .map_or(&[], |technique| technique.pass_material_assets.as_ref())
    }

    pub fn first_bound_texture_asset(&self) -> Option<&Handle<Image>> {
        self.bound_texture_assets
            .first()
            .map(|binding| &binding.texture)
    }

    /// The texture a stand-in renderer should draw as a surface's colour.
    ///
    /// The bound textures are every texture-valued parameter in authored
    /// order, and their order says nothing about which one is the colour: a
    /// material may bind a blend mask, a normal map or a specular map first.
    /// Drawing whichever came first painted those surfaces with a mask, which
    /// reads as a wrong or missing texture. The compiled effect is not
    /// available where this is used, so the parameter name is the only
    /// evidence left; names that identify a non-colour map are skipped and the
    /// first colour-like name wins. When no name identifies anything, the
    /// first binding is returned, which is the previous behaviour.
    pub fn authored_colour_texture_asset(&self) -> Option<&Handle<Image>> {
        const COLOUR_NAMES: [&str; 6] = [
            "diffuse",
            "color",
            "colour",
            "albedo",
            "texture0",
            "basemap",
        ];
        /// Substrings that identify a texture that is not the surface colour.
        const NON_COLOUR_NAMES: [&str; 12] = [
            "mask",
            "normal",
            "bump",
            "spec",
            "gloss",
            "shadow",
            "detail",
            "caustic",
            "ripple",
            "glow",
            "emit",
            "opacity",
        ];
        let normalized = |name: &str| name.to_ascii_lowercase().replace(['_', ' '], "");
        let is_colour = |name: &str| {
            let name = normalized(name);
            COLOUR_NAMES.iter().any(|colour| name.contains(colour))
        };
        let is_non_colour = |name: &str| {
            let name = normalized(name);
            NON_COLOUR_NAMES
                .iter()
                .any(|excluded| name.contains(excluded))
        };
        self.bound_texture_assets
            .iter()
            .find(|binding| is_colour(&binding.parameter_name))
            .or_else(|| {
                self.bound_texture_assets
                    .iter()
                    .find(|binding| !is_non_colour(&binding.parameter_name))
            })
            .or_else(|| self.bound_texture_assets.first())
            .map(|binding| &binding.texture)
    }

    /// Resolves an authored texture parameter by its name or effect semantic.
    pub fn bound_texture_asset(&self, name: &str) -> Option<&Handle<Image>> {
        let parameter = self
            .evaluated_d3d9_effect
            .parameter_descriptions
            .iter()
            .find(|parameter| {
                parameter.parameter_name.eq_ignore_ascii_case(name)
                    || parameter
                        .semantic_name
                        .as_deref()
                        .is_some_and(|semantic| semantic.eq_ignore_ascii_case(name))
            });
        self.bound_texture_assets
            .iter()
            .rev()
            .find(|binding| {
                binding.parameter_name.eq_ignore_ascii_case(name)
                    || parameter.is_some_and(|parameter| {
                        binding
                            .parameter_name
                            .eq_ignore_ascii_case(&parameter.parameter_name)
                    })
            })
            .map(|binding| &binding.texture)
    }
}
