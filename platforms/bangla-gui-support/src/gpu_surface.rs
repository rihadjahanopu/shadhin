use anyhow::Result;
use gpui::{point, px};
use xgpui_shader::instanced::{
    AnimatedBorder, AnimatedBorderLayer, AnimatedBorderStyle, ShadowLayer, ShadowPainter,
    ShadowStop, ShadowStyle,
};
use xgpui_shader::shader_paint::{ShaderParameters, ShaderProgram};
use xgpui_shader::{BackdropBlur, Paint};

use crate::theme::ThemePalette;

const BACKDROP_WGSL: &str = include_str!("shaders/shadhin_backdrop.wgsl");

/// Compiled `wgpu`/WGSL portable shader surface reused cleanly across GPUI frames.
#[derive(Clone)]
pub struct ShadhinShaderSurface {
    program: ShaderProgram,
    border: AnimatedBorder,
    shadow: ShadowPainter,
    blur: BackdropBlur,
}

impl ShadhinShaderSurface {
    pub fn compile() -> Result<Self> {
        let program = ShaderProgram::new(BACKDROP_WGSL)?;
        let border = AnimatedBorder::new()?;
        let shadow = ShadowPainter::new()?;
        let blur = BackdropBlur::new(px(12.0))?;
        Ok(Self {
            program,
            border,
            shadow,
            blur,
        })
    }

    pub fn border_layer(&self, palette: &ThemePalette, phase: f32) -> Result<AnimatedBorderLayer> {
        let style = AnimatedBorderStyle {
            width: px(1.5),
            softness: px(2.5),
            track: [
                palette.shader_primary[0],
                palette.shader_primary[1],
                palette.shader_primary[2],
                0.28,
            ],
            highlights: [palette.shader_primary, palette.shader_secondary],
            trail: 0.22,
        };
        self.border.layer(style, phase)
    }

    pub fn shadow_layer(&self, palette: &ThemePalette, glow_accent: bool) -> Result<ShadowLayer> {
        let stops = if glow_accent {
            vec![
                ShadowStop::new(
                    0.0,
                    [
                        palette.shader_primary[0],
                        palette.shader_primary[1],
                        palette.shader_primary[2],
                        0.22,
                    ],
                ),
                ShadowStop::new(1.0, [0.0, 0.0, 0.0, 0.42]),
            ]
        } else {
            vec![ShadowStop::new(0.0, [0.0, 0.0, 0.0, 0.36])]
        };
        let style = ShadowStyle {
            stops,
            angle: 135.0,
            offset: point(px(0.0), px(6.0)),
            blur_radius: px(18.0),
            spread_radius: px(0.0),
            falloff: 1.15,
            inset: false,
        };
        self.shadow.layer(style)
    }

    pub fn backdrop_blur(&self) -> BackdropBlur {
        self.blur.clone()
    }

    pub fn paint(
        &self,
        palette: &ThemePalette,
        glow_pos: [f32; 2],
        intensity: f32,
        corner_radius: f32,
        alpha_override: Option<f32>,
    ) -> Result<Paint> {
        self.paint_dynamic(
            palette,
            glow_pos,
            intensity,
            corner_radius,
            alpha_override,
            0.0,
            0.0,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn paint_dynamic(
        &self,
        palette: &ThemePalette,
        glow_pos: [f32; 2],
        intensity: f32,
        corner_radius: f32,
        alpha_override: Option<f32>,
        phase: f32,
        pulse: f32,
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
            .float("corner_radius", corner_radius)
            .float("phase", phase.rem_euclid(1.0))
            .float("pulse", pulse.clamp(0.0, 1.0));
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
    /// Non-blocking placeholder used on startup so tray registration never waits on GPU probing.
    pub fn pending() -> Self {
        Self {
            name: "Detecting GPU...".to_owned(),
            backend: "Pending".to_owned(),
            device_type: "Unknown".to_owned(),
        }
    }

    pub fn probe() -> Self {
        let instance = wgpu::Instance::default();
        let adapters =
            futures_lite::future::block_on(instance.enumerate_adapters(wgpu::Backends::all()));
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
    shader: Option<&ShadhinShaderSurface>,
    palette: &ThemePalette,
    glow_pos: [f32; 2],
    intensity: f32,
    corner_radius: f32,
    alpha_override: Option<f32>,
) -> Paint {
    make_gpu_paint_dynamic(
        shader,
        palette,
        glow_pos,
        intensity,
        corner_radius,
        alpha_override,
        0.0,
        0.0,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn make_gpu_paint_dynamic(
    shader: Option<&ShadhinShaderSurface>,
    palette: &ThemePalette,
    glow_pos: [f32; 2],
    intensity: f32,
    corner_radius: f32,
    alpha_override: Option<f32>,
    phase: f32,
    pulse: f32,
) -> Paint {
    if let Some(s) = shader
        && let Ok(p) = s.paint_dynamic(
            palette,
            glow_pos,
            intensity,
            corner_radius,
            alpha_override,
            phase,
            pulse,
        )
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
        let surface = ShadhinShaderSurface::compile().expect("WGSL backdrop compiles cleanly");
        let palette = ThemePalette::from_kind(ThemeKind::AvroClassicBlue);
        let paint = surface
            .paint_dynamic(&palette, [0.3, 0.25], 1.0, 14.0, None, 0.35, 0.5)
            .expect("shader paint parameters bind cleanly");
        assert!(matches!(paint, Paint::Custom(_)));
        assert!(surface.border_layer(&palette, 0.25).is_ok());
        assert!(surface.shadow_layer(&palette, true).is_ok());
    }
}
