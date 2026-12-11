use bytes::Bytes;
use image::{ExtendedColorType, ImageEncoder, RgbaImage, codecs::png::PngEncoder};

use super::{
    geometry::{build_full, build_head},
    model::{RenderKind, RenderOptions, SkinModel},
    raster::{self, Camera, Scene},
    texture::{CapeTexture, SkinTexture},
};

pub fn render(
    texture: &SkinTexture,
    cape: Option<&CapeTexture>,
    model: SkinModel,
    kind: RenderKind,
    options: RenderOptions,
) -> RgbaImage {
    match kind {
        RenderKind::Head => {
            let scene = Scene {
                quads: build_head(options.overlay),
                camera: Camera::head(options.size, options.rotate_x, options.rotate_y),
                skin: texture,
                cape: None,
                shading: options.shading,
            };
            raster::render_scene(&scene)
        }
        RenderKind::Bust | RenderKind::Full => {
            let (width, height) = kind.dimensions(options.size);
            let full_height = RenderKind::full_height(width);
            let scene = Scene {
                quads: build_full(cape.is_some(), model, options.overlay),
                camera: Camera::full(width, full_height, options.rotate_x, options.rotate_y),
                skin: texture,
                cape,
                shading: options.shading,
            };
            let rendered = raster::render_scene(&scene);
            if kind == RenderKind::Bust {
                raster::crop(&rendered, width, height)
            } else {
                rendered
            }
        }
    }
}

pub fn encode_png(image: &RgbaImage) -> Result<Bytes, image::ImageError> {
    let (width, height) = image.dimensions();
    let mut buffer = Vec::with_capacity((width * height * 2) as usize);
    PngEncoder::new(&mut buffer).write_image(
        image.as_raw(),
        width,
        height,
        ExtendedColorType::Rgba8,
    )?;
    Ok(Bytes::from(buffer))
}

#[cfg(test)]
mod tests {
    use image::{Rgba, imageops};

    use super::*;
    use crate::skin::texture::{ALEX, STEVE};

    fn options(size: u32) -> RenderOptions {
        RenderOptions {
            size,
            overlay: true,
            shading: true,
            rotate_x: 0.0,
            rotate_y: 0.0,
        }
    }

    #[test]
    fn head_render_has_requested_size() {
        let image = render(
            &STEVE,
            None,
            SkinModel::Classic,
            RenderKind::Head,
            options(128),
        );
        assert_eq!(image.dimensions(), (128, 128));
        assert!(image.pixels().any(|pixel| pixel[3] > 0));
    }

    #[test]
    fn full_render_matches_reference_aspect() {
        let image = render(
            &STEVE,
            None,
            SkinModel::Classic,
            RenderKind::Full,
            options(64),
        );
        assert_eq!(image.dimensions(), (64, 109));
        assert!(image.pixels().any(|pixel| pixel[3] > 0));
    }

    #[test]
    fn bust_is_top_crop_of_full_render() {
        let full = render(
            &STEVE,
            None,
            SkinModel::Classic,
            RenderKind::Full,
            options(64),
        );
        let bust = render(
            &STEVE,
            None,
            SkinModel::Classic,
            RenderKind::Bust,
            options(64),
        );
        let crop = imageops::crop_imm(&full, 0, 0, 64, 64).to_image();
        assert_eq!(bust.dimensions(), (64, 64));
        assert_eq!(bust.as_raw(), crop.as_raw());
    }

    #[test]
    fn slim_full_render_matches_reference_aspect() {
        let image = render(&ALEX, None, SkinModel::Slim, RenderKind::Full, options(64));
        assert_eq!(image.dimensions(), (64, 109));
    }

    #[test]
    fn overlay_and_shading_change_the_render() {
        let with_overlay = render(
            &STEVE,
            None,
            SkinModel::Classic,
            RenderKind::Full,
            options(64),
        );
        let without_overlay = render(
            &STEVE,
            None,
            SkinModel::Classic,
            RenderKind::Full,
            RenderOptions {
                overlay: false,
                ..options(64)
            },
        );
        let without_shading = render(
            &STEVE,
            None,
            SkinModel::Classic,
            RenderKind::Full,
            RenderOptions {
                shading: false,
                ..options(64)
            },
        );
        assert_ne!(with_overlay.as_raw(), without_overlay.as_raw());
        assert_ne!(with_overlay.as_raw(), without_shading.as_raw());
    }

    #[test]
    fn rotation_changes_the_render() {
        let front = render(
            &STEVE,
            None,
            SkinModel::Classic,
            RenderKind::Full,
            options(64),
        );
        let rotated = render(
            &STEVE,
            None,
            SkinModel::Classic,
            RenderKind::Full,
            RenderOptions {
                rotate_x: 24.0,
                rotate_y: 180.0,
                ..options(64)
            },
        );
        assert_ne!(front.as_raw(), rotated.as_raw());
    }

    #[test]
    fn capes_change_the_full_body_render() {
        let cape_image = RgbaImage::from_pixel(64, 32, Rgba([220, 40, 40, 255]));
        let cape_bytes = encode_png(&cape_image).unwrap();
        let cape = CapeTexture::from_bytes(&cape_bytes).unwrap();
        let without_cape = render(
            &STEVE,
            None,
            SkinModel::Classic,
            RenderKind::Full,
            options(64),
        );
        let with_cape = render(
            &STEVE,
            Some(&cape),
            SkinModel::Classic,
            RenderKind::Full,
            options(64),
        );
        assert_ne!(without_cape.as_raw(), with_cape.as_raw());
    }

    #[test]
    fn png_encoding_round_trips() {
        let image = RgbaImage::from_pixel(4, 4, Rgba([10, 20, 30, 255]));
        let bytes = encode_png(&image).unwrap();
        let decoded = image::load_from_memory(&bytes).unwrap().to_rgba8();
        assert_eq!(decoded.get_pixel(0, 0), &Rgba([10, 20, 30, 255]));
    }
}
