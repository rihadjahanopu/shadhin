use std::sync::Arc;

use image::codecs::ico::{IcoEncoder, IcoFrame};
use image::{ColorType, RgbaImage};
use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg::{Options, Resolvers, Tree};

/// Master pure-vector Shadhin logo embedded across desktop, tray, UI chrome, and window icons.
pub const SHADHIN_SVG: &[u8] = include_bytes!("../../../data/icons/shadhin.svg");

/// Rasterizes [`SHADHIN_SVG`] cleanly to straight-alpha RGBA (`width = height = size`).
///
/// When `mode_dot` is `Some(true)`, draws a crisp emerald indicator dot (`বাংলা` mode) in the
/// bottom-right corner; when `Some(false)`, draws a cool slate-blue dot (`English` mode);
/// when `None`, returns the pure unaltered `shadhin.svg` artwork.
pub fn render_shadhin_rgba(size: u32, mode_dot: Option<bool>) -> Result<Vec<u8>, String> {
    let px = size.max(16);
    let opts = Options::default();
    let resolvers = Resolvers::default();
    let tree = Tree::from_data(SHADHIN_SVG, &opts, &resolvers).map_err(|e| e.to_string())?;
    let mut pixmap =
        Pixmap::new(px, px).ok_or_else(|| "Unable to allocate RGBA pixmap".to_owned())?;

    let tree_size = tree.size();
    let sx = px as f32 / tree_size.width().max(1.0);
    let sy = px as f32 / tree_size.height().max(1.0);
    let transform = Transform::from_scale(sx, sy);
    let mut pm_mut = pixmap.as_mut();
    resvg::render(&tree, transform, &mut pm_mut);

    // Un-premultiply tiny_skia premultiplied RGBA -> straight RGBA expected by tray-icon & image.
    let mut rgba = pixmap.take();
    let (pixels, _) = rgba.as_chunks_mut::<4>();
    for chunk in pixels {
        let a = u16::from(chunk[3]);
        if a > 0 && a < 255 {
            chunk[0] = ((u16::from(chunk[0]) * 255 + a / 2) / a).min(255) as u8;
            chunk[1] = ((u16::from(chunk[1]) * 255 + a / 2) / a).min(255) as u8;
            chunk[2] = ((u16::from(chunk[2]) * 255 + a / 2) / a).min(255) as u8;
        }
    }

    if let Some(bangla_active) = mode_dot {
        overlay_mode_dot(&mut rgba, px, bangla_active);
    }

    Ok(rgba)
}

/// Returns a crisp 64x64 pure `shadhin.svg` window icon for X11 `_NET_WM_ICON` and dialogs.
pub fn shadhin_window_icon_64() -> Option<Arc<RgbaImage>> {
    let bytes = render_shadhin_rgba(64, None).ok()?;
    RgbaImage::from_raw(64, 64, bytes).map(Arc::new)
}

/// Encodes multi-resolution PNG bytes directly from [`SHADHIN_SVG`] (useful for ICO/desktop export).
pub fn render_shadhin_png(size: u32) -> Result<Vec<u8>, String> {
    let px = size.max(16);
    let rgba = render_shadhin_rgba(px, None)?;
    let img = RgbaImage::from_raw(px, px, rgba)
        .ok_or_else(|| "Invalid rasterized RGBA dimensions".to_owned())?;
    let mut cursor = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(img)
        .write_to(&mut cursor, image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(cursor.into_inner())
}

fn overlay_mode_dot(buf: &mut [u8], size: u32, bangla_active: bool) {
    let fsize = size as f32;
    let cx = fsize * 0.84;
    let cy = fsize * 0.84;
    let outer_r = (fsize * 0.135).max(3.2);
    let inner_r = (outer_r - (fsize * 0.032).max(0.9)).max(2.0);
    let dot_rgb = if bangla_active {
        [16.0_f32, 185.0, 129.0]
    } else {
        [59.0_f32, 130.0, 246.0]
    };

    for y in 0..size {
        for x in 0..size {
            let dx = (x as f32 + 0.5) - cx;
            let dy = (y as f32 + 0.5) - cy;
            let dist = dx.hypot(dy);
            if dist > outer_r + 1.0 {
                continue;
            }
            let idx = ((y * size + x) * 4) as usize;
            let outer_cov = (outer_r + 0.6 - dist).clamp(0.0, 1.0);
            let inner_cov = (inner_r + 0.5 - dist).clamp(0.0, 1.0);

            // Outer white ring around the inner EN/BN status dot.
            let ring_r = dot_rgb[0] * inner_cov + 255.0 * (1.0 - inner_cov);
            let ring_g = dot_rgb[1] * inner_cov + 255.0 * (1.0 - inner_cov);
            let ring_b = dot_rgb[2] * inner_cov + 255.0 * (1.0 - inner_cov);

            let dst_a = f32::from(buf[idx + 3]) / 255.0;
            let src_a = outer_cov;
            let out_a = src_a + dst_a * (1.0 - src_a);
            if out_a > 0.0 {
                for (c, &fg) in [ring_r, ring_g, ring_b].iter().enumerate() {
                    let bg = f32::from(buf[idx + c]);
                    let blended = (fg * src_a + bg * dst_a * (1.0 - src_a)) / out_a;
                    buf[idx + c] = blended.round().clamp(0.0, 255.0) as u8;
                }
                buf[idx + 3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
}

/// Encodes a multi-resolution Windows `.ico` (`16, 32, 48, 64, 128`) directly from [`SHADHIN_SVG`].
pub fn encode_shadhin_ico() -> Result<Vec<u8>, String> {
    let mut frames = Vec::with_capacity(5);
    for sz in [16u32, 32, 48, 64, 128] {
        let rgba = render_shadhin_rgba(sz, None)?;
        let frame =
            IcoFrame::as_png(&rgba, sz, sz, ColorType::Rgba8.into()).map_err(|e| e.to_string())?;
        frames.push(frame);
    }
    let mut out = Vec::new();
    IcoEncoder::new(&mut out)
        .encode_images(&frames)
        .map_err(|e| e.to_string())?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rasterizes_shadhin_svg_for_tray_and_window_icons() {
        let pure_64 = render_shadhin_rgba(64, None).expect("64x64 SVG raster");
        assert_eq!(pure_64.len(), 64 * 64 * 4);
        assert!(pure_64.iter().skip(3).step_by(4).any(|&a| a > 200));

        let tray_bn = render_shadhin_rgba(32, Some(true)).expect("32x32 BN tray raster");
        let tray_en = render_shadhin_rgba(32, Some(false)).expect("32x32 EN tray raster");
        assert_eq!(tray_bn.len(), 32 * 32 * 4);
        assert_eq!(tray_en.len(), 32 * 32 * 4);
        assert_ne!(tray_bn, tray_en);

        let ico = encode_shadhin_ico().expect("multi-size ICO");
        assert!(ico.len() > 200);
    }
}
