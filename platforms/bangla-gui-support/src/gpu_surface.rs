use anyhow::Result;
use gpui::px;
use xgpui_shader::instanced::{AnimatedBorder, AnimatedBorderLayer, AnimatedBorderStyle};
use xgpui_shader::shader_paint::{ShaderParameters, ShaderProgram};
use xgpui_shader::Paint;

use crate::theme::ThemePalette;

const BACKDROP_WGSL: &str = include_str!("shaders/avro_backdrop.wgsl");

/// Compiled `wgpu`/WGSL portable shader program reused across GPUI paint frames.
#[derive(Clone)]
pub struct AvroShaderSurface {
    program: ShaderProgram,
    border: AnimatedBorder,
}

impl AvroShaderSurface {
    pub fn compile() -> Result<Self> {
        let program = ShaderProgram::new(BACKDROP_WGSL)?;
        let border = AnimatedBorder::new()?;
        Ok(Self { program, border })
    }

    pub fn border_layer(&self, palette: &ThemePalette, phase: f32) -> Result<AnimatedBorderLayer> {
        let style = AnimatedBorderStyle {
            width: px(1.5),
            softness: px(2.5),
            track: [palette.shader_primary[0], palette.shader_primary[1], palette.shader_primary[2], 0.25],
            highlights: [palette.shader_primary, palette.shader_secondary],
            trail: 0.2,
        };
        self.border.layer(style, phase)
    }

    pub fn paint(
        &self,
        palette: &ThemePalette,
        glow_pos: [f32; 2],
        intensity: f32,
        corner_radius: f32,
        alpha_override: Option<f32>,
    ) -> Result<Paint> {
        let mut backdrop = palette.shader_bg;
        if let Some(a) = alpha_override {
            backdrop[3] = a.clamp(0.15, 1.0);
        }
        let params = ShaderParameters::new()
            .vec4("primary", palette.shader_primary)
            .vec4("secondary", palette.shader_secondary)
            .vec4("backdrop", backdrop)
            .vec2("glow_pos", glow_pos)
            .float("intensity", intensity)
            .float("corner_radius", corner_radius);
        Ok(self.program.paint(params)?.into())
    }
}

/// Describes active `wgpu` GPU adapter detected at runtime for Diagnostics display.
#[derive(Debug, Clone)]
pub struct WgpuAdapterSummary {
    pub name: String,
    pub backend: String,
    pub device_type: String,
}

impl WgpuAdapterSummary {
    pub fn probe() -> Self {
        let instance = wgpu::Instance::default();
        let adapters = futures_lite::future::block_on(instance.enumerate_adapters(wgpu::Backends::all()));
        if let Some(first) = adapters.into_iter().next() {
            let info = first.get_info();
            Self {
                name: info.name,
                backend: format!("{:?}", info.backend),
                device_type: format!("{:?}", info.device_type),
            }
        } else {
            Self {
                name: "Software / Headless Fallback".to_owned(),
                backend: "None".to_owned(),
                device_type: "Cpu".to_owned(),
            }
        }
    }
}

pub fn make_gpu_paint(
    shader: Option<&AvroShaderSurface>,
    palette: &ThemePalette,
    glow_pos: [f32; 2],
    intensity: f32,
    corner_radius: f32,
    alpha_override: Option<f32>,
) -> Paint {
    if let Some(s) = shader
        && let Ok(p) = s.paint(palette, glow_pos, intensity, corner_radius, alpha_override)
    {
        return p;
    }
    Paint::from(palette.bg_surface)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bangla_core::ThemeKind;

    #[test]
    fn wgsl_backdrop_shader_compiles_and_reflects_parameters() {
        let surface = AvroShaderSurface::compile().expect("WGSL backdrop compiles cleanly");
        let palette = ThemePalette::from_kind(ThemeKind::AvroClassicBlue);
        let paint = surface
            .paint(&palette, [0.3, 0.25], 1.0, 14.0, None)
            .expect("shader paint parameters bind cleanly");
        assert!(matches!(paint, Paint::Custom(_)));
        assert!(surface.border_layer(&palette, 0.25).is_ok());
    }
}
