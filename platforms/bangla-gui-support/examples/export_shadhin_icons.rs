use std::fs;
use std::path::PathBuf;

use bangla_gui_support::logo::{encode_shadhin_ico, render_shadhin_png, render_shadhin_rgba};
use image::{ColorType, ImageEncoder};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    let ico_out = args
        .get(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("platforms/windows-tsf/res/shadhin.ico"));
    let ico = encode_shadhin_ico()?;
    if let Some(parent) = ico_out.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&ico_out, ico)?;
    println!("Wrote {}", ico_out.display());

    if let Some(preview_png) = args.get(2) {
        let png = render_shadhin_png(128)?;
        if let Some(parent) = PathBuf::from(preview_png).parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(preview_png, png)?;
        let tray_rgba = render_shadhin_rgba(32, Some(true))?;
        let tray_path = format!("{preview_png}.tray32.png");
        let mut tray_bytes = Vec::new();
        image::codecs::png::PngEncoder::new(&mut tray_bytes).write_image(
            &tray_rgba,
            32,
            32,
            ColorType::Rgba8.into(),
        )?;
        fs::write(&tray_path, tray_bytes)?;
        println!("Wrote previews {preview_png} & {tray_path}");
    } else if args.get(1).is_none() {
        let macos_png = PathBuf::from("platforms/macos-imk/Resources/Shadhin.png");
        if let Some(parent) = macos_png.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&macos_png, render_shadhin_png(128)?)?;
        println!("Wrote {}", macos_png.display());
    }
    Ok(())
}
